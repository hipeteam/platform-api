use axum::{
    extract::{FromRequestParts, Path, Query, State, WebSocketUpgrade},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Json},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use futures::{SinkExt, StreamExt};
use std::sync::Arc;
use uuid::Uuid;

use crate::{PlayerInfo, RoomConfig, RoomManager, RoomManagerConfig, RoomState};
use bm_protocol::{
    ClientInput, ClientMessage, ClientMessageType, JoinRoomPayload, ServerMessage,
    ServerMessageType,
};
use core_auth::{extract_session_token, hash_token_sha256, AuthService};
use core_db::DbPool;

#[derive(Clone)]
pub struct AppState {
    pub room_manager: RoomManager,
    pub auth_service: Arc<AuthService>,
    pub db: Option<Arc<DbPool>>,
    /// Normalized `CORS_ORIGINS` allowlist, shared with the WebSocket `Origin` gate.
    pub cors_origins: Vec<String>,
}

/// Construct shared state for the Bonkimals realtime router.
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
struct CreateRoomQuery {
    player_name: Option<String>,
    plushie_type: Option<String>,
    is_guest: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
struct CreateRoomV2Body {
    game_type: Option<String>,
    max_players: Option<u8>,
    map_id: Option<String>,
    win_target: Option<u32>,
}

#[derive(Debug, serde::Deserialize)]
struct JoinRoomQuery {
    player_name: Option<String>,
    plushie_type: Option<String>,
    password: Option<String>,
    is_guest: Option<bool>,
}

#[derive(Debug, serde::Deserialize)]
struct ReadyQuery {
    ready: bool,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RoomInfo {
    room_code: String,
    state: RoomState,
    config: RoomConfig,
    players: Vec<PlayerInfoPublic>,
    host_id: Option<Uuid>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct PlayerInfoPublic {
    id: Uuid,
    name: String,
    plushie_type: String,
    is_host: bool,
    is_ready: bool,
    is_guest: bool,
}

impl From<PlayerInfo> for PlayerInfoPublic {
    fn from(p: PlayerInfo) -> Self {
        Self {
            id: p.id,
            name: p.name,
            plushie_type: p.plushie_type,
            is_host: p.is_host,
            is_ready: p.is_ready,
            is_guest: p.is_guest,
        }
    }
}

/// Resolve the authenticated user's UUID from the session (Bearer or Cookie) token.
///
/// Using the session identity as the room `player_id` keeps create/join/ticket/
/// WS-input consistent: the same UUID identifies the player across REST and the
/// realtime socket. Falls back to a random UUID when unauthenticated (e.g. local
/// guest flows) so the endpoints remain usable.
fn session_player_id(headers: &HeaderMap, auth_service: &AuthService) -> Option<Uuid> {
    let token = extract_session_token(headers)?;
    let claims = auth_service.validate_session_token(&token).ok()?;
    Uuid::parse_str(&claims.sub).ok()
}

async fn create_room(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<CreateRoomQuery>,
) -> impl IntoResponse {
    let player_id = session_player_id(&headers, &state.auth_service).unwrap_or_else(Uuid::new_v4);
    let config = RoomConfig::default();
    let player_name = params.player_name.unwrap_or_else(|| "Player".to_string());
    let plushie_type = params.plushie_type.unwrap_or_else(|| "bo".to_string());
    let is_guest = params.is_guest.unwrap_or(false);

    match state.room_manager.create_room(
        player_id,
        player_name,
        plushie_type,
        Some(config),
        is_guest,
    ) {
        Ok((room_code, _)) => {
            let (token, _) = match state
                .auth_service
                .issue_bm_room_token(player_id, &room_code, is_guest)
            {
                Ok(t) => t,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({"detail": format!("Token error: {}", e)})),
                    )
                        .into_response();
                }
            };
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "room_code": room_code,
                    "player_id": player_id,
                    "token": token,
                })),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn create_room_v2(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<CreateRoomV2Body>,
) -> impl IntoResponse {
    let player_id = session_player_id(&headers, &state.auth_service).unwrap_or_else(Uuid::new_v4);

    let mut config = RoomConfig::default();

    if let Some(gt) = &body.game_type {
        config.mode = match gt.as_str() {
            "color_rush" => bm_protocol::BMGameMode::ColorRush,
            "plushie_knockout" => bm_protocol::BMGameMode::PlushieKnockout,
            "gummy_candy_rush" => bm_protocol::BMGameMode::GummyCandyRush,
            "party_cup" => bm_protocol::BMGameMode::PartyCup,
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"detail": format!("Unknown game_type: {}", gt)})),
                )
                    .into_response()
            }
        };
    }

    if let Some(mp) = body.max_players {
        if !(2..=10).contains(&mp) {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "max_players must be 2-10"})),
            )
                .into_response();
        }
        config.max_players = mp;
    }

    if let Some(win_target) = body.win_target {
        if !(1..=9).contains(&win_target) {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "win_target must be 1-9"})),
            )
                .into_response();
        }
        config.win_target = win_target;
    }

    if let Some(map_str) = &body.map_id {
        config.map_id = match map_str.as_str() {
            "steaming_dimsum_table" => bm_protocol::BMMapId::SteamingDimsumTable,
            "floating_ducky_tub" => bm_protocol::BMMapId::FloatingDuckyTub,
            "gummy_spring_box" => bm_protocol::BMMapId::GummySpringBox,
            "tet_candy_tray" => bm_protocol::BMMapId::TetCandyTray,
            "boba_milk_tea_factory" => bm_protocol::BMMapId::BobaMilkTeaFactory,
            "toy_train_station" => bm_protocol::BMMapId::ToyTrainStation,
            "velvet_valley" => bm_protocol::BMMapId::VelvetValley,
            "sweet_canyon" => bm_protocol::BMMapId::SweetCanyon,
            "marshmallow_maze" => bm_protocol::BMMapId::MarshmallowMaze,
            "gummy_plains" => bm_protocol::BMMapId::GummyPlains,
            "cotton_peaks" => bm_protocol::BMMapId::CottonPeaks,
            "bouncy_arena" => bm_protocol::BMMapId::BouncyArena,
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"detail": format!("Unknown map_id: {}", map_str)})),
                )
                    .into_response()
            }
        };
    }

    let player_name = "Player".to_string();
    let plushie_type = "bo".to_string();
    let is_guest = false;

    match state.room_manager.create_room(
        player_id,
        player_name,
        plushie_type,
        Some(config.clone()),
        is_guest,
    ) {
        Ok((room_code, _)) => {
            let (jwt, _) = match state
                .auth_service
                .issue_bm_room_token(player_id, &room_code, is_guest)
            {
                Ok(t) => t,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({"detail": format!("Token error: {}", e)})),
                    )
                        .into_response();
                }
            };
            let room_id = state
                .room_manager
                .get_room(&room_code)
                .map(|r| r.read().room_id.to_string())
                .unwrap_or_default();

            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "room_code": room_code,
                    "room_id": room_id,
                    "host_player_id": player_id.to_string(),
                    "status": "lobby",
                    "player_count": 1,
                    "max_players": config.max_players,
                    "game_type": body.game_type.unwrap_or_else(|| "plushie_knockout".to_string()),
                    "token": jwt,
                })),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"detail": e.to_string()})),
        )
            .into_response(),
    }
}

