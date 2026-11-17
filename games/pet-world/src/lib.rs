//! Virtual Pet World API (port of `app/routes/pet_world.py`).
//!
//! Mounts at `/api/pet-world/*`. Adoption, care actions, deterministic decay,
//! mood, and evolution.

pub mod engine;
pub mod repo;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use repo::{NewPet, PetRow, SpeciesRow};

/// Shared state.
#[derive(Clone)]
pub struct PetWorldState {
    pub pool: PgPool,
}

impl PetWorldState {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Build the Pet World router (`/api/pet-world/*`).
pub fn router(state: PetWorldState) -> Router {
    Router::new()
        .route("/api/pet-world/species", get(list_species))
        .route("/api/pet-world/collection", get(collection))
        .route("/api/pet-world/my-pet", get(my_pet))
        .route("/api/pet-world/adopt", post(adopt))
        .route("/api/pet-world/switch-active/:pet_id", post(switch_active))
        .route("/api/pet-world/action", post(action))
        .with_state(state)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": message.into() }))).into_response()
}

fn now() -> NaiveDateTime {
    Utc::now().naive_utc()
}

fn fmt_naive(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S%.f").to_string()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

// ---------------------------------------------------------------------------
// Schemas
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct SpeciesResponse {
    id: String,
    display_name: String,
    description: String,
    base_stats: Value,
    asset_bundle_id: String,
}

impl From<SpeciesRow> for SpeciesResponse {
    fn from(s: SpeciesRow) -> Self {
        Self {
            id: s.id,
            display_name: s.display_name,
            description: s.description,
            base_stats: s.base_stats,
            asset_bundle_id: s.asset_bundle_id,
        }
    }
}

#[derive(Serialize)]
struct PetStatsResponse {
    id: String,
    species_id: String,
    name: String,
    stage: String,
    level: i32,
    xp: i32,
    hunger: f64,
    happiness: f64,
    energy: f64,
    cleanliness: f64,
    health: f64,
    affection: f64,
    mood: String,
    is_sleeping: bool,
    last_evaluated_at: String,
    adopted_at: String,
}

impl From<&PetRow> for PetStatsResponse {
    fn from(p: &PetRow) -> Self {
        Self {
            id: p.id.clone(),
            species_id: p.species_id.clone(),
            name: p.name.clone(),
            stage: p.stage.clone(),
            level: p.level,
            xp: p.xp,
            hunger: round1(p.hunger),
            happiness: round1(p.happiness),
            energy: round1(p.energy),
            cleanliness: round1(p.cleanliness),
            health: round1(p.health),
            affection: round1(p.affection),
            mood: p.mood.clone(),
            is_sleeping: p.is_sleeping,
            last_evaluated_at: fmt_naive(p.last_evaluated_at),
            adopted_at: fmt_naive(p.adopted_at),
        }
    }
}

#[derive(Serialize)]
struct ActionResponse {
    success: bool,
    message: String,
    pet: PetStatsResponse,
    evolution_occurred: bool,
    evolution_message: String,
}

#[derive(Deserialize)]
struct AdoptRequest {
    species_id: String,
    name: String,
}

#[derive(Deserialize)]
struct ActionRequest {
    action: String,
    #[serde(default)]
    item_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Query params
// ---------------------------------------------------------------------------

fn default_user() -> String {
    "default_caretaker".to_string()
}

#[derive(Deserialize)]
struct UserQuery {
    #[serde(default = "default_user")]
    user_id: String,
}

#[derive(Deserialize)]
struct MyPetQuery {
    #[serde(default = "default_user")]
    user_id: String,
    #[serde(default)]
    pet_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn list_species(State(state): State<PetWorldState>) -> Response {
    if let Err(e) = repo::ensure_seed(&state.pool).await {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
    }
    match repo::list_species(&state.pool).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(SpeciesResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    }
}

async fn collection(State(state): State<PetWorldState>, Query(q): Query<UserQuery>) -> Response {
    let pets = match repo::list_by_user(&state.pool, &q.user_id).await {
        Ok(p) => p,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };
    let now = now();
    let mut out = Vec::with_capacity(pets.len());
    for mut pet in pets {
        engine::evaluate_pet_state(&mut pet, now);
        if let Err(e) = repo::save_pet(&state.pool, &pet).await {
            return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
        }
        out.push(PetStatsResponse::from(&pet));
    }
    Json(out).into_response()
}

async fn my_pet(State(state): State<PetWorldState>, Query(q): Query<MyPetQuery>) -> Response {
    let pet = match repo::get_active(&state.pool, &q.user_id, q.pet_id.as_deref()).await {
        Ok(Some(p)) => p,
        Ok(None) => return Json(Value::Null).into_response(),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };
    let mut pet = pet;
    let now = now();
    engine::evaluate_pet_state(&mut pet, now);
    if let Err(e) = repo::save_pet(&state.pool, &pet).await {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
    }
    Json(PetStatsResponse::from(&pet)).into_response()
}

async fn switch_active(
    State(state): State<PetWorldState>,
    Path(pet_id): Path<String>,
    Query(q): Query<UserQuery>,
) -> Response {
    let pet = match repo::get_pet(&state.pool, &pet_id, &q.user_id).await {
        Ok(Some(p)) => p,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Pet not found in your collection"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };
    let mut pet = pet;
    let now = now();
    engine::evaluate_pet_state(&mut pet, now);
    if let Err(e) = repo::save_pet(&state.pool, &pet).await {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
    }
    Json(PetStatsResponse::from(&pet)).into_response()
}

async fn adopt(
    State(state): State<PetWorldState>,
    Query(q): Query<UserQuery>,
    Json(body): Json<AdoptRequest>,
) -> Response {
    if let Err(e) = repo::ensure_seed(&state.pool).await {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
    }
    let species = match repo::get_species(&state.pool, &body.species_id).await {
        Ok(Some(s)) => s,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Selected species not found."),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };
    let input = NewPet {
        user_id: &q.user_id,
        species_id: &species.id,
        name: body.name.trim(),
    };
    match repo::insert_pet(&state.pool, &input, now()).await {
        Ok(pet) => (StatusCode::CREATED, Json(PetStatsResponse::from(&pet))).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    }
}

async fn action(
    State(state): State<PetWorldState>,
    Query(q): Query<UserQuery>,
    Json(body): Json<ActionRequest>,
) -> Response {
    let mut pet = match repo::get_first_by_user(&state.pool, &q.user_id).await {
        Ok(Some(p)) => p,
        Ok(None) => {
            return fail(
                StatusCode::NOT_FOUND,
                "You do not have a pet yet. Visit Adoption Center!",
            )
        }
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };

    let now = now();
    engine::evaluate_pet_state(&mut pet, now);

    let mut msg;
    let mut stat_deltas = json!({});

    match body.action.as_str() {
        "feed" => {
            if pet.hunger >= 98.0 {
                if let Err(e) = repo::save_pet(&state.pool, &pet).await {
                    return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
                }
                return Json(ActionResponse {
                    success: false,
                    message: format!("{} is already completely full!", pet.name),
                    pet: PetStatsResponse::from(&pet),
                    evolution_occurred: false,
                    evolution_message: String::new(),
                })
                .into_response();
            }
            pet.hunger = engine::clamp(pet.hunger + 30.0);
            pet.happiness = engine::clamp(pet.happiness + 10.0);
            pet.affection = engine::clamp(pet.affection + 3.0);
            msg = format!("Yum! {} happily enjoyed a hearty meal! 🍲", pet.name);
            stat_deltas = json!({"hunger": 30, "happiness": 10, "affection": 3});
        }
        "play" => {
            if pet.energy < 15.0 {
                if let Err(e) = repo::save_pet(&state.pool, &pet).await {
                    return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
                }
                return Json(ActionResponse {
                    success: false,
                    message: format!(
                        "{} is too exhausted to play right now. Let them rest! 💤",
                        pet.name
                    ),
                    pet: PetStatsResponse::from(&pet),
                    evolution_occurred: false,
                    evolution_message: String::new(),
                })
                .into_response();
            }
            pet.happiness = engine::clamp(pet.happiness + 25.0);
            pet.energy = engine::clamp(pet.energy - 15.0);
            pet.cleanliness = engine::clamp(pet.cleanliness - 10.0);
            pet.affection = engine::clamp(pet.affection + 5.0);
            msg = format!("Wheee! {} had a wonderful playtime with you! 🎾", pet.name);
            stat_deltas =
                json!({"happiness": 25, "energy": -15, "cleanliness": -10, "affection": 5});
        }
        "bathe" => {
            pet.cleanliness = 100.0;
            pet.happiness = engine::clamp(pet.happiness + 15.0);
            msg = format!(
                "Sparkling clean! {} is smelling fresh and clean! 🫧🧼",
                pet.name
            );
            stat_deltas = json!({"cleanliness": 100, "happiness": 15});
        }
        "sleep" => {
            pet.is_sleeping = !pet.is_sleeping;
            if pet.is_sleeping {
                pet.sleep_started_at = Some(now);
                msg = format!(
                    "Shhh... {} has curled up to sleep soundly. Good night! 🌙💤",
                    pet.name
                );
            } else {
                pet.sleep_started_at = None;
                msg = format!(
                    "Good morning! {} woke up energized and ready to go! ☀️",
                    pet.name
                );
            }
        }
        "heal" => {
            pet.health = 100.0;
            pet.happiness = engine::clamp(pet.happiness + 10.0);
            msg = format!(
                "{} took vitamins and feels completely healthy again! 💊💖",
                pet.name
            );
            stat_deltas = json!({"health": 100});
        }
        other => {
            return fail(StatusCode::BAD_REQUEST, format!("Unknown action: {other}"));
        }
    }

    // Grant XP + level up.
    pet.xp += 10;
    if pet.xp >= pet.level * 50 {
        pet.level += 1;
        msg.push_str(&format!(
            " Level Up! {} reached Level {}! ⭐",
            pet.name, pet.level
        ));
    }

    let (evolved, evo_msg) = engine::check_and_apply_evolution(&mut pet);

    pet.version += 1;

    if let Err(e) = repo::insert_action_log(
        &state.pool,
        &pet.id,
        &body.action,
        &stat_deltas,
        body.item_id.as_deref(),
    )
    .await
    {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
    }
    if let Err(e) = repo::save_pet(&state.pool, &pet).await {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
    }

    Json(ActionResponse {
        success: true,
        message: msg,
        pet: PetStatsResponse::from(&pet),
        evolution_occurred: evolved,
        evolution_message: evo_msg,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_stats() {
        assert_eq!(round1(85.04), 85.0);
        assert_eq!(round1(85.05), 85.1);
        assert_eq!(round1(85.06), 85.1);
    }
}
