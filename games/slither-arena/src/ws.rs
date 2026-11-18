//! Slither Arena realtime WebSocket hub (port of `SlitherConnectionManager` +
//! the WS endpoint in `app/routes/slither_arena.py`).
//!
//! Identity: a validated single-use ticket is preferred; otherwise the
//! frontend-supplied `player_id`/`player_name`/`skin_id` query params are used
//! (the current frontend connects without a ticket). Messages: `SYNC_POSITION`,
//! `SNAKE_DIED`, `PING`.

use std::collections::HashMap;

use axum::{
    extract::{ws::rejection::WebSocketUpgradeRejection, Path, Query, State, WebSocketUpgrade},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use futures::{SinkExt, StreamExt};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc::unbounded_channel;

use crate::authority::{normalize_skin_id, DeathEvent, DeathReceipt, SlitherAuthority};
use crate::security::{validate_slither_ticket, WsOriginGuard};
use crate::SlitherState;

const MAX_PLAYERS_PER_ROOM: usize = 16;

type Room = HashMap<String, (u64, tokio::sync::mpsc::UnboundedSender<String>)>;

struct HubInner {
    rooms: HashMap<String, Room>,
    authority: SlitherAuthority,
    next_conn: u64,
}

pub struct Hub {
    inner: Mutex<HubInner>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HubInner {
                rooms: HashMap::new(),
                authority: SlitherAuthority::new(),
                next_conn: 1,
            }),
        }
    }

    pub fn room_len(&self, room_id: &str) -> usize {
        self.inner
            .lock()
            .rooms
            .get(room_id)
            .map(Room::len)
            .unwrap_or(0)
    }

    pub fn total_online(&self) -> usize {
        self.inner.lock().rooms.values().map(Room::len).sum()
    }

    /// Consume a death receipt (single-use), binding it to the player + name.
    pub fn take_receipt(
        &self,
        player_id: &str,
        player_name: &str,
        token: &str,
    ) -> Option<DeathReceipt> {
        self.inner
            .lock()
            .authority
            .take_receipt(player_id, player_name, token)
    }

    /// True when a receipt with this token exists (used or not).
    pub fn has_receipt(&self, token: &str) -> bool {
        self.inner.lock().authority.has_receipt(token)
    }

    pub(crate) fn register_with_lock(
        &self,
        room_id: &str,
        player_id: &str,
        player_name: &str,
        skin_id: &str,
        skin_locked: bool,
        tx: tokio::sync::mpsc::UnboundedSender<String>,
    ) -> (u64, usize) {
        let mut inner = self.inner.lock();
        let conn = inner.next_conn;
        inner.next_conn += 1;
        inner
            .authority
            .connect_with_lock(player_id, player_name, skin_id, room_id, skin_locked);
        let room = inner.rooms.entry(room_id.to_string()).or_default();
        room.insert(player_id.to_string(), (conn, tx));
        (conn, room.len())
    }

    #[cfg(test)]
    pub(crate) fn advance_clock(&self, secs: f64) {
        self.inner.lock().authority.advance_clock(secs);
    }

    fn is_current(&self, room_id: &str, player_id: &str, conn: u64) -> bool {
        self.inner
            .lock()
            .rooms
            .get(room_id)
            .and_then(|r| r.get(player_id))
            .map(|(c, _)| *c == conn)
            .unwrap_or(false)
    }

    fn broadcast(&self, room_id: &str, raw: &str, sender_id: Option<&str>) {
        let mut inner = self.inner.lock();
        if let Some(room) = inner.rooms.get_mut(room_id) {
            room.retain(|pid, (_, tx)| {
                if Some(pid.as_str()) == sender_id {
                    return true;
                }
                tx.send(raw.to_string()).is_ok()
            });
        }
    }

    fn emit_death(&self, room_id: &str, event: &DeathEvent) {
        let msg = event.as_message().to_string();
        let receipt = event.receipt_message().to_string();
        {
            let inner = self.inner.lock();
            if let Some(room) = inner.rooms.get(room_id) {
                if let Some((_, tx)) = room.get(&event.victim_id) {
                    let _ = tx.send(msg.clone());
                    let _ = tx.send(receipt);
                }
            }
        }
        self.broadcast(room_id, &msg, Some(&event.victim_id));
    }

    /// Validate & apply a `SYNC_POSITION` snapshot. Broadcasts to peers when
    /// accepted. Returns any resulting death events for the caller to emit.
    pub(crate) fn process_snapshot(
        &self,
        room_id: &str,
        player_id: &str,
        payload: &Value,
    ) -> Vec<DeathEvent> {
        let mut inner = self.inner.lock();
        let others: Vec<String> = inner
            .rooms
            .get(room_id)
            .map(|r| {
                r.keys()
                    .filter(|k| k.as_str() != player_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let events = inner.authority.apply_snapshot(player_id, payload, &others);

        if inner.authority.snapshot_accepted(player_id, payload) {
            let (score, kills) = inner
                .authority
                .session_score_kills(player_id)
                .unwrap_or((0, 0));
            let canonical_skin = inner
                .authority
                .sessions
                .get(player_id)
                .map(|s| s.skin_id.clone())
                .unwrap_or_else(|| "gold".to_string());
            let mut data = payload.clone();
            data["id"] = json!(player_id);
            data["score"] = json!(score);
            data["kills"] = json!(kills);
            data["skinId"] = json!(canonical_skin);
            let raw = json!({ "type": "SYNC_POSITION", "data": data }).to_string();
            if let Some(room) = inner.rooms.get_mut(room_id) {
                room.retain(|pid, (_, tx)| {
                    if pid == player_id {
                        return true;
                    }
                    tx.send(raw.clone()).is_ok()
                });
            }
        }
        events
    }

    fn client_death(&self, room_id: &str, player_id: &str, data: &Value) -> Option<DeathEvent> {
        let _ = room_id;
        self.inner
            .lock()
            .authority
            .apply_client_death(player_id, data)
    }

    fn disconnect(&self, room_id: &str, player_id: &str, conn: u64) {
        let removed = {
            let mut inner = self.inner.lock();
            let is_current = inner
                .rooms
                .get(room_id)
                .and_then(|r| r.get(player_id))
                .map(|(c, _)| *c == conn)
                .unwrap_or(false);
            if !is_current {
                false
            } else {
                let mut empty = false;
                if let Some(room) = inner.rooms.get_mut(room_id) {
                    room.remove(player_id);
                    empty = room.is_empty();
                }
                if empty {
                    inner.rooms.remove(room_id);
                }
                inner.authority.disconnect(player_id);
                true
            }
        };
        if removed {
            let count = self.room_len(room_id);
            let left = json!({
                "type": "MEMBER_LEFT",
                "data": { "id": player_id, "player_count": count }
            })
            .to_string();
            self.broadcast(room_id, &left, None);
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct WsParams {
    pub ticket: Option<String>,
    pub player_id: Option<String>,
    pub player_name: Option<String>,
    pub skin_id: Option<String>,
}

/// `GET /api/slither/ws/{room_id}` — upgrade to WebSocket.
///
/// Protected by [`WsOriginGuard`] (`cors_origins` check) and signed HMAC ticket
/// validation (allowing explicit guest `player_id` only when `ticket` is omitted).
pub async fn handle_ws(
    _origin_guard: WsOriginGuard,
    State(state): State<SlitherState>,
    Path(room_id): Path<String>,
    Query(params): Query<WsParams>,
    ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let trimmed_room = room_id.trim();
    let room_id = if trimmed_room.is_empty() {
        "default-arena".to_string()
    } else {
        trimmed_room.to_string()
    };

    let default_name = || {
        params
            .player_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(60).collect())
            .unwrap_or_else(|| "Chiến Xà".to_string())
    };

    // Resolve identity: signed HMAC ticket enforced whenever supplied; explicit
    // guest player_id allowed only when `ticket` is absent.
    let (pid, pname, pskin, skin_locked) = if let Some(ticket) = params.ticket.as_deref() {
        match validate_slither_ticket(&state.auth, ticket, &room_id) {
            Ok(verified) => (verified.player_id, default_name(), verified.skin_id, true),
            Err((status, msg)) => {
                return (status, Json(json!({ "detail": msg }))).into_response();
            }
        }
    } else if let Some(id) = params
        .player_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
    {
        let skin = params
            .skin_id
            .as_deref()
            .map(normalize_skin_id)
            .unwrap_or_else(|| "gold".to_string());
        (id.to_string(), default_name(), skin, false)
    } else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "detail": "Connection ticket or player_id required" })),
        )
            .into_response();
    };

    if state.hub.room_len(&room_id) >= MAX_PLAYERS_PER_ROOM {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "Phòng đã đủ người chơi" })),
        )
            .into_response();
    }

    let ws = match ws {
        Ok(ws) => ws,
        Err(rej) => return rej.into_response(),
    };

    ws.on_upgrade(move |socket| {
        handle_socket(socket, state, room_id, pid, pname, pskin, skin_locked)
    })
}