async fn join_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
    Query(params): Query<JoinRoomQuery>,
) -> impl IntoResponse {
    let player_id = session_player_id(&headers, &state.auth_service).unwrap_or_else(Uuid::new_v4);
    let player_name = params.player_name.unwrap_or_else(|| "Player".to_string());
    let plushie_type = params.plushie_type.unwrap_or_else(|| "bo".to_string());
    let is_guest = params.is_guest.unwrap_or(false);

    match state.room_manager.join_room(
        &room_code,
        player_id,
        player_name,
        plushie_type,
        params.password,
        is_guest,
    ) {
        Ok(()) => {
            let (token, _) = match state
                .auth_service
                .issue_bm_room_token(player_id, &room_code, is_guest)
            {
                Ok(t) => t,
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(serde_json::json!({"detail": format!("Token error: {}", e)})),
                    )
                        .into_response();
                }
            };
            state.room_manager.broadcast_room_state(&room_code);
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "room_code": room_code,
                    "player_id": player_id,
                    "token": token,
                })),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn set_ready(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    Query(params): Query<ReadyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(|s| s.to_string());

    let token = match token {
        Some(t) => t,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Not authenticated"})),
            )
                .into_response()
        }
    };

    let claims = match state.auth_service.validate_bm_room_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Invalid token"})),
            )
                .into_response()
        }
    };

    let player_id = match Uuid::parse_str(&claims.player_id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "Invalid player ID"})),
            )
                .into_response()
        }
    };

    match state.room_manager.set_ready(player_id, params.ready) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state
                .room_manager
                .get_room_info(&room_code, Some(player_id))
            {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"detail": e.to_string()})),
        )
            .into_response(),
    }
}

async fn get_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    if let Some(room_arc) = state.room_manager.get_room(&room_code) {
        let room_guard = room_arc.read();
        let players: Vec<PlayerInfoPublic> = room_guard
            .players
            .values()
            .cloned()
            .map(Into::into)
            .collect();

        (
            StatusCode::OK,
            Json(RoomInfo {
                room_code: room_guard.code.clone(),
                state: room_guard.state,
                config: room_guard.config.clone(),
                players,
                host_id: room_guard.host_id,
            }),
        )
            .into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Room not found"})),
        )
            .into_response()
    }
}

