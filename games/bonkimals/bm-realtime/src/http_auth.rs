use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::Utc;
use std::sync::Arc;
use uuid::Uuid;

use bm_protocol::{BMGameMode, BMMapId, RoomConfig};
use core_auth::{extract_session_token, hash_token_sha256, AuthService};
use core_db::DbPool;

use crate::room_manager::RoomManager;
use crate::room_types::{PlayerInfo, RoomError, RoomManagerConfig, RoomState};

#[derive(Debug, serde::Deserialize)]
pub struct CreateRoomQuery {
    pub player_name: Option<String>,
    pub plushie_type: Option<String>,
    pub is_guest: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
pub struct CreateRoomV2Body {
    pub game_type: Option<String>,
    pub max_players: Option<u8>,
    pub map_id: Option<String>,
    pub win_target: Option<u32>,
    #[serde(default)]
    pub team_mode: Option<bool>,
    #[serde(default)]
    pub bot_count: Option<u8>,
    #[serde(default)]
    pub bot_difficulty: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
pub struct JoinRoomQuery {
    pub player_name: Option<String>,
    pub plushie_type: Option<String>,
    pub password: Option<String>,
    pub is_guest: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
pub struct ReadyQuery {
    pub ready: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct LeaveQuery {
    pub player_id: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct RoomInfo {
    pub room_code: String,
    pub state: RoomState,
    pub config: RoomConfig,
    pub players: Vec<PlayerInfoPublic>,
    pub host_id: Option<Uuid>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct PlayerInfoPublic {
    pub id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub is_host: bool,
    pub is_ready: bool,
    #[serde(default)]
    pub team_id: Option<u8>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub accessory: String,
    #[serde(default)]
    pub is_bot: bool,
    pub is_guest: bool,
}

impl From<PlayerInfo> for PlayerInfoPublic {
    fn from(p: PlayerInfo) -> Self {
        Self {
            id: p.id,
            name: p.name,
            plushie_type: p.plushie_type,
            is_host: p.is_host,
            is_ready: p.is_ready,
            team_id: p.team_id,
            color: p.color,
            accessory: p.accessory,
            is_bot: p.is_bot,
            is_guest: p.is_guest,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub room_manager: RoomManager,
    pub auth_service: Arc<AuthService>,
    pub db: Option<Arc<DbPool>>,
    pub cors_origins: Vec<String>,
}

pub fn build_bm_state(
    auth_service: Arc<AuthService>,
    db: Option<Arc<DbPool>>,
    cors_origins: Vec<String>,
) -> Arc<AppState> {
    Arc::new(AppState {
        room_manager: RoomManager::new(RoomManagerConfig::default()),
        auth_service,
        db,
        cors_origins,
    })
}

#[derive(Debug, serde::Deserialize)]
pub struct TicketRequest {
    pub room_code: String,
}

#[derive(Debug, serde::Serialize)]
pub struct TicketResponse {
    pub ticket: String,
    pub ws_url: String,
    pub player_id: String,
    pub room_id: String,
    pub room_code: String,
    pub expires_at: i64,
    pub protocol_version: u32,
}

pub fn json_err(status: StatusCode, detail: &str) -> Response {
    (status, Json(serde_json::json!({ "detail": detail }))).into_response()
}

pub fn session_player_id(headers: &HeaderMap, auth_service: &AuthService) -> Option<Uuid> {
    let token = extract_session_token(headers)?;
    let claims = auth_service.validate_session_token(&token).ok()?;
    Uuid::parse_str(&claims.sub).ok()
}

pub fn bearer_bm_player_id(
    headers: &HeaderMap,
    auth_service: &AuthService,
) -> std::result::Result<Uuid, (StatusCode, &'static str)> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or((StatusCode::UNAUTHORIZED, "Not authenticated"))?;
    let claims = auth_service
        .validate_bm_room_token(token)
        .map_err(|_| (StatusCode::UNAUTHORIZED, "Invalid token"))?;
    Uuid::parse_str(&claims.player_id).map_err(|_| (StatusCode::BAD_REQUEST, "Invalid player ID"))
}

pub fn map_room_error(err: RoomError, conflict_msg: &str) -> Response {
    match err {
        RoomError::NotFound(_) => json_err(StatusCode::NOT_FOUND, "Room not found"),
        RoomError::NotHost => json_err(StatusCode::FORBIDDEN, "Only host may perform this action"),
        RoomError::PlayerNotInRoom(_) => json_err(StatusCode::FORBIDDEN, "Not a room member"),
        RoomError::GameAlreadyStarted => json_err(StatusCode::CONFLICT, "Match already active"),
        RoomError::InvalidStateTransition => json_err(StatusCode::CONFLICT, conflict_msg),
        RoomError::ShuttingDown => json_err(StatusCode::SERVICE_UNAVAILABLE, "Server restarting"),
        other => json_err(StatusCode::BAD_REQUEST, &other.to_string()),
    }
}

pub fn parse_game_mode(s: &str) -> Option<BMGameMode> {
    match s {
        "color_rush" => Some(BMGameMode::ColorRush),
        "plushie_knockout" => Some(BMGameMode::PlushieKnockout),
        "gummy_candy_rush" => Some(BMGameMode::GummyCandyRush),
        "party_cup" => Some(BMGameMode::PartyCup),
        _ => None,
    }
}

pub fn parse_map_id(s: &str) -> Option<BMMapId> {
    match s {
        "steaming_dimsum_table" => Some(BMMapId::SteamingDimsumTable),
        "floating_ducky_tub" => Some(BMMapId::FloatingDuckyTub),
        "gummy_spring_box" => Some(BMMapId::GummySpringBox),
        "tet_candy_tray" => Some(BMMapId::TetCandyTray),
        "boba_milk_tea_factory" => Some(BMMapId::BobaMilkTeaFactory),
        "toy_train_station" => Some(BMMapId::ToyTrainStation),
        "velvet_valley" => Some(BMMapId::VelvetValley),
        "sweet_canyon" => Some(BMMapId::SweetCanyon),
        "marshmallow_maze" => Some(BMMapId::MarshmallowMaze),
        "gummy_plains" => Some(BMMapId::GummyPlains),
        "cotton_peaks" => Some(BMMapId::CottonPeaks),
        "bouncy_arena" => Some(BMMapId::BouncyArena),
        _ => None,
    }
}

pub async fn create_ticket(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<TicketRequest>,
) -> impl IntoResponse {
    let Some(token) = extract_session_token(&headers) else {
        return json_err(StatusCode::UNAUTHORIZED, "Not authenticated");
    };
    let Ok(claims) = state.auth_service.validate_session_token(&token) else {
        return json_err(StatusCode::UNAUTHORIZED, "Invalid or expired token");
    };
    let Some(db) = state.db.as_ref().cloned() else {
        return json_err(StatusCode::SERVICE_UNAVAILABLE, "Database not configured");
    };
    if db
        .is_session_revoked(&hash_token_sha256(&token))
        .await
        .unwrap_or(false)
    {
        return json_err(StatusCode::UNAUTHORIZED, "Session revoked or expired");
    }
    let Some(room_entry) = state.room_manager.get_room(&body.room_code) else {
        return json_err(StatusCode::NOT_FOUND, "Room not found");
    };
    let Ok(pid) = Uuid::parse_str(&claims.sub) else {
        return json_err(StatusCode::UNAUTHORIZED, "Invalid user ID");
    };
    let (room_id, in_room) = {
        let room = room_entry.read();
        (room.room_id.to_string(), room.players.contains_key(&pid))
    };
    if !in_room {
        return json_err(StatusCode::FORBIDDEN, "Join room before requesting ticket");
    }

    let (ticket, expires_in) = match state
        .auth_service
        .issue_ticket(&db, &claims.sub, &room_id, &body.room_code)
        .await
    {
        Ok(t) => t,
        Err(e) => {
            return json_err(
                StatusCode::SERVICE_UNAVAILABLE,
                &format!("Unable to issue ticket: {e}"),
            )
        }
    };
    let ws_scheme = if headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.contains("https"))
    {
        "wss"
    } else {
        "ws"
    };
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:3000");

    (
        StatusCode::OK,
        Json(TicketResponse {
            ticket,
            ws_url: format!("{ws_scheme}://{host}/api/bonkimals/ws/v2"),
            player_id: claims.sub,
            room_id,
            room_code: body.room_code,
            expires_at: Utc::now().timestamp() + expires_in,
            protocol_version: 2,
        }),
    )
        .into_response()
}

pub async fn get_match_result(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    let Some(db) = state.db.as_ref().cloned() else {
        return json_err(StatusCode::SERVICE_UNAVAILABLE, "Database not configured");
    };
    match db.find_match_by_room_code(&room_code).await {
        Ok(Some(m)) => {
            let players: Vec<serde_json::Value> = db
                .get_match_players(&m.id)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|p| {
                    serde_json::json!({
                        "player_id": p.subject_id,
                        "display_name": p.display_name_snapshot,
                        "is_guest": p.is_guest,
                        "score": p.score,
                        "placement": p.placement,
                        "outcome": p.outcome,
                        "safe_rounds": p.safe_rounds,
                        "connected_end_state": p.connected_end_state,
                    })
                })
                .collect();
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "match_id": m.id,
                    "room_code": m.room_code,
                    "game_type": m.game_type,
                    "status": m.status,
                    "player_count": m.player_count,
                    "started_at": m.started_at,
                    "ended_at": m.ended_at,
                    "duration_ms": m.duration_ms,
                    "result_summary": m.result_summary,
                    "players": players,
                })),
            )
                .into_response()
        }
        Ok(None) => json_err(StatusCode::NOT_FOUND, "Match result not found"),
        Err(e) => json_err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Database error: {e}"),
        ),
    }
}
