//! WebSocket handler for Rail Rush realtime gameplay.
//! Follows the AgentFlow `realtime` WS pattern: ticket auth + recv/send select loop.

use crate::protocol::{ClientMsg, MatchPhase, PlayerEntity, PlayerEntry, PlayerInput, ServerMsg};
use crate::realtime::RailRushState;
use crate::room::{Room, RoomManager};
use axum::{
    async_trait,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        FromRequestParts, Path, State,
    },
    http::{request::Parts, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Duration, Utc};
use core_auth::extract_session_token;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

/// WS auth scope required for Rail Rush.
const RAIL_RUSH_SCOPE: &str = "rail-rush:play";
/// Ticket TTL in seconds.
const TICKET_TTL_SECS: i64 = 120;

/// Auth extractor: validates `?ticket=` query param against the session JWT.
pub struct RealtimeAuth {
    pub user_id: String,
    pub user_name: String,
}

#[async_trait]
impl FromRequestParts<Arc<RailRushState>> for RealtimeAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<RailRushState>,
    ) -> Result<Self, Self::Rejection> {
        let query = parts.uri.query().unwrap_or("");
        let token = parse_query_param(query, "ticket");

        let token = match token {
            Some(t) => t,
            None => return Err(fail(StatusCode::UNAUTHORIZED, "Missing token")),
        };

        let claims = state
            .auth_service
            .validate_session_token(&token)
            .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))?;

        let now = time_now();
        let iat = claims.iat as i64;
        if iat > now + 5 || (now - iat) > TICKET_TTL_SECS {
            return Err(fail(StatusCode::UNAUTHORIZED, "Token expired"));
        }

        if !claims
            .scopes
            .iter()
            .any(|s| s == RAIL_RUSH_SCOPE || s == "*")
        {
            return Err(fail(
                StatusCode::FORBIDDEN,
                "Token lacks rail-rush:play scope",
            ));
        }

        let user_id = claims.sub.clone();
        let user_name = claims.name.unwrap_or_else(|| user_id.clone());

        Ok(RealtimeAuth { user_id, user_name })
    }
}

/// WS upgrade handler.
pub async fn ws_handler(
    Path(room_code): Path<String>,
    State(state): State<Arc<RailRushState>>,
    auth: RealtimeAuth,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| handle_connection(socket, state, auth, room_code))
}

/// Short-lived WS ticket response.
#[derive(Serialize)]
pub struct TicketResponse {
    pub ticket: String,
    pub ws_url: String,
    pub expires_in: i64,
    pub expires_at: String,
}

/// Issue a short-lived WS ticket (scoped JWT with `rail-rush:play` scope).
pub async fn issue_ticket(
    headers: HeaderMap,
    State(state): State<Arc<RailRushState>>,
) -> Result<Json<TicketResponse>, (StatusCode, Json<serde_json::Value>)> {
    // Extract session token from Cookie or Authorization header.
    let session_token = extract_session_token(&headers).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Missing session token" })),
        )
    })?;

    // Validate the session token.
    let claims = state
        .auth_service
        .validate_session_token(&session_token)
        .map_err(|_| {
            (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Invalid or expired session" })),
            )
        })?;

    // Issue a short-lived scoped ticket.
    let now = Utc::now();
    let exp = now + Duration::seconds(TICKET_TTL_SECS);
    let scopes = vec!["rail-rush:play".to_string()];
    let (ticket, _) = state
        .auth_service
        .issue_session_token(
            &claims.sub,
            claims.email.as_deref(),
            claims.name.as_deref(),
            &claims.roles,
            &scopes,
        )
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Failed to issue ticket" })),
            )
        })?;

    let expires_at = exp.to_rfc3339();
    Ok(Json(TicketResponse {
        ticket,
        ws_url: "/api/rail-rush/ws".to_string(),
        expires_in: TICKET_TTL_SECS,
        expires_at,
    }))
}

