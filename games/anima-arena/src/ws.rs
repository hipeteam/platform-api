//! Realtime PvP lobby / matchmaking WebSocket hub for Anima Arena.
//!
//! Serves the path advertised by [`crate::routes::realtime_ticket`]
//! (`/api/battle-pets/ws/pvp/:room`, defaulting to `lobby`). It implements the
//! `protocol: "v1"` envelope the frontend `useAnimaRealtime` hook speaks:
//!
//! Client → server: `PING`, `PRESENCE_UPDATE`, `PRESENCE_QUERY`, `QUEUE_JOIN`,
//! `QUEUE_LEAVE`, `ROOM_CREATE`, `ROOM_JOIN`, `ROOM_INVITE`, `ROOM_LEAVE`,
//! `ROOM_START`, `CHALLENGE_CREATE`, `CHALLENGE_ACCEPT`, `CHALLENGE_DECLINE`,
//! `CHALLENGE_CANCEL`, `ACTION_SUBMIT`.
//!
//! Server → client: `PONG`, `PRESENCE_LIST`, `PRESENCE_UPDATE`, `PRESENCE_LEFT`,
//! `QUEUE_JOINED`, `QUEUE_LEFT`, `ROOM_CREATED`, `ROOM_UPDATED`,
//! `ROOM_INVITE_RECEIVED`, `ROOM_LEFT`, `ROOM_DISBANDED`, `ROOM_ERROR`,
//! `CHALLENGE_RECEIVED`, `CHALLENGE_DECLINED`, `CHALLENGE_CANCELLED`,
//! `CHALLENGE_TARGET_OFFLINE`, `MATCH_FOUND`, `ACTION_ACCEPTED`,
//! `ACTION_REJECTED`, `PVP_TURN_RESOLVED`, `PVP_MATCH_FINISHED`,
//! `OPPONENT_DISCONNECTED`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, State, WebSocketUpgrade};
use axum::response::IntoResponse;
use dashmap::DashMap;
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::battle;

/// Shared realtime hub state (cheap to clone; all maps are behind an `Arc`).
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Inner>,
}

struct Inner {
    /// session_id -> presence snapshot (JSON, camelCase).
    presence: DashMap<String, Value>,
    /// connection_id -> outbound channel to that socket's writer task.
    senders: DashMap<u64, mpsc::UnboundedSender<String>>,
    /// session_id -> connection_id (for routing pushes to a peer).
    session_to_conn: DashMap<String, u64>,
    /// room_code -> room snapshot (JSON, camelCase `PvpCustomRoom`).
    rooms: DashMap<String, Value>,
    /// session_id -> queue entry (JSON).
    queue: DashMap<String, Value>,
    /// challenge_id -> challenge snapshot (JSON, camelCase).
    challenges: DashMap<String, Value>,
    /// match_id -> live match state.
    matches: DashMap<String, MatchState>,
    next_conn_id: AtomicU64,
}

struct MatchState {
    a_session: String,
    b_session: String,
    a: Fighter,
    b: Fighter,
    a_rating: i64,
    b_rating: i64,
    a_guest: String,
    b_guest: String,
    turn: u64,
    a_action: Option<Action>,
    b_action: Option<Action>,
}

#[derive(Clone)]
struct Fighter {
    pet_id: String,
    element: String,
    attack: i32,
    defense: i32,
    hp: i32,
}