async fn handle_socket(
    socket: axum::extract::ws::WebSocket,
    state: SlitherState,
    room_id: String,
    pid: String,
    pname: String,
    pskin: String,
    skin_locked: bool,
) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = unbounded_channel::<String>();

    let (conn, count) =
        state
            .hub
            .register_with_lock(&room_id, &pid, &pname, &pskin, skin_locked, tx.clone());

    let welcome = json!({
        "type": "ROOM_WELCOME",
        "data": { "room_id": room_id, "player_count": count }
    })
    .to_string();
    let _ = tx.send(welcome);

    let joined = json!({
        "type": "MEMBER_JOINED",
        "data": {
            "id": pid, "name": pname, "skinId": pskin, "player_count": count
        }
    })
    .to_string();
    state.hub.broadcast(&room_id, &joined, Some(&pid));

    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sink
                .send(axum::extract::ws::Message::Text(msg))
                .await
                .is_err()
            {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = stream.next().await {
        match msg {
            axum::extract::ws::Message::Text(text) => {
                // Ignore messages from a superseded connection for this pid.
                if !state.hub.is_current(&room_id, &pid, conn) {
                    break;
                }
                let value: Value = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                let msg_type = value.get("type").and_then(Value::as_str).unwrap_or("");
                let data = value.get("data").cloned().unwrap_or_else(|| json!({}));
                if !data.is_object() {
                    continue;
                }
                match msg_type {
                    "SYNC_POSITION" => {
                        let events = state.hub.process_snapshot(&room_id, &pid, &data);
                        for event in &events {
                            state.hub.emit_death(&room_id, event);
                        }
                    }
                    "SNAKE_DIED" => {
                        if let Some(event) = state.hub.client_death(&room_id, &pid, &data) {
                            state.hub.emit_death(&room_id, &event);
                        }
                    }
                    "PING" => {
                        let _ = tx.send(json!({ "type": "PONG" }).to_string());
                    }
                    _ => {}
                }
            }
            axum::extract::ws::Message::Close(_) => break,
            _ => {}
        }
    }

    state.hub.disconnect(&room_id, &pid, conn);
    send_task.abort();
}
