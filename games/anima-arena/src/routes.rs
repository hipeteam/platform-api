//! Axum router for the Anima Arena / Battle Pet World API (`/api/battle-pets/*`).

use crate::battle::{self, Combatant};
use crate::repo::{self, CreatureSpeciesRow, Species};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use sqlx::PgPool;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// Shared Anima Arena state.
#[derive(Clone)]
pub struct AnimaState {
    pub pool: PgPool,
}

impl AnimaState {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Build the Anima Arena router (`/api/battle-pets/*`), including the realtime
/// PvP WebSocket hub at `/api/battle-pets/ws/pvp/:room`.
pub fn router(state: AnimaState) -> Router {
    let ws_router = crate::ws::router(crate::ws::Hub::new());
    Router::new()
        .route("/api/battle-pets/starters", get(starters))
        .route("/api/battle-pets/catalog", get(catalog))
        .route("/api/battle-pets/my-creatures", get(my_creatures))
        .route("/api/battle-pets/adopt-starter", post(adopt_starter))
        .route("/api/battle-pets/train/:creature_id", post(train))
        .route("/api/battle-pets/evolve/:creature_id", post(evolve))
        .route("/api/battle-pets/battle/pve", post(pve_battle))
        .route("/api/battle-pets/social/tamers", get(social_tamers))
        .route("/api/battle-pets/social/interact", post(social_interact))
        .route("/api/battle-pets/realtime/ticket", post(realtime_ticket))
        .with_state(state)
        .merge(ws_router)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": message.into() }))).into_response()
}

fn db_error(err: sqlx::Error) -> Response {
    fail(
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("db error: {err}"),
    )
}

// ---------------------------------------------------------------------------
// Schemas
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct SpeciesResponse {
    id: String,
    name: String,
    title: String,
    description: String,
    element: String,
    role: String,
    is_starter: bool,
    base_hp: i32,
    base_atk: i32,
    base_def: i32,
    base_spd: i32,
    skills: Value,
    evolution_line: Value,
}

impl From<Species> for SpeciesResponse {
    fn from(s: Species) -> Self {
        Self {
            id: s.id,
            name: s.name,
            title: s.title,
            description: s.description,
            element: s.element,
            role: s.role,
            is_starter: s.is_starter,
            base_hp: s.base_hp,
            base_atk: s.base_atk,
            base_def: s.base_def,
            base_spd: s.base_spd,
            skills: s.skills,
            evolution_line: s.evolution_line,
        }
    }
}

#[derive(Serialize)]
struct CreatureResponse {
    id: String,
    species_id: String,
    name: String,
    title: String,
    nickname: String,
    element: String,
    role: String,
    level: i32,
    xp: i32,
    evolution_tier: i32,
    evolution_line: Value,
    max_hp: i32,
    current_hp: i32,
    attack: i32,
    defense: i32,
    speed: i32,
    bond: i32,
    is_in_team: bool,
    skills: Value,
}

impl From<CreatureSpeciesRow> for CreatureResponse {
    fn from(c: CreatureSpeciesRow) -> Self {
        Self {
            id: c.id,
            species_id: c.species_id,
            name: c.species_name,
            title: c.species_title,
            nickname: c.nickname,
            element: c.species_element,
            role: c.species_role,
            level: c.level,
            xp: c.xp,
            evolution_tier: c.evolution_tier,
            evolution_line: c.species_evolution_line,
            max_hp: c.max_hp,
            current_hp: c.current_hp,
            attack: c.attack,
            defense: c.defense,
            speed: c.speed,
            bond: c.bond,
            is_in_team: c.is_in_team,
            skills: c.species_skills,
        }
    }
}

#[derive(Serialize)]
struct BattleResultResponse {
    is_victory: bool,
    opponent_name: String,
    coins_reward: i32,
    xp_reward: i32,
    level_up: bool,
    new_level: i32,
    combat_log: Vec<String>,
}

#[derive(Serialize)]
struct SocialPlayerCard {
    guest_id: String,
    display_name: String,
    avatar_species_id: String,
    arena_score: i32,
    defense_power: i32,
    habitat_theme: String,
}

#[derive(Serialize)]
struct SocialInteractionResponse {
    success: bool,
    message: String,
    coins_delta: i32,
}

#[derive(Serialize)]
struct RealtimeTicketResponse {
    ticket: String,
    ws_url: String,
    guest_id: String,
    room_id: String,
    expires_at: i64,
}

#[derive(Deserialize)]
struct GuestQuery {
    guest_id: String,
}

#[derive(Deserialize)]
struct StarterAdoptionRequest {
    species_id: String,
    nickname: String,
    guest_id: String,
}

#[derive(Deserialize)]
struct StartBattleRequest {
    guest_id: String,
    creature_id: Option<String>,
    #[serde(default = "default_stage")]
    stage_id: String,
}

fn default_stage() -> String {
    "wild_zone_1".to_string()
}

#[derive(Deserialize)]
struct SocialInteractionRequest {
    guest_id: String,
    target_guest_id: String,
    action_type: String,
}

#[derive(Deserialize)]
struct RealtimeTicketRequest {
    guest_id: String,
    #[serde(default = "default_room")]
    room_id: String,
}

fn default_room() -> String {
    "lobby".to_string()
}

// ---------------------------------------------------------------------------
// Catalog endpoints
// ---------------------------------------------------------------------------

async fn starters(State(state): State<AnimaState>) -> Response {
    if let Err(err) = repo::ensure_seeded(&state.pool).await {
        return db_error(err);
    }
    match repo::list_species(&state.pool, true).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(SpeciesResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => db_error(err),
    }
}

async fn catalog(State(state): State<AnimaState>) -> Response {
    if let Err(err) = repo::ensure_seeded(&state.pool).await {
        return db_error(err);
    }
    match repo::list_species(&state.pool, false).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(SpeciesResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => db_error(err),
    }
}

// ---------------------------------------------------------------------------
// Creature endpoints
// ---------------------------------------------------------------------------

async fn my_creatures(
    State(state): State<AnimaState>,
    Query(query): Query<GuestQuery>,
) -> Response {
    match repo::list_creatures(&state.pool, &query.guest_id).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(CreatureResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => db_error(err),
    }
}

async fn adopt_starter(
    State(state): State<AnimaState>,
    Json(body): Json<StarterAdoptionRequest>,
) -> Response {
    let species = match repo::get_species(&state.pool, &body.species_id).await {
        Ok(Some(sp)) => sp,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Selected battle species not found."),
        Err(err) => return db_error(err),
    };

    if let Ok(Some(existing)) =
        repo::creature_exists_by_species(&state.pool, &body.guest_id, &body.species_id).await
    {
        return Json(CreatureResponse::from(existing)).into_response();
    }

    let id = repo::new_id();
    if let Err(err) = repo::insert_creature(
        &state.pool,
        &id,
        &body.guest_id,
        body.nickname.trim(),
        &species,
    )
    .await
    {
        return db_error(err);
    }
    let _ = repo::ensure_profile(&state.pool, &body.guest_id, &species.id).await;

    match repo::get_creature(&state.pool, &id, &body.guest_id).await {
        Ok(Some(row)) => Json(CreatureResponse::from(row)).into_response(),
        Ok(None) => fail(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load creature"),
        Err(err) => db_error(err),
    }
}

async fn train(
    State(state): State<AnimaState>,
    Path(creature_id): Path<String>,
    Query(query): Query<GuestQuery>,
) -> Response {
    let row = match repo::get_creature(&state.pool, &creature_id, &query.guest_id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Creature not found"),
        Err(err) => return db_error(err),
    };

    let xp = row.xp + 35;
    let mut level = row.level;
    let bond = (row.bond + 5).min(100);
    let mut max_hp = row.max_hp;
    let mut current_hp = row.current_hp;
    let mut attack = row.attack;
    let mut defense = row.defense;
    let mut speed = row.speed;

    if xp >= level * 60 {
        level += 1;
        max_hp += 45;
        current_hp = max_hp;
        attack += 8;
        defense += 6;
        speed += 3;
    }

    let update = repo::CreatureUpdate {
        level,
        xp,
        evolution_tier: row.evolution_tier,
        max_hp,
        current_hp,
        attack,
        defense,
        speed,
        bond,
        nickname: None,
    };
    finish_creature_update(&state, &creature_id, update).await
}

async fn evolve(
    State(state): State<AnimaState>,
    Path(creature_id): Path<String>,
    Query(query): Query<GuestQuery>,
) -> Response {
    let row = match repo::get_creature(&state.pool, &creature_id, &query.guest_id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Creature not found"),
        Err(err) => return db_error(err),
    };

    let evo_line: Vec<String> = row
        .species_evolution_line
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    if row.evolution_tier >= evo_line.len() as i32 {
        return fail(
            StatusCode::BAD_REQUEST,
            "Creature is already at peak evolution form!",
        );
    }
    let required_level = if row.evolution_tier == 1 { 5 } else { 15 };
    if row.level < required_level {
        return fail(
            StatusCode::BAD_REQUEST,
            format!("Requires Level {required_level} to evolve!"),
        );
    }

    let new_tier = row.evolution_tier + 1;
    let new_form_name = evo_line[(new_tier - 1) as usize].clone();
    let base_nick = row
        .nickname
        .split(' ')
        .next()
        .unwrap_or(&row.nickname)
        .to_string();
    let nickname = format!("{new_form_name} ({base_nick})");
    let max_hp = row.max_hp + 120;

    let update = repo::CreatureUpdate {
        level: row.level,
        xp: row.xp,
        evolution_tier: new_tier,
        max_hp,
        current_hp: max_hp,
        attack: row.attack + 25,
        defense: row.defense + 20,
        speed: row.speed + 10,
        bond: row.bond,
        nickname: Some(nickname),
    };
    finish_creature_update(&state, &creature_id, update).await
}

async fn finish_creature_update(
    state: &AnimaState,
    creature_id: &str,
    update: repo::CreatureUpdate,
) -> Response {
    if let Err(err) = repo::save_creature(&state.pool, creature_id, &update).await {
        return db_error(err);
    }
    match repo::get_creature_by_id(&state.pool, creature_id).await {
        Ok(Some(row)) => Json(CreatureResponse::from(row)).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "Creature not found"),
        Err(err) => db_error(err),
    }
}

// ---------------------------------------------------------------------------
// PvE battle
// ---------------------------------------------------------------------------

async fn pve_battle(
    State(state): State<AnimaState>,
    Json(body): Json<StartBattleRequest>,
) -> Response {
    let creature = if let Some(id) = &body.creature_id {
        repo::get_creature(&state.pool, id, &body.guest_id).await
    } else {
        repo::list_creatures(&state.pool, &body.guest_id)
            .await
            .map(|rows| rows.into_iter().next())
    };
    let row = match creature {
        Ok(Some(row)) => row,
        Ok(None) => {
            return fail(
                StatusCode::BAD_REQUEST,
                "No creature ready for battle. Adopt a starter first!",
            )
        }
        Err(err) => return db_error(err),
    };

    let opponent = battle::random_opponent();
    let combatant = Combatant {
        nickname: row.nickname.clone(),
        species_name: row.species_name.clone(),
        attack: row.attack,
        defense: row.defense,
        speed: row.speed,
        element: row.species_element.clone(),
        max_hp: row.max_hp,
    };
    let outcome = battle::simulate_full_pve_battle(&combatant, &opponent);

    // Apply rewards & progression (single level-up check, matching Python).
    let xp = row.xp + outcome.xp;
    let old_level = row.level;
    let mut level = row.level;
    let mut max_hp = row.max_hp;
    let mut current_hp = row.current_hp;
    let mut attack = row.attack;
    let mut defense = row.defense;
    let mut speed = row.speed;
    if xp >= level * 60 {
        level += 1;
        max_hp += 45;
        current_hp = max_hp;
        attack += 8;
        defense += 6;
        speed += 3;
    }

    let update = repo::CreatureUpdate {
        level,
        xp,
        evolution_tier: row.evolution_tier,
        max_hp,
        current_hp,
        attack,
        defense,
        speed,
        bond: row.bond,
        nickname: None,
    };
    if let Err(err) = repo::save_creature(&state.pool, &row.id, &update).await {
        return db_error(err);
    }
    if let Err(err) = repo::ensure_profile(&state.pool, &body.guest_id, &row.species_id).await {
        return db_error(err);
    }
    if let Err(err) = repo::add_coins(&state.pool, &body.guest_id, outcome.coins).await {
        return db_error(err);
    }

    let log_json = json!(outcome.logs);
    if let Err(err) = repo::insert_battle_record(
        &state.pool,
        &repo::new_id(),
        &body.guest_id,
        &opponent.name,
        outcome.is_victory,
        outcome.coins,
        outcome.xp,
        &log_json,
    )
    .await
    {
        return db_error(err);
    }

    let _ = body.stage_id;
    Json(BattleResultResponse {
        is_victory: outcome.is_victory,
        opponent_name: opponent.name,
        coins_reward: outcome.coins,
        xp_reward: outcome.xp,
        level_up: level > old_level,
        new_level: level,
        combat_log: outcome.logs,
    })
    .into_response()
}

// ---------------------------------------------------------------------------
// Social endpoints
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ExcludeQuery {
    #[serde(default)]
    exclude_guest_id: String,
}

async fn social_tamers(
    State(state): State<AnimaState>,
    Query(query): Query<ExcludeQuery>,
) -> Response {
    let profiles = match repo::list_profiles(&state.pool, &query.exclude_guest_id, 10).await {
        Ok(p) => p,
        Err(err) => return db_error(err),
    };
    let mut cards: Vec<SocialPlayerCard> = profiles
        .into_iter()
        .map(|p| SocialPlayerCard {
            guest_id: p.guest_id,
            display_name: p.display_name,
            avatar_species_id: p.avatar_species_id,
            arena_score: p.arena_score,
            defense_power: p.defense_power,
            habitat_theme: p.habitat_theme,
        })
        .collect();
    if cards.len() < 3 {
        cards.extend(npc_tamers());
    }
    Json(cards).into_response()
}

fn npc_tamers() -> Vec<SocialPlayerCard> {
    vec![
        SocialPlayerCard {
            guest_id: "npc_tamer_kyle".into(),
            display_name: "Ranger Kyle".into(),
            avatar_species_id: "storm_hawk".into(),
            arena_score: 1250,
            defense_power: 320,
            habitat_theme: "sky_island".into(),
        },
        SocialPlayerCard {
            guest_id: "npc_tamer_elena".into(),
            display_name: "Mistress Elena".into(),
            avatar_species_id: "frost_serpent".into(),
            arena_score: 1180,
            defense_power: 290,
            habitat_theme: "ice_cave".into(),
        },
        SocialPlayerCard {
            guest_id: "npc_tamer_thorin".into(),
            display_name: "Grandmaster Thorin".into(),
            avatar_species_id: "moss_golem".into(),
            arena_score: 1400,
            defense_power: 410,
            habitat_theme: "ancient_ruins".into(),
        },
    ]
}

async fn social_interact(
    State(state): State<AnimaState>,
    Json(body): Json<SocialInteractionRequest>,
) -> Response {
    if let Err(err) = repo::ensure_profile(&state.pool, &body.guest_id, "ember_wolf").await {
        return db_error(err);
    }
    let _ = &body.target_guest_id;

    match body.action_type.as_str() {
        "cheer" => {
            if let Err(err) = repo::add_coins(&state.pool, &body.guest_id, 20).await {
                return db_error(err);
            }
            Json(SocialInteractionResponse {
                success: true,
                message: "You visited their sanctuary and cheered on their creatures! Earned +20 Coins! 🌟".into(),
                coins_delta: 20,
            })
            .into_response()
        }
        "prank" => {
            if let Err(err) = repo::add_coins(&state.pool, &body.guest_id, 15).await {
                return db_error(err);
            }
            Json(SocialInteractionResponse {
                success: true,
                message: "Playful Mischief! Left a glowing glitter bomb in their habitat! 🪅✨ Earned +15 Coins!".into(),
                coins_delta: 15,
            })
            .into_response()
        }
        "raid" => {
            let win = rand::thread_rng().gen_bool(0.65);
            let coins = if win { 45 } else { 10 };
            let score_delta = if win { 15 } else { -5 };
            if let Err(err) =
                repo::add_coins_and_score(&state.pool, &body.guest_id, coins, score_delta).await
            {
                return db_error(err);
            }
            let message = if win {
                "Raid Triumph! Secured +45 Treasure Coins!"
            } else {
                "Defenses held strong! Escaped with +10 Coins."
            };
            Json(SocialInteractionResponse {
                success: win,
                message: message.into(),
                coins_delta: coins,
            })
            .into_response()
        }
        _ => Json(SocialInteractionResponse {
            success: true,
            message: "Interaction completed.".into(),
            coins_delta: 0,
        })
        .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Realtime ticket
// ---------------------------------------------------------------------------

fn hmac_sha256(secret: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("hmac accepts any key size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

async fn realtime_ticket(
    State(_state): State<AnimaState>,
    Json(body): Json<RealtimeTicketRequest>,
) -> Response {
    let app_env = std::env::var("APP_ENV").unwrap_or_else(|_| "development".to_string());
    let secret = match std::env::var("TICKET_SECRET") {
        Ok(s) if !s.is_empty() => s,
        _ => {
            if app_env.to_lowercase() == "production" {
                return fail(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Realtime ticket signing is not configured. Set TICKET_SECRET in production.",
                );
            }
            format!(
                "dev-local-ticket-secret-{}{}",
                Uuid::new_v4().simple(),
                Uuid::new_v4().simple()
            )
        }
    };

    let ws_url = std::env::var("REALTIME_WS_URL")
        .unwrap_or_else(|_| "/api/battle-pets/ws/pvp/lobby".to_string());
    let expires_at = now_millis() + 60_000;

    let payload = json!({
        "ticketId": Uuid::new_v4().to_string(),
        "playerId": body.guest_id,
        "roomId": body.room_id,
        "expiresAt": expires_at,
        "nonce": Uuid::new_v4().to_string(),
    });
    let raw_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    let engine = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let encoded_payload = engine.encode(raw_json.as_bytes());
    let signature = hmac_sha256(secret.as_bytes(), encoded_payload.as_bytes());
    let encoded_sig = engine.encode(&signature);
    let ticket = format!("{encoded_payload}.{encoded_sig}");

    Json(RealtimeTicketResponse {
        ticket,
        ws_url,
        guest_id: body.guest_id,
        room_id: body.room_id,
        expires_at,
    })
    .into_response()
}