async fn list_rooms(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let room_codes = state.room_manager.list_rooms();
    let mut rooms = Vec::new();

    for room_code in room_codes {
        if let Some(room_arc) = state.room_manager.get_room(&room_code) {
            let room = room_arc.read();
            let players: Vec<PlayerInfoPublic> =
                room.players.values().cloned().map(Into::into).collect();
            rooms.push(RoomInfo {
                room_code: room.code.clone(),
                state: room.state,
                config: room.config.clone(),
                players,
                host_id: room.host_id,
            });
        }
    }
    (StatusCode::OK, Json(rooms)).into_response()
}

#[derive(Debug, serde::Deserialize)]
struct TicketRequest {
    room_code: String,
}

#[derive(Debug, serde::Serialize)]
struct TicketResponse {
    ticket: String,
    ws_url: String,
    player_id: String,
    room_id: String,
    room_code: String,
    expires_at: i64,
    protocol_version: u32,
}

async fn create_ticket(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<TicketRequest>,
) -> impl IntoResponse {
    let token = match extract_session_token(&headers) {
        Some(t) => t,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Not authenticated"})),
            )
                .into_response();
        }
    };

    let claims = match state.auth_service.validate_session_token(&token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Invalid or expired token"})),
            )
                .into_response();
        }
    };

    let db = match &state.db {
        Some(d) => d.clone(),
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({"detail": "Database not configured"})),
            )
                .into_response();
        }
    };

    if db
        .is_session_revoked(&hash_token_sha256(&token))
        .await
        .unwrap_or(false)
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"detail": "Session revoked or expired"})),
        )
            .into_response();
    }

    let room_entry = match state.room_manager.get_room(&body.room_code) {
        Some(r) => r,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"detail": "Room not found"})),
            )
                .into_response();
        }
    };

    let (room_id, player_in_room) = {
        let room = room_entry.read();
        let player_id = claims.sub.clone();
        let pid = match Uuid::parse_str(&player_id) {
            Ok(id) => id,
            Err(_) => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({"detail": "Invalid user ID"})),
                )
                    .into_response();
            }
        };
        let in_room = room.players.contains_key(&pid);
        (room.room_id.to_string(), in_room)
    };

    if !player_in_room {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"detail": "Join room before requesting ticket"})),
        )
            .into_response();
    }

    let subject_id = claims.sub.clone();
    let room_code_clone = body.room_code.clone();
    let room_id_clone = room_id.clone();

    let (ticket, expires_in) = match state
        .auth_service
        .issue_ticket(&db, &subject_id, &room_id_clone, &room_code_clone)
        .await
    {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({"detail": format!("Unable to issue ticket: {}", e)})),
            )
                .into_response();
        }
    };

    let expires_at = Utc::now().timestamp() + expires_in;

    let ws_scheme = if headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.contains("https"))
        .unwrap_or(false)
    {
        "wss"
    } else {
        "ws"
    };

    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:3000");

    let ws_url = format!("{}://{}/api/bonkimals/ws/v2", ws_scheme, host);

    (
        StatusCode::OK,
        Json(TicketResponse {
            ticket,
            ws_url,
            player_id: subject_id,
            room_id,
            room_code: body.room_code,
            expires_at,
            protocol_version: 2,
        }),
    )
        .into_response()
}

#[derive(Debug, serde::Deserialize)]
struct LeaveQuery {
    player_id: Option<String>,
}

async fn leave_room(
    State(state): State<Arc<AppState>>,
    Path(_room_code): Path<String>,
    headers: HeaderMap,
    Query(params): Query<LeaveQuery>,
) -> impl IntoResponse {
    let player_id = if let Some(ref pid) = params.player_id {
        match Uuid::parse_str(pid) {
            Ok(id) => id,
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"detail": "Invalid player ID"})),
                )
                    .into_response()
            }
        }
    } else if let Some(token) = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
    {
        match state.auth_service.validate_bm_room_token(token) {
            Ok(c) => match Uuid::parse_str(&c.player_id) {
                Ok(id) => id,
                Err(_) => {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({"detail": "Invalid token player ID"})),
                    )
                        .into_response()
                }
            },
            Err(_) => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(serde_json::json!({"detail": "Invalid token"})),
                )
                    .into_response()
            }
        }
    } else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"detail": "Not authenticated"})),
        )
            .into_response();
    };

    match state.room_manager.leave_room(player_id) {
        Ok(code) => {
            state.room_manager.broadcast_room_state(&code);
            match state.room_manager.get_room_info(&code, Some(player_id)) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => match e {
            crate::RoomError::NotFound(_) => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"detail": "Room not found"})),
            )
                .into_response(),
            crate::RoomError::PlayerNotInRoom(_) => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"detail": "Not a room member"})),
            )
                .into_response(),
            _ => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": e.to_string()})),
            )
                .into_response(),
        },
    }
}

