//! WebSocket handler for Fortress Chaos realtime gameplay.

use crate::protocol::{ClientMsg, PlayerEntity, PlayerEntry, PlayerInput, ServerMsg};
use crate::room::RoomManager;
use axum::{
    async_trait,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        FromRequestParts, Path, State,
    },
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
};
use std::sync::Arc;
use tokio::sync::broadcast::error::RecvError;

const FORTRESS_SCOPE: &str = "fortress-chaos:play";
const TICKET_TTL_SECS: i64 = 120;

pub struct RealtimeAuth {
    pub user_id: String,
    pub user_name: String,
}

#[async_trait]
impl FromRequestParts<Arc<FortressState>> for RealtimeAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<FortressState>,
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

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let iat = claims.iat as i64;
        if iat > now + 5 || (now - iat) > TICKET_TTL_SECS {
            return Err(fail(StatusCode::UNAUTHORIZED, "Token expired"));
        }

        if !claims
            .scopes
            .iter()
            .any(|s| s == FORTRESS_SCOPE || s == "*")
        {
            return Err(fail(
                StatusCode::FORBIDDEN,
                "Token lacks fortress-chaos:play scope",
            ));
        }

        let user_id = claims.sub.clone();
        let user_name = claims.name.unwrap_or_else(|| user_id.clone());

        Ok(RealtimeAuth { user_id, user_name })
    }
}

pub struct FortressState {
    pub room_manager: RoomManager,
    pub auth_service: Arc<core_auth::AuthService>,
}

impl FortressState {
    pub fn new(auth_service: Arc<core_auth::AuthService>) -> Self {
        Self {
            room_manager: RoomManager::new(),
            auth_service,
        }
    }
}

pub fn router(state: Arc<FortressState>) -> axum::Router {
    axum::Router::new()
        .route("/ws/:room_code", axum::routing::get(ws_handler))
        .with_state(state)
}

pub async fn ws_handler(
    Path(room_code): Path<String>,
    State(state): State<Arc<FortressState>>,
    auth: RealtimeAuth,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| handle_connection(socket, state, auth, room_code))
}

async fn handle_connection(
    mut socket: WebSocket,
    state: Arc<FortressState>,
    auth: RealtimeAuth,
    room_code: String,
) {
    let room = match state.room_manager.get(&room_code) {
        Some(r) => r,
        None => state.room_manager.create_room(),
    };
    state.room_manager.ensure_tick_loop(&room_code);

    let spawn_x = 500.0 + (room.sim.read().players.len() as f32) * 60.0;
    let color_idx = (room.sim.read().players.len() as u8) % 6;
    let player = PlayerEntity::new(
        auth.user_id.clone(),
        auth.user_name.clone(),
        color_idx,
        spawn_x,
        450.0,
    );
    state.room_manager.add_player(&room_code, player);

    let mut rx = room.tx.subscribe();
    let ready_states = room.ready_states.read().clone();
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
                        if let Ok(ClientMsg::Input { dx, dy, action_pressed, action_held, drop_pressed, .. }) =
                            serde_json::from_str::<ClientMsg>(&txt)
                        {
                            let input = PlayerInput { dx, dy, action_pressed, action_held, drop_pressed };
                            state.room_manager.set_input(&room_code, &auth.user_id, input);
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }

    state.room_manager.remove_player(&room_code, &auth.user_id);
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