/// Per-connection recv/send loop.
async fn handle_connection(
    mut socket: WebSocket,
    state: Arc<RailRushState>,
    auth: RealtimeAuth,
    room_code: String,
) {
    let room = match state.room_manager.get(&room_code) {
        Some(r) => r,
        None => state.room_manager.create_room(),
    };

    // Ensure the 20Hz tick loop is running (spawned exactly once per room).
    state.room_manager.ensure_tick_loop(&room_code);

    // Add player to room sim.
    let spawn_x = 9.5 + (room.sim.read().players.len() as f32) * 1.2;
    let color_idx = (room.sim.read().players.len() as u8) % 6;
    let player = PlayerEntity::new(
        auth.user_id.clone(),
        auth.user_name.clone(),
        color_idx,
        spawn_x.min(46.0),
        8.0,
    );
    state.room_manager.add_player(&room_code, player.clone());

    // Get broadcast receiver.
    let mut rx = room.tx.subscribe();
    let ready_states = state.room_manager.get_ready_states(&room_code);
    let players: Vec<PlayerEntry> = room
        .sim
        .read()
        .players
        .iter()
        .map(|p| PlayerEntry {
            id: p.id.clone(),
            name: p.name.clone(),
            color_idx: p.color_idx,
            ready: ready_states.get(&p.id).copied().unwrap_or(false),
        })
        .collect();

    let room_state = ServerMsg::RoomState {
        room_code: room.code.clone(),
        host_id: room.code.clone(),
        players,
        phase: room.sim.read().phase.clone(),
    };
    let _ = socket
        .send(Message::Text(serde_json::to_string(&room_state).unwrap()))
        .await;

    let map = crate::map_gen::generate_map(0);
    let map_init = ServerMsg::MapInit {
        width: crate::map_gen::MAP_WIDTH,
        height: crate::map_gen::MAP_HEIGHT,
        tiles: map.tiles,
    };
    let _ = socket
        .send(Message::Text(serde_json::to_string(&map_init).unwrap()))
        .await;

    // Tick loop is spawned once at room creation (see RoomManager::create_room).

    loop {
        tokio::select! {
            recv_res = rx.recv() => {
                match recv_res {
                    Ok(msg) => {
                        if socket.send(Message::Text(serde_json::to_string(&msg).unwrap())).await.is_err() {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
            ws_msg = socket.recv() => {
                match ws_msg {
                    Some(Ok(Message::Text(txt))) => {
                        match serde_json::from_str::<ClientMsg>(&txt) {
                            Ok(ClientMsg::Input { seq: _, dx, dy, action }) => {
                                state.room_manager.set_input(
                                    &room_code,
                                    &auth.user_id,
                                    PlayerInput { dx, dy, action },
                                );
                            }
                            Ok(ClientMsg::Ready { ready }) => {
                                state.room_manager.set_ready(&room_code, &auth.user_id, ready);
                                // Re-broadcast RoomState with updated ready
                                broadcast_room_state(&room, &state.room_manager, &room_code);
                            }
                            Ok(ClientMsg::Start) => {
                                if state.room_manager.start_match(&room_code) {
                                    broadcast_room_state(&room, &state.room_manager, &room_code);
                                }
                            }
                            Ok(ClientMsg::Rematch) => {
                                // Reset match to Lobby
                                let mut sim = room.sim.write();
                                sim.phase = MatchPhase::Lobby;
                                sim.players.clear();
                                sim.ground_items.clear();
                                sim.train = crate::protocol::TrainState::new(
                                    (0..5).map(|x| (x, 8)).collect(),
                                );
                                sim.inputs.clear();
                                sim.tick = 0;
                                sim.elapsed_secs = 0.0;
                                *room.prev_tiles.write() = sim.tiles.clone();
                                room.ready_states.write().clear();
                                drop(sim);
                                // Respawn the tick loop (it exits on match end).
                                state.room_manager.ensure_tick_loop(&room_code);
                                broadcast_room_state(&room, &state.room_manager, &room_code);
                            }
                            Err(_) => {}
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }

    // Cleanup: remove player from room.
    state.room_manager.remove_player(&room_code, &auth.user_id);
}

/// Broadcast the current RoomState to all room subscribers.
fn broadcast_room_state(room: &Room, mgr: &RoomManager, code: &str) {
    let ready_states = mgr.get_ready_states(code);
    let players: Vec<PlayerEntry> = room
        .sim
        .read()
        .players
        .iter()
        .map(|p| PlayerEntry {
            id: p.id.clone(),
            name: p.name.clone(),
            color_idx: p.color_idx,
            ready: ready_states.get(&p.id).copied().unwrap_or(false),
        })
        .collect();

    let phase = room.sim.read().phase.clone();
    let msg = ServerMsg::RoomState {
        room_code: code.to_string(),
        host_id: code.to_string(),
        players,
        phase,
    };
    let _ = room.tx.send(msg);
}

fn parse_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn fail(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
}

fn time_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