#[derive(Debug, serde::Deserialize)]
#[allow(dead_code)]
struct StartMatchBody {
    skip_countdown: Option<bool>,
    party_cup: Option<bool>,
}

async fn start_match(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
    _body: Option<Json<StartMatchBody>>,
) -> impl IntoResponse {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));

    let token = match token {
        Some(t) => t,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Not authenticated"})),
            )
                .into_response()
        }
    };

    let claims = match state.auth_service.validate_bm_room_token(token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Invalid token"})),
            )
                .into_response()
        }
    };

    let player_id = match Uuid::parse_str(&claims.player_id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "Invalid player ID"})),
            )
                .into_response()
        }
    };

    match state.room_manager.start_game(player_id) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state.room_manager.get_match_status(&room_code) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => match e {
            crate::RoomError::NotFound(_) => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"detail": "Room not found"})),
            )
                .into_response(),
            crate::RoomError::NotHost => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"detail": "Only host can start match"})),
            )
                .into_response(),
            crate::RoomError::GameAlreadyStarted => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"detail": "Match already active"})),
            )
                .into_response(),
            crate::RoomError::InvalidStateTransition => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"detail": "Invalid state transition"})),
            )
                .into_response(),
            _ => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": e.to_string()})),
            )
                .into_response(),
        },
    }
}

async fn rematch_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));

    let token = match token {
        Some(t) => t,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Not authenticated"})),
            )
                .into_response()
        }
    };

    let claims = match state.auth_service.validate_bm_room_token(token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Invalid token"})),
            )
                .into_response()
        }
    };

    let player_id = match Uuid::parse_str(&claims.player_id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "Invalid player ID"})),
            )
                .into_response()
        }
    };

    match state.room_manager.rematch(player_id) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state.room_manager.get_match_status(&room_code) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => match e {
            crate::RoomError::NotFound(_) => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"detail": "Room not found"})),
            )
                .into_response(),
            crate::RoomError::NotHost => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"detail": "Only host can rematch"})),
            )
                .into_response(),
            crate::RoomError::InvalidStateTransition => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"detail": "Match is not finished"})),
            )
                .into_response(),
            _ => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": e.to_string()})),
            )
                .into_response(),
        },
    }
}

async fn cancel_start_match(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));

    let token = match token {
        Some(t) => t,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Not authenticated"})),
            )
                .into_response()
        }
    };

    let claims = match state.auth_service.validate_bm_room_token(token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Invalid token"})),
            )
                .into_response()
        }
    };

    let player_id = match Uuid::parse_str(&claims.player_id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "Invalid player ID"})),
            )
                .into_response()
        }
    };

    match state.room_manager.cancel_start(player_id) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state
                .room_manager
                .get_room_info(&room_code, Some(player_id))
            {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => match e {
            crate::RoomError::NotFound(_) => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"detail": "Room not found"})),
            )
                .into_response(),
            crate::RoomError::NotHost => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"detail": "Only host can cancel the countdown"})),
            )
                .into_response(),
            crate::RoomError::InvalidStateTransition => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({"detail": "No countdown in progress"})),
            )
                .into_response(),
            _ => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": e.to_string()})),
            )
                .into_response(),
        },
    }
}

async fn get_match_status(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    match state.room_manager.get_match_status(&room_code) {
        Ok(info) => (StatusCode::OK, Json(info)).into_response(),
        Err(crate::RoomError::NotFound(_)) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"detail": "Room not found"})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"detail": e.to_string()})),
        )
            .into_response(),
    }
}

async fn get_match_result(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    let db = match &state.db {
        Some(d) => d.clone(),
        None => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({"detail": "Database not configured"})),
            )
                .into_response()
        }
    };

    match db.find_match_by_room_code(&room_code).await {
        Ok(Some(m)) => {
            let players = db.get_match_players(&m.id).await.unwrap_or_default();
            let players_json: Vec<serde_json::Value> = players
                .iter()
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
                    "players": players_json,
                })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"detail": "Match result not found"})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"detail": format!("Database error: {}", e)})),
        )
            .into_response(),
    }
}

async fn reconnect_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));

    let token = match token {
        Some(t) => t,
        None => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Not authenticated"})),
            )
                .into_response()
        }
    };

    let claims = match state.auth_service.validate_bm_room_token(token) {
        Ok(c) => c,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"detail": "Invalid token"})),
            )
                .into_response()
        }
    };

    let player_id = match Uuid::parse_str(&claims.player_id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": "Invalid player ID"})),
            )
                .into_response()
        }
    };

    match state.room_manager.reconnect_member(&room_code, player_id) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state.room_manager.get_match_status(&room_code) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => match e {
            crate::RoomError::NotFound(_) => (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"detail": "Room not found"})),
            )
                .into_response(),
            crate::RoomError::PlayerNotInRoom(_) => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({"detail": "Not a room member"})),
            )
                .into_response(),
            _ => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"detail": e.to_string()})),
            )
                .into_response(),
        },
    }
}