#[derive(Clone)]
struct Action {
    skill_id: String,
    power: i32,
    target: String,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn str_field<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

fn int_field(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(default)
}

impl Hub {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                presence: DashMap::new(),
                senders: DashMap::new(),
                session_to_conn: DashMap::new(),
                rooms: DashMap::new(),
                queue: DashMap::new(),
                challenges: DashMap::new(),
                matches: DashMap::new(),
                next_conn_id: AtomicU64::new(1),
            }),
        }
    }

    fn next_conn_id(&self) -> u64 {
        self.inner.next_conn_id.fetch_add(1, Ordering::Relaxed)
    }

    fn is_connected(&self, session_id: &str) -> bool {
        self.inner
            .session_to_conn
            .get(session_id)
            .and_then(|conn| self.inner.senders.get(&*conn).map(|_| true))
            .unwrap_or(false)
    }

    /// Serialize and push a `{type, data}` envelope to one session.
    fn send_to(&self, session_id: &str, ty: &str, data: Value) {
        let conn = match self.inner.session_to_conn.get(session_id) {
            Some(c) => *c,
            None => return,
        };
        if let Some(tx) = self.inner.senders.get(&conn) {
            let envelope = json!({ "protocol": "v1", "type": ty, "data": data });
            let _ = tx.send(envelope.to_string());
        }
    }

    /// Push a presence snapshot to every connected peer except `except`.
    fn broadcast_presence(&self, except: &str, presence: &Value) {
        let targets: Vec<String> = self
            .inner
            .session_to_conn
            .iter()
            .map(|e| e.key().clone())
            .filter(|sid| sid != except)
            .collect();
        for sid in targets {
            self.send_to(&sid, "PRESENCE_UPDATE", presence.clone());
        }
    }

    /// Broadcast a `PRESENCE_LEFT` notice to everyone except `except`.
    fn broadcast_left(&self, except: &str, session_id: &str) {
        let targets: Vec<String> = self
            .inner
            .session_to_conn
            .iter()
            .map(|e| e.key().clone())
            .filter(|sid| sid != except)
            .collect();
        for sid in targets {
            self.send_to(&sid, "PRESENCE_LEFT", json!({ "sessionId": session_id }));
        }
    }

    fn presence_list_for(&self, requester: &str) -> Value {
        let players: Vec<Value> = self
            .inner
            .presence
            .iter()
            .filter(|e| e.key() != requester)
            .map(|e| e.value().clone())
            .collect();
        json!({ "players": players })
    }

    /// Register a connection's writer and return its id.
    fn attach(&self, tx: mpsc::UnboundedSender<String>) -> u64 {
        let id = self.next_conn_id();
        self.inner.senders.insert(id, tx);
        id
    }

    /// Remove a connection and its presence/queue entries on disconnect.
    fn detach(&self, conn_id: u64, session_id: Option<&str>) {
        self.inner.senders.remove(&conn_id);
        let sid = match session_id {
            Some(s) => s.to_string(),
            None => {
                // Fall back to reverse lookup.
                let found = self
                    .inner
                    .session_to_conn
                    .iter()
                    .find(|e| *e.value() == conn_id)
                    .map(|e| e.key().clone());
                match found {
                    Some(s) => s,
                    None => return,
                }
            }
        };
        self.inner.session_to_conn.remove(&sid);
        self.inner.presence.remove(&sid);
        self.inner.queue.remove(&sid);
        self.broadcast_left(&sid, &sid);
    }

    /// Bind a session id to a connection (first message that carries one).
    fn bind(&self, conn_id: u64, session_id: &str) {
        self.inner
            .session_to_conn
            .insert(session_id.to_string(), conn_id);
    }

    /// Dispatch one decoded client message.
    fn handle(&self, session_id: &str, msg: &Value) {
        let ty = str_field(msg, "type");
        match ty {
            "PING" => {
                self.send_to(
                    session_id,
                    "PONG",
                    json!({ "timestamp": msg.get("timestamp").cloned().unwrap_or(json!(0)) }),
                );
            }
            "PRESENCE_UPDATE" => self.on_presence_update(session_id, msg),
            "PRESENCE_QUERY" => {
                self.send_to(
                    session_id,
                    "PRESENCE_LIST",
                    self.presence_list_for(session_id),
                );
            }
            "QUEUE_JOIN" => self.on_queue_join(session_id, msg),
            "QUEUE_LEAVE" => {
                self.inner.queue.remove(session_id);
                self.send_to(session_id, "QUEUE_LEFT", json!({}));
            }
            "ROOM_CREATE" => self.on_room_create(session_id, msg),
            "ROOM_JOIN" => self.on_room_join(session_id, msg),
            "ROOM_INVITE" => self.on_room_invite(session_id, msg),
            "ROOM_LEAVE" => self.on_room_leave(session_id, msg),
            "ROOM_START" => self.on_room_start(session_id, msg),
            "CHALLENGE_CREATE" => self.on_challenge_create(session_id, msg),
            "CHALLENGE_ACCEPT" => self.on_challenge_accept(session_id, msg),
            "CHALLENGE_DECLINE" => self.on_challenge_decline(msg),
            "CHALLENGE_CANCEL" => self.on_challenge_cancel(msg),
            "ACTION_SUBMIT" => self.on_action_submit(session_id, msg),
            _ => {}
        }
    }

    fn on_presence_update(&self, session_id: &str, msg: &Value) {
        let presence = json!({
            "sessionId": session_id,
            "guestId": if str_field(msg, "guestId").is_empty() { session_id } else { str_field(msg, "guestId") },
            "displayName": if str_field(msg, "displayName").is_empty() { "Tamer" } else { str_field(msg, "displayName") },
            "rating": int_field(msg, "rating", 1000),
            "petName": str_field(msg, "petName"),
            "lastSeen": now_millis(),
        });
        self.inner
            .presence
            .insert(session_id.to_string(), presence.clone());
        self.broadcast_presence(session_id, &presence);
    }

    fn on_queue_join(&self, session_id: &str, msg: &Value) {
        let rating = int_field(msg, "rating", 1000);
        let entry = json!({
            "sessionId": session_id,
            "guestId": str_field(msg, "guestId"),
            "nickname": if str_field(msg, "nickname").is_empty() { session_id } else { str_field(msg, "nickname") },
            "rating": rating,
            "pet": msg.get("pet").cloned().unwrap_or(json!({})),
            "team": msg.get("team").cloned().unwrap_or(json!([])),
            "joinedAt": now_millis(),
        });
        self.inner.queue.insert(session_id.to_string(), entry);
        self.send_to(session_id, "QUEUE_JOINED", json!({ "rating": rating }));
        self.try_matchmake();
    }

    /// Pair the two longest-waiting queued players into a match.
    fn try_matchmake(&self) {
        let mut waiting: Vec<(i64, String, Value)> = self
            .inner
            .queue
            .iter()
            .map(|e| {
                (
                    int_field(e.value(), "joinedAt", 0),
                    e.key().clone(),
                    e.value().clone(),
                )
            })
            .collect();
        if waiting.len() < 2 {
            return;
        }
        waiting.sort_by_key(|(joined, _, _)| *joined);

        let (_, a_sid, a_entry) = waiting.remove(0);
        let (_, b_sid, b_entry) = waiting.remove(0);
        self.inner.queue.remove(&a_sid);
        self.inner.queue.remove(&b_sid);

        let a_pet = a_entry.get("pet").cloned().unwrap_or(json!({}));
        let b_pet = b_entry.get("pet").cloned().unwrap_or(json!({}));
        let a_name = a_entry
            .get("nickname")
            .and_then(|v| v.as_str())
            .unwrap_or(&a_sid)
            .to_string();
        let b_name = b_entry
            .get("nickname")
            .and_then(|v| v.as_str())
            .unwrap_or(&b_sid)
            .to_string();
        let a_rating = int_field(&a_entry, "rating", 1000);
        let b_rating = int_field(&b_entry, "rating", 1000);

        self.start_match(
            &a_sid, &a_entry, &a_pet, &a_name, a_rating, &b_sid, &b_entry, &b_pet, &b_name,
            b_rating,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_match(
        &self,
        a_session: &str,
        a_entry: &Value,
        a_pet: &Value,
        a_name: &str,
        a_rating: i64,
        b_session: &str,
        b_entry: &Value,
        b_pet: &Value,
        b_name: &str,
        b_rating: i64,
    ) {
        let match_id = format!("pvp_{}", Uuid::new_v4().simple());
        let a_guest = str_field(a_entry, "guestId").to_string();
        let b_guest = str_field(b_entry, "guestId").to_string();

        let a_fighter = fighter_from_pet(a_pet, a_session);
        let b_fighter = fighter_from_pet(b_pet, b_session);

        self.inner.matches.insert(
            match_id.clone(),
            MatchState {
                a_session: a_session.to_string(),
                b_session: b_session.to_string(),
                a: a_fighter,
                b: b_fighter,
                a_rating,
                b_rating,
                a_guest: a_guest.clone(),
                b_guest: b_guest.clone(),
                turn: 1,
                a_action: None,
                b_action: None,
            },
        );

        self.send_to(
            a_session,
            "MATCH_FOUND",
            json!({
                "roomId": match_id,
                "ticket": "live_ticket",
                "opponent": { "playerId": b_session, "guestId": b_guest, "nickname": b_name, "rating": b_rating, "pet": b_pet },
                "yourPet": a_pet,
            }),
        );
        self.send_to(
            b_session,
            "MATCH_FOUND",
            json!({
                "roomId": match_id,
                "ticket": "live_ticket",
                "opponent": { "playerId": a_session, "guestId": a_guest, "nickname": a_name, "rating": a_rating, "pet": a_pet },
                "yourPet": b_pet,
            }),
        );
    }

    fn on_room_create(&self, session_id: &str, msg: &Value) {
        let room_code = str_field(msg, "roomCode").to_uppercase();
        if room_code.is_empty() {
            return;
        }
        let presence = self
            .inner
            .presence
            .get(session_id)
            .map(|p| p.clone())
            .unwrap_or(json!({}));
        let room = json!({
            "roomCode": room_code,
            "hostSessionId": session_id,
            "hostGuestId": if str_field(msg, "guestId").is_empty() { str_field(&presence, "guestId") } else { str_field(msg, "guestId") },
            "hostName": if str_field(msg, "displayName").is_empty() { str_field(&presence, "displayName") } else { str_field(msg, "displayName") },
            "hostRating": int_field(&presence, "rating", 1000),
            "hostPet": msg.get("pet").cloned().unwrap_or(json!({})),
            "hostTeam": msg.get("team").cloned().unwrap_or(json!([])),
            "guestSessionId": Value::Null,
            "guestGuestId": Value::Null,
            "guestName": Value::Null,
            "guestRating": Value::Null,
            "guestPet": Value::Null,
            "guestTeam": json!([]),
            "status": "waiting",
            "createdAt": now_millis(),
        });
        self.inner.rooms.insert(room_code, room.clone());
        self.send_to(session_id, "ROOM_CREATED", json!({ "room": room }));
    }

    fn on_room_join(&self, session_id: &str, msg: &Value) {
        let room_code = str_field(msg, "roomCode").to_uppercase();
        // After MATCH_FOUND the client sends ROOM_JOIN with only { ticket, roomId }.
        if room_code.is_empty() {
            return;
        }
        let mut room = match self.inner.rooms.get(&room_code) {
            Some(r) => r.clone(),
            None => {
                self.send_to(
                    session_id,
                    "ROOM_ERROR",
                    json!({ "message": "Room not found" }),
                );
                return;
            }
        };

        if str_field(&room, "hostSessionId") == session_id {
            return;
        }
        if !room
            .get("guestSessionId")
            .map(|v| v.is_null())
            .unwrap_or(true)
        {
            self.send_to(
                session_id,
                "ROOM_ERROR",
                json!({ "message": "Room already has two players" }),
            );
            return;
        }

        let presence = self
            .inner
            .presence
            .get(session_id)
            .map(|p| p.clone())
            .unwrap_or(json!({}));
        room["guestSessionId"] = json!(session_id);
        room["guestGuestId"] = json!(if str_field(msg, "guestId").is_empty() {
            str_field(&presence, "guestId")
        } else {
            str_field(msg, "guestId")
        });
        room["guestName"] = json!(if str_field(msg, "displayName").is_empty() {
            str_field(&presence, "displayName")
        } else {
            str_field(msg, "displayName")
        });
        room["guestRating"] = json!(int_field(&presence, "rating", 1000));
        room["guestPet"] = msg.get("pet").cloned().unwrap_or(json!({}));
        room["guestTeam"] = msg.get("team").cloned().unwrap_or(json!([]));
        room["status"] = json!("ready");
        self.inner.rooms.insert(room_code, room.clone());

        let host = str_field(&room, "hostSessionId").to_string();
        self.send_to(&host, "ROOM_UPDATED", json!({ "room": room }));
        self.send_to(session_id, "ROOM_UPDATED", json!({ "room": room }));
    }

    fn on_room_invite(&self, session_id: &str, msg: &Value) {
        let room_code = str_field(msg, "roomCode").to_uppercase();
        let target = str_field(msg, "targetSessionId").to_string();
        if target.is_empty() {
            return;
        }
        let presence = self
            .inner
            .presence
            .get(session_id)
            .map(|p| p.clone())
            .unwrap_or(json!({}));
        let room = self.inner.rooms.get(&room_code).map(|r| r.clone());
        let from_pet = room
            .as_ref()
            .and_then(|r| r.get("hostPet").cloned())
            .unwrap_or(json!({}));
        if self.is_connected(&target) {
            self.send_to(
                &target,
                "ROOM_INVITE_RECEIVED",
                json!({
                    "roomCode": room_code,
                    "fromName": if str_field(&presence, "displayName").is_empty() { session_id } else { str_field(&presence, "displayName") },
                    "fromRating": int_field(&presence, "rating", 1000),
                    "fromSessionId": session_id,
                    "fromPet": from_pet,
                }),
            );
        }
    }

    fn on_room_leave(&self, session_id: &str, msg: &Value) {
        let room_code = str_field(msg, "roomCode").to_uppercase();
        if room_code.is_empty() {
            return;
        }
        let room = match self.inner.rooms.get(&room_code) {
            Some(r) => r.clone(),
            None => return,
        };
        let is_host = str_field(&room, "hostSessionId") == session_id;

        if is_host {
            if let Some(guest) = room.get("guestSessionId").and_then(|v| v.as_str()) {
                if !guest.is_empty() {
                    self.send_to(guest, "ROOM_DISBANDED", json!({ "roomCode": room_code }));
                }
            }
            self.inner.rooms.remove(&room_code);
        } else {
            let host = str_field(&room, "hostSessionId").to_string();
            let mut reset = room.clone();
            reset["guestSessionId"] = Value::Null;
            reset["guestGuestId"] = Value::Null;
            reset["guestName"] = Value::Null;
            reset["guestRating"] = Value::Null;
            reset["guestPet"] = Value::Null;
            reset["guestTeam"] = json!([]);
            reset["status"] = json!("waiting");
            self.inner.rooms.insert(room_code.clone(), reset.clone());
            self.send_to(&host, "ROOM_UPDATED", json!({ "room": reset }));
            self.send_to(session_id, "ROOM_LEFT", json!({ "roomCode": room_code }));
        }
    }

    fn on_room_start(&self, session_id: &str, msg: &Value) {
        let room_code = str_field(msg, "roomCode").to_uppercase();
        if room_code.is_empty() {
            return;
        }
        let room = match self.inner.rooms.get(&room_code) {
            Some(r) => r.clone(),
            None => {
                self.send_to(
                    session_id,
                    "ROOM_ERROR",
                    json!({ "message": "Room not found" }),
                );
                return;
            }
        };
        let host = str_field(&room, "hostSessionId").to_string();
        if host != session_id {
            return;
        }
        let guest = room
            .get("guestSessionId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if guest.is_empty() {
            self.send_to(
                session_id,
                "ROOM_ERROR",
                json!({ "message": "Waiting for an opponent" }),
            );
            return;
        }
        let host_pet = room.get("hostPet").cloned().unwrap_or(json!({}));
        let guest_pet = room.get("guestPet").cloned().unwrap_or(json!({}));
        let host_name = room
            .get("hostName")
            .and_then(|v| v.as_str())
            .unwrap_or(&host)
            .to_string();
        let guest_name = room
            .get("guestName")
            .and_then(|v| v.as_str())
            .unwrap_or(&guest)
            .to_string();
        let host_rating = room
            .get("hostRating")
            .and_then(|v| v.as_i64())
            .unwrap_or(1000);
        let guest_rating = room
            .get("guestRating")
            .and_then(|v| v.as_i64())
            .unwrap_or(1000);

        let host_entry =
            json!({ "guestId": room.get("hostGuestId").cloned().unwrap_or(json!("")) });
        let guest_entry =
            json!({ "guestId": room.get("guestGuestId").cloned().unwrap_or(json!("")) });
        self.start_match(
            &host,
            &host_entry,
            &host_pet,
            &host_name,
            host_rating,
            &guest,
            &guest_entry,
            &guest_pet,
            &guest_name,
            guest_rating,
        );
        self.inner.rooms.remove(&room_code);
    }

    fn on_challenge_create(&self, session_id: &str, msg: &Value) {
        let challenge_in = msg.get("challenge").cloned().unwrap_or_else(|| msg.clone());
        let id = if str_field(&challenge_in, "id").is_empty() {
            Uuid::new_v4().to_string()
        } else {
            str_field(&challenge_in, "id").to_string()
        };
        let target = if str_field(msg, "targetPlayerId").is_empty() {
            str_field(&challenge_in, "toSessionId").to_string()
        } else {
            str_field(msg, "targetPlayerId").to_string()
        };
        if target.is_empty() || target == session_id {
            return;
        }
        let challenge = json!({
            "id": id,
            "fromGuestId": str_field(&challenge_in, "fromGuestId"),
            "fromSessionId": session_id,
            "fromName": if str_field(&challenge_in, "fromName").is_empty() { session_id } else { str_field(&challenge_in, "fromName") },
            "fromRating": int_field(&challenge_in, "fromRating", 1000),
            "toGuestId": str_field(&challenge_in, "toGuestId"),
            "toSessionId": target,
            "pet": challenge_in.get("pet").cloned().unwrap_or(json!({})),
            "team": challenge_in.get("team").cloned().unwrap_or(json!([])),
            "createdAt": now_millis(),
            "status": "pending",
        });
        self.inner.challenges.insert(id.clone(), challenge.clone());

        if self.is_connected(&target) {
            self.send_to(&target, "CHALLENGE_RECEIVED", challenge);
        } else {
            self.send_to(
                session_id,
                "CHALLENGE_TARGET_OFFLINE",
                json!({ "challengeId": id }),
            );
        }
    }

    fn on_challenge_accept(&self, session_id: &str, msg: &Value) {
        let challenge_id = str_field(msg, "challengeId").to_string();
        let challenge = match self.inner.challenges.get(&challenge_id) {
            Some(c) => c.clone(),
            None => return,
        };
        let from_session = str_field(&challenge, "fromSessionId").to_string();
        if from_session.is_empty() {
            return;
        }
        self.inner.challenges.remove(&challenge_id);

        let from_pet = challenge.get("pet").cloned().unwrap_or(json!({}));
        let to_pet = msg.get("pet").cloned().unwrap_or(json!({}));
        let from_name = str_field(&challenge, "fromName").to_string();
        let from_rating = int_field(&challenge, "fromRating", 1000);
        let to_rating = int_field(msg, "rating", 1000);
        let from_entry = json!({ "guestId": str_field(&challenge, "fromGuestId") });
        let to_entry = json!({ "guestId": str_field(msg, "guestId") });

        self.start_match(
            &from_session,
            &from_entry,
            &from_pet,
            &from_name,
            from_rating,
            session_id,
            &to_entry,
            &to_pet,
            session_id,
            to_rating,
        );
    }

    fn on_challenge_decline(&self, msg: &Value) {
        let challenge_id = str_field(msg, "challengeId").to_string();
        if let Some(challenge) = self.inner.challenges.get(&challenge_id) {
            let from = str_field(&challenge, "fromSessionId").to_string();
            self.send_to(
                &from,
                "CHALLENGE_DECLINED",
                json!({ "challengeId": challenge_id }),
            );
        }
        self.inner.challenges.remove(&challenge_id);
    }

    fn on_challenge_cancel(&self, msg: &Value) {
        let challenge_id = str_field(msg, "challengeId").to_string();
        if let Some(challenge) = self.inner.challenges.get(&challenge_id) {
            let to = str_field(&challenge, "toSessionId").to_string();
            self.send_to(
                &to,
                "CHALLENGE_CANCELLED",
                json!({ "challengeId": challenge_id }),
            );
        }
        self.inner.challenges.remove(&challenge_id);
    }

    fn on_action_submit(&self, session_id: &str, msg: &Value) {
        let match_id = str_field(msg, "roomId").to_string();
        let action = Action {
            skill_id: str_field(msg, "skillId").to_string(),
            power: int_field(msg, "power", 60) as i32,
            target: str_field(msg, "targetId").to_string(),
        };

        // Scope the mutable borrow so we never call back into the map while it is
        // held (DashMap shards would deadlock).
        let accepted = {
            let mut state = match self.inner.matches.get_mut(&match_id) {
                Some(s) => s,
                None => return,
            };
            if state.a_session == session_id {
                state.a_action = Some(action);
                true
            } else if state.b_session == session_id {
                state.b_action = Some(action);
                true
            } else {
                false
            }
        };

        if !accepted {
            self.send_to(session_id, "ACTION_REJECTED", json!({}));
            return;
        }
        self.send_to(session_id, "ACTION_ACCEPTED", json!({}));

        let both_ready = self
            .inner
            .matches
            .get(&match_id)
            .map(|s| s.a_action.is_some() && s.b_action.is_some())
            .unwrap_or(false);
        if both_ready {
            self.resolve_turn(&match_id);
        }
    }

    fn resolve_turn(&self, match_id: &str) {
        // Clone the fields we need so we can drop the DashMap borrow before sending.
        let snapshot = {
            let state = match self.inner.matches.get(match_id) {
                Some(s) => s.clone_state(),
                None => return,
            };
            state
        };

        let a_action = snapshot.a_action.clone().unwrap_or(Action {
            skill_id: "basic".into(),
            power: 50,
            target: snapshot.b.pet_id.clone(),
        });
        let b_action = snapshot.b_action.clone().unwrap_or(Action {
            skill_id: "basic".into(),
            power: 50,
            target: snapshot.a.pet_id.clone(),
        });

        // Resolve both hits simultaneously (order by speed for crit flavor only).
        let (a_dmg, a_crit, a_elem) = battle::calc_damage(
            snapshot.a.attack,
            &snapshot.a.element,
            snapshot.b.defense,
            &snapshot.b.element,
            a_action.power,
        );
        let (b_dmg, b_crit, b_elem) = battle::calc_damage(
            snapshot.b.attack,
            &snapshot.b.element,
            snapshot.a.defense,
            &snapshot.a.element,
            b_action.power,
        );

        let a_target_hp = snapshot.a.hp.saturating_sub(b_dmg).max(0);
        let b_target_hp = snapshot.b.hp.saturating_sub(a_dmg).max(0);

        let events = json!([
            {
                "actorId": snapshot.a_session,
                "actorPetId": snapshot.a.pet_id,
                "skillId": a_action.skill_id,
                "actionType": "attack",
                "targetPetId": if a_action.target.is_empty() { snapshot.b.pet_id.clone() } else { a_action.target.clone() },
                "damageDealt": a_dmg,
                "elementMultiplier": a_elem,
                "targetHpRemaining": b_target_hp,
                "isCrit": a_crit,
            },
            {
                "actorId": snapshot.b_session,
                "actorPetId": snapshot.b.pet_id,
                "skillId": b_action.skill_id,
                "actionType": "attack",
                "targetPetId": if b_action.target.is_empty() { snapshot.a.pet_id.clone() } else { b_action.target.clone() },
                "damageDealt": b_dmg,
                "elementMultiplier": b_elem,
                "targetHpRemaining": a_target_hp,
                "isCrit": b_crit,
            },
        ]);

        let is_finished = a_target_hp <= 0 || b_target_hp <= 0;
        let winner_session = if a_target_hp <= 0 && b_target_hp <= 0 {
            String::new() // draw
        } else if b_target_hp <= 0 {
            snapshot.a_session.clone()
        } else if a_target_hp <= 0 {
            snapshot.b_session.clone()
        } else {
            String::new()
        };

        let turn_payload = json!({
            "turn": snapshot.turn,
            "events": events,
            "isFinished": is_finished,
        });
        self.send_to(
            &snapshot.a_session,
            "PVP_TURN_RESOLVED",
            turn_payload.clone(),
        );
        self.send_to(&snapshot.b_session, "PVP_TURN_RESOLVED", turn_payload);

        if is_finished {
            let (a_new, a_delta) = elo_delta(
                snapshot.a_rating,
                snapshot.b_rating,
                &winner_session,
                &snapshot.a_session,
            );
            let (b_new, b_delta) = elo_delta(
                snapshot.b_rating,
                snapshot.a_rating,
                &winner_session,
                &snapshot.b_session,
            );
            let result = json!({
                "matchId": match_id,
                "roomId": match_id,
                "status": if winner_session.is_empty() { "DRAW" } else { "FINISHED" },
                "winnerId": winner_session,
                "turnsTotal": snapshot.turn,
                "ratingChanges": [
                    {
                        "playerId": snapshot.a_session,
                        "guestId": snapshot.a_guest,
                        "previousRating": snapshot.a_rating,
                        "newRating": a_new,
                        "delta": a_delta,
                        "wins": if winner_session == snapshot.a_session { 1 } else { 0 },
                        "losses": if !winner_session.is_empty() && winner_session != snapshot.a_session { 1 } else { 0 },
                        "streak": 0,
                    },
                    {
                        "playerId": snapshot.b_session,
                        "guestId": snapshot.b_guest,
                        "previousRating": snapshot.b_rating,
                        "newRating": b_new,
                        "delta": b_delta,
                        "wins": if winner_session == snapshot.b_session { 1 } else { 0 },
                        "losses": if !winner_session.is_empty() && winner_session != snapshot.b_session { 1 } else { 0 },
                        "streak": 0,
                    },
                ],
                "rewards": [],
                "settledAt": now_millis(),
            });
            self.send_to(&snapshot.a_session, "PVP_MATCH_FINISHED", result.clone());
            self.send_to(&snapshot.b_session, "PVP_MATCH_FINISHED", result);
            self.inner.matches.remove(match_id);
        } else {
            if let Some(mut state) = self.inner.matches.get_mut(match_id) {
                state.a.hp = a_target_hp;
                state.b.hp = b_target_hp;
                state.a_action = None;
                state.b_action = None;
                state.turn += 1;
            }
        }
    }

    /// Notify a player's opponent that they disconnected from an active match.
    fn notify_disconnect(&self, session_id: &str) {
        let match_ids: Vec<String> = self
            .inner
            .matches
            .iter()
            .filter(|e| e.a_session == session_id || e.b_session == session_id)
            .map(|e| e.key().clone())
            .collect();
        for mid in match_ids {
            if let Some(state) = self.inner.matches.get(&mid) {
                let opponent = if state.a_session == session_id {
                    state.b_session.clone()
                } else {
                    state.a_session.clone()
                };
                self.send_to(
                    &opponent,
                    "OPPONENT_DISCONNECTED",
                    json!({ "disconnectedPlayerId": session_id }),
                );
            }
        }
    }
}

impl MatchState {
    fn clone_state(&self) -> MatchSnapshot {
        MatchSnapshot {
            a_session: self.a_session.clone(),
            b_session: self.b_session.clone(),
            a: self.a.clone(),
            b: self.b.clone(),
            a_rating: self.a_rating,
            b_rating: self.b_rating,
            a_guest: self.a_guest.clone(),
            b_guest: self.b_guest.clone(),
            turn: self.turn,
            a_action: self.a_action.clone(),
            b_action: self.b_action.clone(),
        }
    }
}

struct MatchSnapshot {
    a_session: String,
    b_session: String,
    a: Fighter,
    b: Fighter,
    a_rating: i64,
    b_rating: i64,
    a_guest: String,
    b_guest: String,
    turn: u64,
    a_action: Option<Action>,
    b_action: Option<Action>,
}

/// Convert a client `pet` payload (camelCase) into a server-side fighter.
fn fighter_from_pet(pet: &Value, fallback_id: &str) -> Fighter {
    let element_raw = str_field(pet, "element");
    let element = if element_raw.is_empty() {
        "fire".to_string()
    } else {
        element_raw.to_lowercase()
    };
    let max_hp = int_field(pet, "maxHp", 500).max(1) as i32;
    let current_hp = int_field(pet, "currentHp", max_hp as i64).max(0) as i32;
    Fighter {
        pet_id: if str_field(pet, "petId").is_empty() {
            fallback_id.to_string()
        } else {
            str_field(pet, "petId").to_string()
        },
        element,
        attack: int_field(pet, "atk", 85).max(1) as i32,
        defense: int_field(pet, "def", 50).max(0) as i32,
        hp: if current_hp <= 0 { max_hp } else { current_hp },
    }
}

/// Standard Elo update (K = 32) for one player.
fn elo_delta(player: i64, opponent: i64, winner: &str, player_id: &str) -> (i64, i64) {
    if winner.is_empty() {
        return (player, 0);
    }
    let expected = 1.0 / (1.0 + 10f64.powi((opponent - player) as i32) / 400.0);
    let score = if winner == player_id { 1.0 } else { 0.0 };
    let delta = (32.0 * (score - expected)).round() as i64;
    (player + delta, delta)
}

/// Axum WebSocket upgrade handler.
pub async fn ws_upgrade(
    ws: WebSocketUpgrade,
    State(hub): State<Hub>,
    Path(_room): Path<String>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, hub))
}

