//! Axum router for the Anima Arena / Battle Pet World API (`/api/battle-pets/*` & `/api/anima-arena/*`).

use crate::battle::{self, Combatant};
use crate::repo::{self, CreatureSpeciesRow, Species};
use crate::security::{sign_ws_ticket, HasCorsOrigins, ANIMA_TICKET_TTL_SECS};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use core_auth::{extract_session_token, AuthService};
use core_common::EnvConfig;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::sync::Arc;

/// Shared Anima Arena state.
#[derive(Clone)]
pub struct AnimaState {
    pub pool: PgPool,
    pub auth: Arc<AuthService>,
    pub cors_origins: Vec<String>,
    pub hub: crate::ws::Hub,
}

impl AnimaState {
    pub fn new(pool: PgPool) -> Self {
        let cfg = EnvConfig::from_env();
        let auth = Arc::new(AuthService::from_config(&cfg));
        Self::with_security(pool, auth, cfg.cors_origins)
    }

    pub fn with_auth(pool: PgPool, auth: Arc<AuthService>) -> Self {
        let cfg = EnvConfig::from_env();
        Self::with_security(pool, auth, cfg.cors_origins)
    }

    pub fn with_security(pool: PgPool, auth: Arc<AuthService>, cors_origins: Vec<String>) -> Self {
        let hub = crate::ws::Hub::with_pool(pool.clone());
        Self {
            pool,
            auth,
            cors_origins,
            hub,
        }
    }

    /// Construct a standalone state wrapping an existing [`crate::ws::Hub`]
    /// (used by [`crate::ws::router`] for backward-compatible hub tests).
    pub(crate) fn from_hub(hub: crate::ws::Hub) -> Self {
        let cfg = EnvConfig::from_env();
        let auth = Arc::new(AuthService::from_config(&cfg));
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unconfigured:unconfigured@127.0.0.1:1/unconfigured")
            .expect("valid lazy postgres URL");
        Self {
            pool,
            auth,
            cors_origins: cfg.cors_origins,
            hub,
        }
    }
}

impl HasCorsOrigins for AnimaState {
    fn cors_origins(&self) -> &[String] {
        &self.cors_origins
    }
}