#[derive(Debug, serde::Deserialize)]
struct WsQuery {
    room_code: Option<String>,
    token: Option<String>,
}

/// Refuses a WebSocket handshake whose browser `Origin` is outside
/// `CORS_ORIGINS` (migration plan §1.2).
///
/// Modelled as an extractor so the check runs *before* `WebSocketUpgrade`:
/// a foreign origin gets a clean `403` instead of an extractor rejection.
/// Requests without an `Origin` header (non-browser clients) pass through.
struct WsOriginGuard;

#[axum::async_trait]
impl FromRequestParts<Arc<AppState>> for WsOriginGuard {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        if crate::cors::ws_origin_allowed(parts.headers.get(header::ORIGIN), &state.cors_origins) {
            return Ok(Self);
        }
        tracing::warn!(
            origin = ?parts.headers.get(header::ORIGIN),
            "WebSocket upgrade refused: origin is not in CORS_ORIGINS"
        );
        Err(StatusCode::FORBIDDEN)
    }
}

async fn handle_socket(
    _origin_guard: WsOriginGuard,
    socket: WebSocketUpgrade,
    Query(params): Query<WsQuery>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let room_code = params.room_code.unwrap_or_default();
    let token = params.token.clone();
    socket.on_upgrade(move |ws| handle_websocket(ws, room_code, token, state))
}

