use axum::{
    extract::{ws::Message, FromRequestParts, Query, State, WebSocketUpgrade},
    http::{header, StatusCode},
    response::IntoResponse,
};
use bm_protocol::{
    decode_binary_packet, BMInputFlags, BinaryPacketPayload, ClientInput, ClientMessage,
    ClientMessageType, JoinRoomPayload, ServerMessage, ServerMessageType,
};
use futures::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::http_routes::AppState;
use crate::match_actor::spawn_room_actor;
use crate::room_types::{RoomBroadcast, RoomError};

pub const MAX_MASH_PER_MESSAGE: u32 = 10;

#[derive(Debug, serde::Deserialize)]
pub struct WsQuery {
    pub room_code: Option<String>,
    pub token: Option<String>,
}

/// Refuses a WebSocket handshake whose browser `Origin` is outside `CORS_ORIGINS`.
pub struct WsOriginGuard;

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

pub async fn handle_socket(
    _origin_guard: WsOriginGuard,
    socket: WebSocketUpgrade,
    Query(params): Query<WsQuery>,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let room_code = params.room_code.unwrap_or_default();
    let token = params.token.clone();
    socket.on_upgrade(move |ws| handle_websocket(ws, room_code, token, state))
}

pub fn clamp_mash_count(raw: u64) -> u32 {
    raw.min(MAX_MASH_PER_MESSAGE as u64) as u32
}

fn send_direct_msg(tx: &mpsc::UnboundedSender<RoomBroadcast>, msg: &ServerMessage) {
    if let Ok(json) = serde_json::to_string(msg) {
        let _ = tx.send(RoomBroadcast::Text(json));
    }
}

fn send_direct_error(tx: &mpsc::UnboundedSender<RoomBroadcast>, error: &str, detail: Option<&str>) {
    let payload = match detail {
        Some(d) => serde_json::json!({ "error": error, "detail": d }),
        None => serde_json::json!({ "error": error }),
    };
    send_direct_msg(
        tx,
        &ServerMessage {
            message_type: ServerMessageType::Error,
            payload,
        },
    );
}