/// Build the realtime WebSocket router (`/api/battle-pets/ws/pvp/:room`).
pub fn router(hub: Hub) -> axum::Router {
    axum::Router::new()
        .route(
            "/api/battle-pets/ws/pvp/:room",
            axum::routing::get(ws_upgrade),
        )
        .with_state(hub)
}

async fn handle_socket(socket: WebSocket, hub: Hub) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let conn_id = hub.attach(tx);

    let write_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sink.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    let mut bound_session: Option<String> = None;
    while let Some(Ok(msg)) = stream.next().await {
        match msg {
            Message::Text(text) => {
                let value: Value = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if let Some(sid) = value.get("sessionId").and_then(|v| v.as_str()) {
                    if !sid.is_empty() && bound_session.is_none() {
                        bound_session = Some(sid.to_string());
                        hub.bind(conn_id, sid);
                    }
                }
                if let Some(sid) = &bound_session {
                    hub.handle(sid, &value);
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    hub.notify_disconnect(bound_session.as_deref().unwrap_or(""));
    hub.detach(conn_id, bound_session.as_deref());
    write_task.abort();
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected_hub(sessions: &[&str]) -> (Hub, Vec<mpsc::UnboundedReceiver<String>>) {
        let hub = Hub::new();
        let mut receivers = Vec::new();
        for sid in sessions {
            let (tx, rx) = mpsc::unbounded_channel();
            let conn = hub.attach(tx);
            hub.bind(conn, sid);
            receivers.push(rx);
        }
        (hub, receivers)
    }

    fn recv_json(rx: &mut mpsc::UnboundedReceiver<String>) -> Value {
        let raw = rx.try_recv().expect("expected a message");
        serde_json::from_str(&raw).unwrap()
    }

    #[test]
    fn presence_query_returns_other_peers() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_presence_update(
            "a",
            &json!({ "guestId": "ga", "displayName": "Ann", "rating": 1200 }),
        );
        // a's own broadcast goes to b only.
        let _ = recv_json(&mut rxs[1]);
        hub.handle("b", &json!({ "type": "PRESENCE_QUERY" }));
        let list = recv_json(&mut rxs[1]);
        assert_eq!(list["type"], "PRESENCE_LIST");
        let players = list["data"]["players"].as_array().unwrap();
        assert_eq!(players.len(), 1);
        assert_eq!(players[0]["displayName"], "Ann");
    }

    #[test]
    fn queue_matchmaking_pairs_two_players() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_queue_join("a", &json!({ "guestId": "ga", "nickname": "Ann", "rating": 1000, "pet": { "petId": "pa", "element": "FIRE", "maxHp": 500, "atk": 90, "def": 40, "spd": 70 } }));
        let _ = recv_json(&mut rxs[0]); // QUEUE_JOINED
        hub.on_queue_join("b", &json!({ "guestId": "gb", "nickname": "Bob", "rating": 1000, "pet": { "petId": "pb", "element": "water", "maxHp": 500, "atk": 80, "def": 50, "spd": 60 } }));
        let _ = recv_json(&mut rxs[1]); // QUEUE_JOINED

        let a_match = recv_json(&mut rxs[0]);
        let b_match = recv_json(&mut rxs[1]);
        assert_eq!(a_match["type"], "MATCH_FOUND");
        assert_eq!(b_match["type"], "MATCH_FOUND");
        assert_eq!(a_match["data"]["opponent"]["playerId"], "b");
        assert_eq!(b_match["data"]["opponent"]["playerId"], "a");
        // Element is normalized to lowercase for the fighter.
        assert!(hub.inner.queue.is_empty());
    }

    #[test]
    fn room_create_then_join_updates_both_sides() {
        let (hub, mut rxs) = connected_hub(&["host", "guest"]);
        hub.on_room_create(
            "host",
            &json!({ "roomCode": "ABCD", "guestId": "gh", "pet": { "petId": "ph" } }),
        );
        let created = recv_json(&mut rxs[0]);
        assert_eq!(created["type"], "ROOM_CREATED");
        assert_eq!(created["data"]["room"]["status"], "waiting");

        hub.on_room_join(
            "guest",
            &json!({ "roomCode": "abcd", "guestId": "gg", "pet": { "petId": "pg" } }),
        );
        let host_update = recv_json(&mut rxs[0]);
        let guest_update = recv_json(&mut rxs[1]);
        assert_eq!(host_update["type"], "ROOM_UPDATED");
        assert_eq!(host_update["data"]["room"]["status"], "ready");
        assert_eq!(guest_update["data"]["room"]["guestSessionId"], "guest");
    }

    #[test]
    fn challenge_routes_to_target() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_challenge_create(
            "a",
            &json!({ "targetPlayerId": "b", "challenge": { "id": "c1", "fromGuestId": "ga", "fromName": "Ann", "fromRating": 1000, "pet": { "petId": "pa" } } }),
        );
        let received = recv_json(&mut rxs[1]);
        assert_eq!(received["type"], "CHALLENGE_RECEIVED");
        assert_eq!(received["data"]["id"], "c1");
        assert_eq!(received["data"]["fromSessionId"], "a");

        // Declining notifies the challenger.
        hub.on_challenge_decline(&json!({ "challengeId": "c1" }));
        let declined = recv_json(&mut rxs[0]);
        assert_eq!(declined["type"], "CHALLENGE_DECLINED");
    }

    #[test]
    fn match_resolves_turns_and_finishes() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_queue_join("a", &json!({ "guestId": "ga", "nickname": "Ann", "pet": { "petId": "pa", "element": "fire", "maxHp": 200, "atk": 95, "def": 10, "spd": 80 } }));
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join("b", &json!({ "guestId": "gb", "nickname": "Bob", "pet": { "petId": "pb", "element": "nature", "maxHp": 200, "atk": 90, "def": 10, "spd": 70 } }));
        let _ = recv_json(&mut rxs[1]);
        let a_match = recv_json(&mut rxs[0]);
        let _ = recv_json(&mut rxs[1]);
        let match_id = a_match["data"]["roomId"].as_str().unwrap().to_string();

        hub.on_action_submit(
            "a",
            &json!({ "roomId": match_id, "skillId": "flame_fang", "targetId": "pb", "power": 60 }),
        );
        let _ = recv_json(&mut rxs[0]); // ACTION_ACCEPTED
        hub.on_action_submit(
            "b",
            &json!({ "roomId": match_id, "skillId": "petal", "targetId": "pa", "power": 60 }),
        );
        let _ = recv_json(&mut rxs[1]); // ACTION_ACCEPTED

        let a_turn = recv_json(&mut rxs[0]);
        let b_turn = recv_json(&mut rxs[1]);
        assert_eq!(a_turn["type"], "PVP_TURN_RESOLVED");
        assert_eq!(b_turn["data"]["events"].as_array().unwrap().len(), 2);

        // Both pets start at 200 HP; a 60-power fire hit vs nature (1.3x) will
        // deal > 200 over several turns, so drive it to completion.
        let mut finished = a_turn["data"]["isFinished"].as_bool().unwrap_or(false);
        let mut guard = 0;
        while !finished && guard < 30 {
            guard += 1;
            hub.on_action_submit(
                "a",
                &json!({ "roomId": match_id, "skillId": "x", "targetId": "pb", "power": 60 }),
            );
            let _ = recv_json(&mut rxs[0]);
            hub.on_action_submit(
                "b",
                &json!({ "roomId": match_id, "skillId": "y", "targetId": "pa", "power": 60 }),
            );
            let _ = recv_json(&mut rxs[1]);
            let a_turn = recv_json(&mut rxs[0]);
            let _ = recv_json(&mut rxs[1]);
            finished = a_turn["data"]["isFinished"].as_bool().unwrap_or(false);
        }
        assert!(finished, "match should finish within the turn guard");

        let a_final = recv_json(&mut rxs[0]);
        assert_eq!(a_final["type"], "PVP_MATCH_FINISHED");
        let rc = a_final["data"]["ratingChanges"].as_array().unwrap();
        assert_eq!(rc.len(), 2);
    }
}