async fn handle_websocket(
    ws: axum::extract::ws::WebSocket,
    room_code: String,
    ticket_token: Option<String>,
    state: Arc<AppState>,
) {
    let (mut ws_sender, mut ws_receiver) = ws.split();

    let room_manager = state.room_manager.clone();

    let mut broadcast_rx = match room_manager.subscribe_room(&room_code) {
        Some(rx) => rx,
        None => {
            let _ = ws_sender
                .send(axum::extract::ws::Message::Text(
                    serde_json::json!({"error": "Room not found"}).to_string(),
                ))
                .await;
            return;
        }
    };

    let (direct_tx, mut direct_rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    let send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                msg = broadcast_rx.recv() => {
                    match msg {
                        Ok(json) => {
                            if ws_sender.send(axum::extract::ws::Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                direct = direct_rx.recv() => {
                    match direct {
                        Some(json) => {
                            if ws_sender.send(axum::extract::ws::Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    let room_code_recv = room_code.clone();
    let mut player_id: Option<Uuid> = None;

    while let Some(msg) = ws_receiver.next().await {
        match msg {
            Ok(axum::extract::ws::Message::Text(text)) => {
                if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) {
                    match client_msg.message_type {
                        ClientMessageType::JoinRoom => {
                            if player_id.is_none() {
                                if let Ok(payload) =
                                    serde_json::from_value::<JoinRoomPayload>(client_msg.payload)
                                {
                                    let pid = if let Some(ref ticket) = ticket_token {
                                        if let Some(ref db) = state.db {
                                            match state
                                                .auth_service
                                                .verify_and_consume_ticket(db, ticket, &room_code)
                                                .await
                                            {
                                                Ok(claims) => {
                                                    if let Some(sub) =
                                                        claims.get("sub").and_then(|v| v.as_str())
                                                    {
                                                        match Uuid::parse_str(sub) {
                                                            Ok(uid) => {
                                                                tracing::info!("WS ticket verified for player {} in room {}", uid, room_code);
                                                                uid
                                                            }
                                                            Err(_) => {
                                                                let err = ServerMessage {
                                                                    message_type:
                                                                        ServerMessageType::Error,
                                                                    payload: serde_json::json!({"error": "Invalid subject in ticket"}),
                                                                };
                                                                if let Ok(json) =
                                                                    serde_json::to_string(&err)
                                                                {
                                                                    let _ = direct_tx.send(json);
                                                                }
                                                                continue;
                                                            }
                                                        }
                                                    } else {
                                                        let err = ServerMessage {
                                                            message_type: ServerMessageType::Error,
                                                            payload: serde_json::json!({"error": "Missing subject in ticket"}),
                                                        };
                                                        if let Ok(json) =
                                                            serde_json::to_string(&err)
                                                        {
                                                            let _ = direct_tx.send(json);
                                                        }
                                                        continue;
                                                    }
                                                }
                                                Err(e) => {
                                                    tracing::warn!(
                                                        "WS ticket validation failed: {}",
                                                        e
                                                    );
                                                    let err = ServerMessage {
                                                        message_type: ServerMessageType::Error,
                                                        payload: serde_json::json!({"error": "Ticket validation failed", "detail": e.to_string()}),
                                                    };
                                                    if let Ok(json) = serde_json::to_string(&err) {
                                                        let _ = direct_tx.send(json);
                                                    }
                                                    continue;
                                                }
                                            }
                                        } else {
                                            tracing::warn!("Ticket provided but database not configured, allowing join with new UUID");
                                            Uuid::new_v4()
                                        }
                                    } else {
                                        Uuid::new_v4()
                                    };

                                    player_id = Some(pid);
                                    match room_manager.join_room(
                                        &room_code,
                                        pid,
                                        payload.player_name,
                                        payload.plushie_type,
                                        None,
                                        payload.is_guest,
                                    ) {
                                        // AlreadyInRoom is idempotent: the player joined via
                                        // REST first (host/guest), the socket is a reconnect.
                                        Ok(()) | Err(crate::RoomError::AlreadyInRoom) => {
                                            let welcome = ServerMessage {
                                                message_type: ServerMessageType::Welcome,
                                                payload: serde_json::json!({
                                                    "player_id": pid,
                                                    "room_code": room_code,
                                                }),
                                            };
                                            if let Ok(json) = serde_json::to_string(&welcome) {
                                                let _ = direct_tx.send(json);
                                            }
                                            room_manager.broadcast_room_state(&room_code);
                                        }
                                        Err(e) => {
                                            let err = ServerMessage {
                                                message_type: ServerMessageType::Error,
                                                payload: serde_json::json!({"error": e.to_string()}),
                                            };
                                            if let Ok(json) = serde_json::to_string(&err) {
                                                let _ = direct_tx.send(json);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        ClientMessageType::Input => {
                            if let Some(pid) = player_id {
                                if let Ok(mut input) =
                                    serde_json::from_value::<ClientInput>(client_msg.payload)
                                {
                                    input.player_id = pid;
                                    if let Some(room_arc) = room_manager.get_room(&room_code_recv) {
                                        let mut room = room_arc.write();
                                        if let Some(sim) = &mut room.simulation {
                                            sim.queue_input(input);
                                        }
                                    }
                                }
                            }
                        }
                        ClientMessageType::Ready => {
                            if let Some(pid) = player_id {
                                let ready = client_msg
                                    .payload
                                    .get("ready")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false);
                                if room_manager.set_ready(pid, ready).is_ok() {
                                    room_manager.broadcast_room_state(&room_code_recv);
                                }
                            }
                        }
                        ClientMessageType::RequestStart => {
                            if let Some(pid) = player_id {
                                match room_manager.start_game(pid) {
                                    Ok(()) => {
                                        room_manager.broadcast_room_state(&room_code_recv);
                                    }
                                    Err(e) => {
                                        let err = ServerMessage {
                                            message_type: ServerMessageType::Error,
                                            payload: serde_json::json!({"error": e.to_string()}),
                                        };
                                        room_manager
                                            .broadcast_server_message(&room_code_recv, &err);
                                    }
                                }
                            }
                        }
                        ClientMessageType::Rematch => {
                            if let Some(pid) = player_id {
                                match room_manager.rematch(pid) {
                                    Ok(()) => {
                                        room_manager.broadcast_room_state(&room_code_recv);
                                    }
                                    Err(e) => {
                                        let err = ServerMessage {
                                            message_type: ServerMessageType::Error,
                                            payload: serde_json::json!({"error": e.to_string()}),
                                        };
                                        room_manager
                                            .broadcast_server_message(&room_code_recv, &err);
                                    }
                                }
                            }
                        }
                        ClientMessageType::UseSkill => {
                            if let Some(pid) = player_id {
                                let look_yaw = client_msg
                                    .payload
                                    .get("look_yaw")
                                    .and_then(|v| v.as_f64())
                                    .unwrap_or(0.0)
                                    as f32;
                                let mut input = ClientInput::new(pid, 0, 0);
                                input.flags = bm_protocol::BMInputFlags::SKILL;
                                input.look_yaw = look_yaw;
                                if let Some(room_arc) = room_manager.get_room(&room_code_recv) {
                                    let mut room = room_arc.write();
                                    if let Some(sim) = &mut room.simulation {
                                        sim.queue_input(input);
                                    }
                                }
                            }
                        }
                        ClientMessageType::Mash => {
                            if let Some(pid) = player_id {
                                let mash_count = client_msg
                                    .payload
                                    .get("count")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(1)
                                    as u32;
                                for _ in 0..mash_count {
                                    let mut input = ClientInput::new(pid, 0, 0);
                                    input.flags = bm_protocol::BMInputFlags::MASH;
                                    if let Some(room_arc) = room_manager.get_room(&room_code_recv) {
                                        let mut room = room_arc.write();
                                        if let Some(sim) = &mut room.simulation {
                                            sim.queue_input(input);
                                        }
                                    }
                                }
                            }
                        }
                        ClientMessageType::Haunt => {
                            if let Some(pid) = player_id {
                                let target_id = client_msg
                                    .payload
                                    .get("target_player_id")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| Uuid::parse_str(s).ok());
                                let mut input = ClientInput::new(pid, 0, 0);
                                input.flags = bm_protocol::BMInputFlags::HAUNT;
                                if let Some(room_arc) = room_manager.get_room(&room_code_recv) {
                                    let mut room = room_arc.write();
                                    if let Some(sim) = &mut room.simulation {
                                        sim.queue_input(input);
                                    }
                                }
                                let _ = target_id;
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(axum::extract::ws::Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }

    if let Some(pid) = player_id {
        let _ = room_manager.leave_room(pid);
        room_manager.broadcast_room_state(&room_code_recv);
    }

    send_task.abort();
}

async fn tick_simulation(state: Arc<AppState>) {
    let broadcast_hz: u64 = std::env::var("BONKIMALS_BROADCAST_HZ")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(|hz| hz.clamp(20, 60))
        .unwrap_or(30);
    let broadcast_ms = (1000 / broadcast_hz).max(16);
    let sim_interval = tokio::time::interval(tokio::time::Duration::from_millis(16));
    let broadcast_interval =
        tokio::time::interval(tokio::time::Duration::from_millis(broadcast_ms));
    tokio::pin!(sim_interval);
    tokio::pin!(broadcast_interval);

    let mut pending_finishes: std::collections::VecDeque<(String, Vec<serde_json::Value>)> =
        std::collections::VecDeque::new();

    loop {
        tokio::select! {
            _ = sim_interval.tick() => {
                let room_codes = state.room_manager.list_rooms();

                for room_code in &room_codes {
                    if let Some(room_arc) = state.room_manager.get_room(room_code) {
                        let mut room = room_arc.write();
                        if room.state == RoomState::InProgress || room.state == RoomState::Countdown || room.state == RoomState::RoundEnd {
                            if let Some(sim) = &mut room.simulation {
                                let _ = sim.tick();
                                let snapshot = sim.get_snapshot(room_code);
                                let new_state = match snapshot.phase {
                                    bm_protocol::BMPhase::Lobby => RoomState::Waiting,
                                    bm_protocol::BMPhase::Countdown => RoomState::Countdown,
                                    bm_protocol::BMPhase::Scramble => RoomState::InProgress,
                                    bm_protocol::BMPhase::RoundEnd => RoomState::RoundEnd,
                                    bm_protocol::BMPhase::MatchEnd => RoomState::Finished,
                                };
                                let was_finished = room.state == RoomState::Finished;
                                room.state = new_state;
                                let just_finished = !was_finished && room.state == RoomState::Finished;
                                if just_finished {
                                    let players_info: Vec<serde_json::Value> = snapshot.players.iter().map(|p| {
                                        serde_json::json!({
                                            "player_id": p.id.to_string(),
                                            "display_name": p.name,
                                            "score": p.score,
                                            "round_wins": p.round_wins,
                                            "is_guest": false,
                                        })
                                    }).collect();
                                    pending_finishes.push_back((room_code.clone(), players_info));
                                }
                            }
                        }
                    }
                }
            }
            _ = broadcast_interval.tick() => {
                let room_codes = state.room_manager.list_rooms();
                for room_code in room_codes {
                    if let Some(room_arc) = state.room_manager.get_room(&room_code) {
                        let snapshot = {
                            let room = room_arc.read();
                            if room.state == RoomState::InProgress || room.state == RoomState::Countdown || room.state == RoomState::RoundEnd {
                                room.simulation.as_ref().map(|sim| sim.get_snapshot(&room_code))
                            } else {
                                None
                            }
                        };
                        if let Some(mut snapshot) = snapshot {
                            // Compact delta optimization: omit heavy rig_poses for idle/ghost/eliminated players
                            for p in &mut snapshot.players {
                                if matches!(
                                    p.state,
                                    bm_protocol::BMPlayerState::Idle
                                        | bm_protocol::BMPlayerState::Eliminated
                                        | bm_protocol::BMPlayerState::Ghost
                                ) {
                                    p.rig_poses = None;
                                }
                            }
                            let server_msg = ServerMessage {
                                message_type: ServerMessageType::Snapshot,
                                payload: serde_json::to_value(snapshot).unwrap_or_default(),
                            };
                            state.room_manager.broadcast_server_message(&room_code, &server_msg);
                        }
                    }
                }

                while let Some((room_code, players_info)) = pending_finishes.pop_front() {
                    if let Some(ref db) = state.db {
                        let host_id = state.room_manager.get_room(&room_code)
                            .and_then(|r| r.read().host_id.map(|h| h.to_string()))
                            .unwrap_or_default();
                        let match_id = uuid::Uuid::new_v4().to_string();
                        let now = chrono::Utc::now();
                        let started_at = now - chrono::Duration::seconds(120);
                        let record = core_db::MatchRecord {
                            id: match_id.clone(),
                            room_code: room_code.clone(),
                            game_type: "plushie_knockout".to_string(),
                            host_subject_id: host_id.clone(),
                            status: "FINISHED".to_string(),
                            player_count: players_info.len() as i32,
                            started_at,
                            ended_at: now,
                            duration_ms: 120000,
                            config_version: "bm-v1".to_string(),
                            seed: None,
                            result_summary: serde_json::json!({
                                "rounds": 3,
                                "player_count": players_info.len(),
                                "players": players_info,
                            }),
                            created_at: now,
                        };
                        match db.create_match(&record).await {
                            Ok(_) => {
                                let mut player_records = Vec::new();
                                for (idx, p) in players_info.iter().enumerate() {
                                    let placement = (idx + 1) as i32;
                                    let outcome = if placement == 1 { "win" } else { "loss" };
                                    player_records.push(core_db::MatchPlayerRecord {
                                        id: uuid::Uuid::new_v4().to_string(),
                                        match_id: match_id.clone(),
                                        subject_id: p["player_id"].as_str().unwrap_or("").to_string(),
                                        display_name_snapshot: p["display_name"].as_str().unwrap_or("").to_string(),
                                        is_guest: p["is_guest"].as_bool().unwrap_or(false),
                                        score: p["score"].as_u64().unwrap_or(0) as i32,
                                        placement,
                                        outcome: outcome.to_string(),
                                        safe_rounds: p["round_wins"].as_u64().unwrap_or(0) as i32,
                                        stats: Some(serde_json::json!({"round_wins": p["round_wins"]})),
                                        connected_end_state: "connected".to_string(),
                                        created_at: now,
                                    });
                                }
                                let _ = db.create_match_players(&player_records).await;
                                tracing::info!("Match {} persisted for room {}", match_id, room_code);
                            }
                            Err(e) => {
                                tracing::warn!("Failed to persist match for room {}: {}", room_code, e);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Build the Bonkimals `Router` with only Bonkimals HTTP and WebSocket routes.
pub fn build_bm_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/bonkimals/rooms", post(create_room).get(list_rooms))
        .route("/api/bonkimals/rooms/v2", post(create_room_v2))
        .route("/api/bonkimals/rooms/:code", get(get_room))
        .route("/api/bonkimals/rooms/:code/join", post(join_room))
        .route("/api/bonkimals/rooms/:code/ready", post(set_ready))
        .route("/api/bonkimals/rooms/:code/leave", post(leave_room))
        .route("/api/bonkimals/rooms/:code/start", post(start_match))
        .route(
            "/api/bonkimals/rooms/:code/start/cancel",
            post(cancel_start_match),
        )
        .route("/api/bonkimals/rooms/:code/rematch", post(rematch_room))
        .route("/api/bonkimals/rooms/:code/match", get(get_match_status))
        .route(
            "/api/bonkimals/rooms/:code/match/result",
            get(get_match_result),
        )
        .route("/api/bonkimals/rooms/:code/reconnect", post(reconnect_room))
        .route("/api/bonkimals/rooms/ticket", post(create_ticket))
        .route("/api/bonkimals/ws/v2", get(handle_socket))
        .with_state(state)
}

/// Alias for [`build_bm_router`].
pub fn build_router(state: Arc<AppState>) -> Router {
    build_bm_router(state)
}

/// Spawn Bonkimals background simulation tick and stale-room cleanup tasks.
pub fn spawn_background_tasks(state: Arc<AppState>) {
    let state_tick = state.clone();
    tokio::spawn(async move {
        tick_simulation(state_tick).await;
    });

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            interval.tick().await;
            state.room_manager.cleanup_stale_rooms();
            for room_code in state.room_manager.list_rooms() {
                let _ = state.room_manager.try_migrate_host(&room_code);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn room_jwt_create_set_ready_and_leave_use_unified_auth_service() {
        let auth = Arc::new(AuthService::new(
            b"unified-room-jwt-secret-32-bytes!",
            b"unified-ticket-secret-32-bytes!!",
        ));
        let state = build_bm_state(auth, None, vec!["http://localhost:3000".to_string()]);
        let app = build_bm_router(state);

        let create_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/bonkimals/rooms?player_name=Host")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_resp.status(), StatusCode::OK);
        let create_bytes = axum::body::to_bytes(create_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let create_json: serde_json::Value = serde_json::from_slice(&create_bytes).unwrap();
        let room_code = create_json["room_code"].as_str().unwrap();
        let token = create_json["token"].as_str().unwrap();

        let ready_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/bonkimals/rooms/{room_code}/ready?ready=true"))
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ready_resp.status(), StatusCode::OK);

        let leave_resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/bonkimals/rooms/{room_code}/leave"))
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(leave_resp.status(), StatusCode::OK);
    }
}