async fn resolve_ws_player_id(
    state: &AppState,
    ticket_token: Option<&str>,
    room_code: &str,
    direct_tx: &mpsc::UnboundedSender<RoomBroadcast>,
) -> Option<Uuid> {
    let Some(ticket) = ticket_token else {
        return Some(Uuid::new_v4());
    };
    let Some(ref db) = state.db else {
        // Fallback: if ticket is a room JWT token, extract its player_id cleanly.
        if let Ok(claims) = state.auth_service.validate_bm_room_token(ticket) {
            if let Ok(uid) = Uuid::parse_str(&claims.player_id) {
                return Some(uid);
            }
        }
        return Some(Uuid::new_v4());
    };

    match state
        .auth_service
        .verify_and_consume_ticket(db, ticket, room_code)
        .await
    {
        Ok(claims) => {
            let Some(sub) = claims.get("sub").and_then(|v| v.as_str()) else {
                send_direct_error(direct_tx, "Missing subject in ticket", None);
                return None;
            };
            match Uuid::parse_str(sub) {
                Ok(uid) => Some(uid),
                Err(_) => {
                    send_direct_error(direct_tx, "Invalid subject in ticket", None);
                    None
                }
            }
        }
        Err(e) => {
            send_direct_error(direct_tx, "Ticket validation failed", Some(&e.to_string()));
            None
        }
    }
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
                .send(Message::Text(
                    serde_json::json!({"error": "Room not found"}).to_string(),
                ))
                .await;
            return;
        }
    };

    let (direct_tx, mut direct_rx) = mpsc::unbounded_channel::<RoomBroadcast>();

    let send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                msg = broadcast_rx.recv() => {
                    match msg {
                        Ok(RoomBroadcast::Text(json)) => {
                            if ws_sender.send(Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                        Ok(RoomBroadcast::Binary(bytes)) => {
                            if ws_sender.send(Message::Binary(bytes)).await.is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                direct = direct_rx.recv() => {
                    match direct {
                        Some(RoomBroadcast::Text(json)) => {
                            if ws_sender.send(Message::Text(json)).await.is_err() {
                                break;
                            }
                        }
                        Some(RoomBroadcast::Binary(bytes)) => {
                            if ws_sender.send(Message::Binary(bytes)).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    let mut player_id: Option<Uuid> = None;
    let mut explicit_left = false;

    while let Some(msg) = ws_receiver.next().await {
        match msg {
            Ok(Message::Binary(bytes)) => {
                if let Some(pid) = player_id {
                    if let Ok(packet) = decode_binary_packet(&bytes) {
                        if let BinaryPacketPayload::Input(mut input) = packet.payload {
                            input.player_id = pid;
                            if let Some(room_arc) = room_manager.get_room(&room_code) {
                                let mut room = room_arc.write();
                                if let Some(sim) = &mut room.simulation {
                                    sim.queue_input(input);
                                }
                            }
                        }
                    }
                }
            }
            Ok(Message::Text(text)) => {
                let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) else {
                    continue;
                };
                match client_msg.message_type {
                    ClientMessageType::JoinRoom => {
                        if player_id.is_none() {
                            if let Ok(payload) =
                                serde_json::from_value::<JoinRoomPayload>(client_msg.payload)
                            {
                                let Some(pid) = resolve_ws_player_id(
                                    &state,
                                    ticket_token.as_deref(),
                                    &room_code,
                                    &direct_tx,
                                )
                                .await
                                else {
                                    continue;
                                };
                                player_id = Some(pid);
                                let joined = match room_manager.join_room(
                                    &room_code,
                                    pid,
                                    payload.player_name,
                                    payload.plushie_type,
                                    None,
                                    payload.is_guest,
                                ) {
                                    Ok(()) => true,
                                    Err(RoomError::AlreadyInRoom) => {
                                        room_manager.reconnect_member(&room_code, pid).is_ok()
                                    }
                                    Err(e) => {
                                        send_direct_error(&direct_tx, &e.to_string(), None);
                                        false
                                    }
                                };
                                if joined {
                                    send_direct_msg(
                                        &direct_tx,
                                        &ServerMessage {
                                            message_type: ServerMessageType::Welcome,
                                            payload: serde_json::json!({
                                                "player_id": pid,
                                                "room_code": room_code,
                                            }),
                                        },
                                    );
                                    room_manager.broadcast_room_state(&room_code);
                                }
                            }
                        }
                    }
                    ClientMessageType::LeaveRoom => {
                        if let Some(pid) = player_id {
                            explicit_left = true;
                            let _ = room_manager.leave_room(pid);
                            room_manager.broadcast_room_state(&room_code);
                            break;
                        }
                    }
                    ClientMessageType::Input => {
                        if let Some(pid) = player_id {
                            if let Ok(mut input) =
                                serde_json::from_value::<ClientInput>(client_msg.payload)
                            {
                                input.player_id = pid;
                                if let Some(room_arc) = room_manager.get_room(&room_code) {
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
                                room_manager.broadcast_room_state(&room_code);
                            }
                        }
                    }
                    ClientMessageType::RequestStart => {
                        if let Some(pid) = player_id {
                            match room_manager.start_game(pid) {
                                Ok(()) => {
                                    spawn_room_actor(room_code.clone(), state.clone());
                                    room_manager.broadcast_room_state(&room_code);
                                }
                                Err(e) => send_direct_error(&direct_tx, &e.to_string(), None),
                            }
                        }
                    }
                    ClientMessageType::Rematch => {
                        if let Some(pid) = player_id {
                            match room_manager.rematch(pid) {
                                Ok(()) => {
                                    spawn_room_actor(room_code.clone(), state.clone());
                                    room_manager.broadcast_room_state(&room_code);
                                }
                                Err(e) => send_direct_error(&direct_tx, &e.to_string(), None),
                            }
                        }
                    }
                    ClientMessageType::UseSkill => {
                        if let Some(pid) = player_id {
                            let look_yaw = client_msg
                                .payload
                                .get("look_yaw")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0) as f32;
                            let mut input = ClientInput::new(pid, 0, 0);
                            input.flags = BMInputFlags::SKILL;
                            input.look_yaw = look_yaw;
                            if let Some(room_arc) = room_manager.get_room(&room_code) {
                                let mut room = room_arc.write();
                                if let Some(sim) = &mut room.simulation {
                                    sim.queue_input(input);
                                }
                            }
                        }
                    }
                    ClientMessageType::Mash => {
                        if let Some(pid) = player_id {
                            let raw = client_msg
                                .payload
                                .get("count")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(1);
                            let capped = clamp_mash_count(raw);
                            if let Some(room_arc) = room_manager.get_room(&room_code) {
                                let mut room = room_arc.write();
                                if let Some(sim) = &mut room.simulation {
                                    for _ in 0..capped {
                                        let mut input = ClientInput::new(pid, 0, 0);
                                        input.flags = BMInputFlags::MASH;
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
                            if let Some(room_arc) = room_manager.get_room(&room_code) {
                                let mut room = room_arc.write();
                                if let Some(sim) = &mut room.simulation {
                                    sim.queue_haunt(pid, target_id);
                                }
                            }
                        }
                    }
                    ClientMessageType::Chat => {}
                }
            }
            Ok(Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }

    if let Some(pid) = player_id {
        if !explicit_left {
            // Preserve membership during 15s reconnect grace window on socket drop.
            room_manager.mark_disconnected(&room_code, pid);
            room_manager.broadcast_room_state(&room_code);
        }
    }

    send_task.abort();
}