/// Build the Anima Arena router, mounting all REST and realtime PvP WebSocket
/// endpoints under both `/api/battle-pets/*` and `/api/anima-arena/*`.
pub fn router(state: AnimaState) -> Router {
    let mut app = Router::new();
    for prefix in ["/api/battle-pets", "/api/anima-arena"] {
        app = app
            .route(&format!("{prefix}/starters"), get(starters))
            .route(&format!("{prefix}/catalog"), get(catalog))
            .route(&format!("{prefix}/my-creatures"), get(my_creatures))
            .route(&format!("{prefix}/adopt-starter"), post(adopt_starter))
            .route(&format!("{prefix}/train/:creature_id"), post(train))
            .route(&format!("{prefix}/evolve/:creature_id"), post(evolve))
            .route(&format!("{prefix}/battle/pve"), post(pve_battle))
            .route(&format!("{prefix}/social/tamers"), get(social_tamers))
            .route(&format!("{prefix}/social/interact"), post(social_interact))
            .route(&format!("{prefix}/leaderboard"), get(pvp_leaderboard))
            .route(&format!("{prefix}/pvp/leaderboard"), get(pvp_leaderboard))
            .route(&format!("{prefix}/pvp/profile"), get(pvp_profile))
            .route(&format!("{prefix}/pvp/matches"), get(pvp_matches))
            .route(&format!("{prefix}/realtime/ticket"), post(realtime_ticket))
            .route(&format!("{prefix}/pvp/ticket"), post(realtime_ticket))
            .route(
                &format!("{prefix}/ws/pvp/:room"),
                get(crate::ws::ws_upgrade),
            );
    }
    app.with_state(state)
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
    let outcome = battle::simulate_full_pve_battle_in_stage(&combatant, &opponent, &body.stage_id);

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
// PvP Leaderboard & History
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
struct LeaderboardQuery {
    #[serde(default)]
    limit: Option<i64>,
}

#[derive(Deserialize, Default)]
struct MatchHistoryQuery {
    #[serde(default)]
    guest_id: Option<String>,
    #[serde(default)]
    limit: Option<i64>,
}

#[derive(Serialize)]
struct LeaderboardEntryResponse {
    rank: usize,
    guest_id: String,
    display_name: String,
    avatar_species_id: String,
    rating: i32,
    wins: i32,
    losses: i32,
    streak: i32,
    updated_at: chrono::NaiveDateTime,
}

#[derive(Serialize)]
struct LeaderboardResponse {
    total_players: i64,
    entries: Vec<LeaderboardEntryResponse>,
}

async fn pvp_leaderboard(
    State(state): State<AnimaState>,
    Query(query): Query<LeaderboardQuery>,
) -> Response {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let rows = match repo::list_pvp_leaderboard(&state.pool, limit).await {
        Ok(rows) => rows,
        Err(err) => return db_error(err),
    };
    let total_players = match repo::count_pvp_players(&state.pool).await {
        Ok(cnt) => cnt,
        Err(err) => return db_error(err),
    };
    let entries = rows
        .into_iter()
        .enumerate()
        .map(|(idx, r)| LeaderboardEntryResponse {
            rank: idx + 1,
            guest_id: r.guest_id,
            display_name: r.display_name,
            avatar_species_id: r.avatar_species_id,
            rating: r.rating,
            wins: r.wins,
            losses: r.losses,
            streak: r.streak,
            updated_at: r.updated_at,
        })
        .collect();
    Json(LeaderboardResponse {
        total_players,
        entries,
    })
    .into_response()
}

async fn pvp_profile(State(state): State<AnimaState>, Query(query): Query<GuestQuery>) -> Response {
    let guest_id = query.guest_id.trim();
    if guest_id.is_empty() {
        return fail(StatusCode::BAD_REQUEST, "guest_id is required.");
    }
    match repo::get_pvp_rating(&state.pool, guest_id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => Json(json!({
            "guest_id": guest_id,
            "rating": 1000,
            "wins": 0,
            "losses": 0,
            "streak": 0,
        }))
        .into_response(),
        Err(err) => db_error(err),
    }
}

async fn pvp_matches(
    State(state): State<AnimaState>,
    Query(query): Query<MatchHistoryQuery>,
) -> Response {
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    match repo::list_pvp_matches(&state.pool, query.guest_id.as_deref(), limit).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

// ---------------------------------------------------------------------------
// Realtime ticket
// ---------------------------------------------------------------------------

fn append_ticket_query(base: &str, ticket: &str) -> String {
    if base.contains("ticket=") {
        base.to_string()
    } else if base.contains('?') {
        format!("{base}&ticket={ticket}")
    } else {
        format!("{base}?ticket={ticket}")
    }
}

async fn realtime_ticket(
    State(state): State<AnimaState>,
    headers: HeaderMap,
    Json(body): Json<RealtimeTicketRequest>,
) -> Response {
    let guest_id = body.guest_id.trim().to_string();
    if guest_id.is_empty() || guest_id.len() > 64 {
        return fail(
            StatusCode::BAD_REQUEST,
            "guest_id must be 1..=64 characters.",
        );
    }

    let raw_room = body.room_id.trim();
    let room_id = if raw_room.is_empty() {
        "lobby".to_string()
    } else {
        raw_room.to_string()
    };
    if room_id.len() > 64
        || room_id
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '?')
    {
        return fail(StatusCode::BAD_REQUEST, "Invalid room_id.");
    }

    let auth_user_id = extract_session_token(&headers)
        .and_then(|tok| state.auth.validate_session_token(&tok).ok())
        .map(|claims| claims.sub);

    let (ticket, expires_at) = match sign_ws_ticket(
        &state.auth,
        &guest_id,
        &room_id,
        auth_user_id.as_deref(),
        ANIMA_TICKET_TTL_SECS,
    ) {
        Ok(pair) => pair,
        Err(err) => {
            return fail(
                StatusCode::SERVICE_UNAVAILABLE,
                format!("Realtime ticket signing failed: {err}"),
            );
        }
    };

    let configured_ws = std::env::var("REALTIME_WS_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let base_ws_url = configured_ws.unwrap_or_else(|| format!("/api/battle-pets/ws/pvp/{room_id}"));
    let ws_url = append_ticket_query(&base_ws_url, &ticket);

    Json(RealtimeTicketResponse {
        ticket,
        ws_url,
        guest_id,
        room_id,
        expires_at,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::{header, Request};
    use tower::ServiceExt;

    fn test_state() -> AnimaState {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unconfigured:unconfigured@127.0.0.1:1/unconfigured")
            .expect("valid lazy URL");
        let auth = Arc::new(AuthService::new(
            "test-jwt-secret-that-is-32-bytes-minimum!!",
            "test-ticket-secret-32-bytes-minimum!!",
        ));
        let cors = vec!["https://play.devnexus.example".to_string()];
        AnimaState::with_security(pool, auth, cors)
    }

    #[tokio::test]
    async fn realtime_ticket_is_verifiable_and_aliased_on_both_prefixes() {
        let state = test_state();
        let app = router(state.clone());

        for path in [
            "/api/battle-pets/realtime/ticket",
            "/api/anima-arena/realtime/ticket",
            "/api/battle-pets/pvp/ticket",
            "/api/anima-arena/pvp/ticket",
        ] {
            let req = Request::builder()
                .method("POST")
                .uri(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"guest_id":"tamer-alpha","room_id":"arena-7"}"#,
                ))
                .expect("request");

            let resp = app.clone().oneshot(req).await.expect("response");
            assert_eq!(resp.status(), StatusCode::OK, "path={path}");

            let bytes = to_bytes(resp.into_body(), 16 * 1024).await.expect("body");
            let json: Value = serde_json::from_slice(&bytes).expect("json");
            let ticket = json["ticket"].as_str().expect("ticket");
            let ws_url = json["ws_url"].as_str().expect("ws_url");
            assert!(
                ws_url.contains("?ticket="),
                "ws_url must embed query ticket for FE compatibility: {ws_url}"
            );

            let verified = crate::security::validate_ws_ticket(&state.auth, ticket, "arena-7")
                .expect("signed ticket validates");
            assert_eq!(verified.guest_id, "tamer-alpha");
            assert_eq!(verified.room_id, "arena-7");
        }
    }

    #[tokio::test]
    async fn ws_upgrade_rejects_missing_tampered_wrong_room_ticket_and_bad_origin() {
        let state = test_state();
        let app = router(state.clone());
        let (ticket, _) =
            sign_ws_ticket(&state.auth, "tamer-1", "lobby", None, 60).expect("ticket");

        // 1. Disallowed browser Origin -> 403
        let bad_origin_req = Request::builder()
            .uri(format!("/api/anima-arena/ws/pvp/lobby?ticket={ticket}"))
            .header(header::ORIGIN, "https://evil.attacker.invalid")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(bad_origin_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 2. Missing ticket -> 401
        let missing_req = Request::builder()
            .uri("/api/battle-pets/ws/pvp/lobby")
            .header(header::ORIGIN, "https://play.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(missing_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

        // 3. Tampered signature -> 403
        let mut tampered = ticket.clone();
        let last = if tampered.ends_with('A') { 'B' } else { 'A' };
        tampered.pop();
        tampered.push(last);
        let tampered_req = Request::builder()
            .uri(format!("/api/anima-arena/ws/pvp/lobby?ticket={tampered}"))
            .header(header::ORIGIN, "https://play.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(tampered_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 4. Ticket scoped to "lobby" used on room "other" -> 403
        let wrong_room_req = Request::builder()
            .uri(format!("/api/anima-arena/ws/pvp/other?ticket={ticket}"))
            .header(header::ORIGIN, "https://play.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(wrong_room_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 5. Regular login JWT (without anima:ws scope) -> 403
        let (login_jwt, _) = state
            .auth
            .issue_session_token("tamer-1", None, None, &[], &["user".to_string()])
            .expect("jwt");
        let jwt_req = Request::builder()
            .uri(format!("/api/anima-arena/ws/pvp/lobby?ticket={login_jwt}"))
            .header(header::ORIGIN, "https://play.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(jwt_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 6. Valid ticket + allowed Origin reaches WebSocketUpgrade extractor (not 401/403)
        let ok_req = Request::builder()
            .uri(format!("/api/anima-arena/ws/pvp/lobby?ticket={ticket}"))
            .header(header::ORIGIN, "https://play.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.oneshot(ok_req).await.expect("resp");
        assert!(
            matches!(
                resp.status(),
                StatusCode::BAD_REQUEST | StatusCode::UPGRADE_REQUIRED
            ),
            "expected WS handshake requirement after passing auth, got {}",
            resp.status()
        );
    }
}
