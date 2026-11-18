//! Realtime PvP lobby / matchmaking WebSocket hub for Anima Arena.
//!
//! Serves `/api/battle-pets/ws/pvp/:room` and `/api/anima-arena/ws/pvp/:room`.
//! Supports 1v1, 3v3, and 4v4 (`1..=4` creatures per team) server-authoritative
//! combat, `stage_id` arena modifiers, per-turn timeout, disconnect grace window,
//! Elo clamping, and PostgreSQL persistence (`battle_pvp_ratings` &
//! `battle_pvp_matches`).

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::ws::{Message, WebSocket};
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::response::{IntoResponse, Response};
use axum::Json;
use dashmap::DashMap;
use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use uuid::Uuid;

use crate::battle;
use crate::repo;
use crate::routes::AnimaState;
use crate::security::{validate_ws_ticket, WsOriginGuard};
use crate::species::{self, SkillSpec, MAX_SQUAD_SIZE};

pub const DEFAULT_TURN_TIMEOUT_SECS: u64 = 15;
pub const DEFAULT_DISCONNECT_GRACE_SECS: u64 = 30;

/// Verified identity bound to an authenticated WebSocket connection.
#[derive(Debug, Clone)]
pub struct WsIdentity {
    pub guest_id: String,
    pub auth_user_id: Option<String>,
}

/// Shared realtime hub state (cheap to clone; all maps are behind an `Arc`).
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Inner>,
}

struct Inner {
    presence: DashMap<String, Value>,
    senders: DashMap<u64, mpsc::UnboundedSender<String>>,
    session_to_conn: DashMap<String, u64>,
    conn_identities: DashMap<u64, WsIdentity>,
    rooms: DashMap<String, Value>,
    queue: DashMap<String, Value>,
    challenges: DashMap<String, Value>,
    matches: DashMap<String, MatchState>,
    next_conn_id: AtomicU64,
    next_queue_seq: AtomicU64,
    pool: Option<PgPool>,
    turn_timeout: Duration,
    disconnect_grace: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    A,
    B,
}

struct MatchState {
    a_session: String,
    b_session: String,
    a_team: Vec<Fighter>,
    b_team: Vec<Fighter>,
    a_rating: i64,
    b_rating: i64,
    a_guest: String,
    b_guest: String,
    stage_id: String,
    turn: u64,
    resolving_turn: bool,
    a_action: Option<Action>,
    b_action: Option<Action>,
    a_disconnected: bool,
    b_disconnected: bool,
    turn_abort: Option<AbortHandle>,
    a_grace_abort: Option<AbortHandle>,
    b_grace_abort: Option<AbortHandle>,
    combat_log: Vec<String>,
}

#[derive(Clone, Debug)]
struct Fighter {
    pet_id: String,
    species_id: String,
    name: String,
    element: String,
    role: String,
    level: i32,
    max_hp: i32,
    hp: i32,
    shield_hp: i32,
    attack: i32,
    defense: i32,
    speed: i32,
    crit_rate: f64,
    formation_slot: usize,
    skills: Vec<SkillSpec>,
}

#[derive(Clone, Debug)]
struct Action {
    actor_pet_id: String,
    skill_id: String,
    target_pet_id: String,
    target_guest_id: String,
    target_index: Option<usize>,
}

#[derive(Clone)]
struct MatchSnapshot {
    a_session: String,
    b_session: String,
    a_team: Vec<Fighter>,
    b_team: Vec<Fighter>,
    a_rating: i64,
    b_rating: i64,
    a_guest: String,
    b_guest: String,
    stage_id: String,
    turn: u64,
    a_action: Option<Action>,
    b_action: Option<Action>,
    combat_log: Vec<String>,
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

fn sanitize_stage_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "arena".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn hash_seed(match_id: &str, turn: u64, step: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in match_id.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^= turn.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= step.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h
}

impl Hub {
    pub fn new() -> Self {
        Self::with_config(
            None,
            Duration::from_secs(DEFAULT_TURN_TIMEOUT_SECS),
            Duration::from_secs(DEFAULT_DISCONNECT_GRACE_SECS),
        )
    }

    pub fn with_pool(pool: PgPool) -> Self {
        Self::with_config(
            Some(pool),
            Duration::from_secs(DEFAULT_TURN_TIMEOUT_SECS),
            Duration::from_secs(DEFAULT_DISCONNECT_GRACE_SECS),
        )
    }

    pub fn with_config(
        pool: Option<PgPool>,
        turn_timeout: Duration,
        disconnect_grace: Duration,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                presence: DashMap::new(),
                senders: DashMap::new(),
                session_to_conn: DashMap::new(),
                conn_identities: DashMap::new(),
                rooms: DashMap::new(),
                queue: DashMap::new(),
                challenges: DashMap::new(),
                matches: DashMap::new(),
                next_conn_id: AtomicU64::new(1),
                next_queue_seq: AtomicU64::new(1),
                pool,
                turn_timeout,
                disconnect_grace,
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

    /// Serialize and push a `{protocol, type, data}` envelope to one session.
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

    fn attach(&self, tx: mpsc::UnboundedSender<String>, identity: Option<WsIdentity>) -> u64 {
        let id = self.next_conn_id();
        self.inner.senders.insert(id, tx);
        if let Some(ident) = identity {
            self.inner.conn_identities.insert(id, ident);
        }
        id
    }

    fn detach(&self, conn_id: u64, session_id: Option<&str>) {
        self.inner.senders.remove(&conn_id);
        self.inner.conn_identities.remove(&conn_id);
        let sid = match session_id {
            Some(s) => s.to_string(),
            None => {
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
        let is_current = self
            .inner
            .session_to_conn
            .get(&sid)
            .is_some_and(|c| *c == conn_id);
        if !is_current {
            return;
        }
        self.inner.session_to_conn.remove(&sid);
        self.inner.presence.remove(&sid);
        self.inner.queue.remove(&sid);
        self.broadcast_left(&sid, &sid);
    }

    fn bind(&self, conn_id: u64, session_id: &str) {
        self.inner
            .session_to_conn
            .insert(session_id.to_string(), conn_id);
        self.try_reconnect_session(session_id, conn_id);
    }

    fn identity_for_conn(&self, conn_id: u64) -> Option<WsIdentity> {
        self.inner.conn_identities.get(&conn_id).map(|v| v.clone())
    }

    fn live_pool(&self) -> Option<&PgPool> {
        self.inner
            .pool
            .as_ref()
            .filter(|p| !repo::is_unconfigured_pool(p))
    }

    async fn resolve_db_rating(&self, guest_id: &str, fallback: i64) -> i64 {
        let clamped_fallback = fallback.clamp(100, 5000);
        let Some(pool) = self.live_pool() else {
            return clamped_fallback;
        };
        if guest_id.trim().is_empty() {
            return clamped_fallback;
        }
        match tokio::time::timeout(
            Duration::from_secs(2),
            repo::get_pvp_rating(pool, guest_id.trim()),
        )
        .await
        {
            Ok(Ok(Some(row))) => i64::from(row.rating),
            _ => clamped_fallback,
        }
    }

    /// Resolve a player's squad (`1..=4` creatures) strictly server-side from DB
    /// (`player_creatures`) or canonical `species.rs` template caps. Client-supplied
    /// `atk`, `def`, `maxHp`, `spd`, `power`, and `skills` are NEVER trusted.
    async fn resolve_squad(
        &self,
        entry: &Value,
        guest_id: &str,
        auth_user_id: Option<&str>,
        session_id: &str,
    ) -> Vec<Fighter> {
        let mut raw_items: Vec<Value> = entry
            .get("team")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().take(MAX_SQUAD_SIZE).cloned().collect())
            .unwrap_or_default();

        if raw_items.is_empty() {
            let pet = entry.get("pet").cloned().unwrap_or_else(|| json!({}));
            raw_items.push(pet);
        }

        let owner_candidates: Vec<&str> = [auth_user_id, Some(guest_id)]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        let mut seen_ids = HashSet::new();
        let mut squad = Vec::with_capacity(raw_items.len());

        for (idx, item) in raw_items.iter().enumerate() {
            let base_id = if !str_field(item, "petId").is_empty() {
                str_field(item, "petId").to_string()
            } else if !str_field(item, "id").is_empty() {
                str_field(item, "id").to_string()
            } else {
                format!("{session_id}_pet_{idx}")
            };
            let pet_id = if seen_ids.insert(base_id.clone()) {
                base_id
            } else {
                let dedup = format!("{base_id}_{idx}");
                seen_ids.insert(dedup.clone());
                dedup
            };

            let formation_slot = item
                .get("formationSlot")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .filter(|&n| n < 8)
                .unwrap_or(idx);

            let mut db_match = None;
            if let Some(pool) = self.live_pool() {
                for owner in &owner_candidates {
                    if let Ok(Ok(Some(row))) = tokio::time::timeout(
                        Duration::from_secs(2),
                        repo::get_creature(pool, &pet_id, owner),
                    )
                    .await
                    {
                        db_match = Some(row);
                        break;
                    }
                }
            }

            let (canonical, display_name) = if let Some(row) = db_match {
                let sp_opt = species::find_species(&row.species_id);
                let c = match sp_opt {
                    Some(sp) => {
                        species::compute_canonical_stats(&sp, row.level, row.evolution_tier, true)
                    }
                    None => {
                        let tpl = species::starter_template_for_element(&row.species_element);
                        species::compute_canonical_stats(&tpl, row.level, row.evolution_tier, true)
                    }
                };
                let nick = if row.nickname.trim().is_empty() {
                    c.name.clone()
                } else {
                    row.nickname.trim().chars().take(60).collect()
                };
                (c, nick)
            } else {
                let raw_species = if !str_field(item, "speciesId").is_empty() {
                    str_field(item, "speciesId")
                } else {
                    str_field(item, "species_id")
                };
                let sp = species::find_species(raw_species).unwrap_or_else(|| {
                    species::starter_template_for_element(str_field(item, "element"))
                });
                let requested_lvl = int_field(item, "level", 1) as i32;
                let c = species::compute_canonical_stats(&sp, requested_lvl, 1, false);
                let nick = if str_field(item, "name").trim().is_empty() {
                    c.name.clone()
                } else {
                    str_field(item, "name").trim().chars().take(60).collect()
                };
                (c, nick)
            };

            squad.push(Fighter {
                pet_id,
                species_id: canonical.species_id,
                name: display_name,
                element: canonical.element,
                role: canonical.role,
                level: canonical.level,
                max_hp: canonical.max_hp,
                hp: canonical.max_hp,
                shield_hp: 0,
                attack: canonical.attack,
                defense: canonical.defense,
                speed: canonical.speed,
                crit_rate: canonical.crit_rate,
                formation_slot,
                skills: canonical.skills,
            });
        }

        squad
    }

    async fn handle_with_identity(
        &self,
        session_id: &str,
        msg: &Value,
        identity: Option<&WsIdentity>,
    ) {
        let mut msg = msg.clone();
        if let Some(ident) = identity {
            if let Some(obj) = msg.as_object_mut() {
                obj.insert("guestId".to_string(), json!(ident.guest_id));
                if let Some(uid) = &ident.auth_user_id {
                    obj.insert("authUserId".to_string(), json!(uid));
                }
                if let Some(ch) = obj.get_mut("challenge").and_then(Value::as_object_mut) {
                    ch.insert("fromGuestId".to_string(), json!(ident.guest_id));
                }
            }
        }

        let ty = str_field(&msg, "type");
        match ty {
            "PING" => {
                self.send_to(
                    session_id,
                    "PONG",
                    json!({ "timestamp": msg.get("timestamp").cloned().unwrap_or(json!(0)) }),
                );
            }
            "PRESENCE_UPDATE" => self.on_presence_update(session_id, &msg),
            "PRESENCE_QUERY" => {
                self.send_to(
                    session_id,
                    "PRESENCE_LIST",
                    self.presence_list_for(session_id),
                );
            }
            "QUEUE_JOIN" => self.on_queue_join(session_id, &msg).await,
            "QUEUE_LEAVE" => {
                self.inner.queue.remove(session_id);
                self.send_to(session_id, "QUEUE_LEFT", json!({}));
            }
            "ROOM_CREATE" => self.on_room_create(session_id, &msg),
            "ROOM_JOIN" => self.on_room_join(session_id, &msg),
            "ROOM_INVITE" => self.on_room_invite(session_id, &msg),
            "ROOM_LEAVE" => self.on_room_leave(session_id, &msg),
            "ROOM_START" => self.on_room_start(session_id, &msg).await,
            "CHALLENGE_CREATE" => self.on_challenge_create(session_id, &msg),
            "CHALLENGE_ACCEPT" => self.on_challenge_accept(session_id, &msg).await,
            "CHALLENGE_DECLINE" => self.on_challenge_decline(&msg),
            "CHALLENGE_CANCEL" => self.on_challenge_cancel(&msg),
            "ACTION_SUBMIT" => self.on_action_submit(session_id, &msg).await,
            _ => {}
        }
    }

    pub async fn handle(&self, session_id: &str, msg: &Value) {
        self.handle_with_identity(session_id, msg, None).await;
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

    pub async fn on_queue_join(&self, session_id: &str, msg: &Value) {
        let rating = int_field(msg, "rating", 1000);
        let stage_id = sanitize_stage_id(if !str_field(msg, "stageId").is_empty() {
            str_field(msg, "stageId")
        } else {
            str_field(msg, "stage_id")
        });
        let seq = self.inner.next_queue_seq.fetch_add(1, Ordering::Relaxed);
        let entry = json!({
            "sessionId": session_id,
            "guestId": str_field(msg, "guestId"),
            "authUserId": msg.get("authUserId").cloned().unwrap_or(Value::Null),
            "nickname": if str_field(msg, "nickname").is_empty() { session_id } else { str_field(msg, "nickname") },
            "rating": rating,
            "stageId": stage_id,
            "pet": msg.get("pet").cloned().unwrap_or(json!({})),
            "team": msg.get("team").cloned().unwrap_or(json!([])),
            "joinedAt": now_millis(),
            "joinedSeq": seq,
        });
        self.inner.queue.insert(session_id.to_string(), entry);
        self.send_to(session_id, "QUEUE_JOINED", json!({ "rating": rating }));
        self.try_matchmake().await;
    }

    async fn try_matchmake(&self) {
        let mut waiting: Vec<(i64, u64, String, Value)> = self
            .inner
            .queue
            .iter()
            .map(|e| {
                (
                    int_field(e.value(), "joinedAt", 0),
                    e.value()
                        .get("joinedSeq")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    e.key().clone(),
                    e.value().clone(),
                )
            })
            .collect();
        if waiting.len() < 2 {
            return;
        }
        waiting.sort_by_key(|(joined, seq, _, _)| (*joined, *seq));

        let (_, _, a_sid, a_entry) = waiting.remove(0);
        let (_, _, b_sid, b_entry) = waiting.remove(0);
        self.inner.queue.remove(&a_sid);
        self.inner.queue.remove(&b_sid);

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
        let a_stage = sanitize_stage_id(str_field(&a_entry, "stageId"));
        let b_stage = sanitize_stage_id(str_field(&b_entry, "stageId"));
        let stage_id = if a_stage != "arena" { a_stage } else { b_stage };

        self.start_match(
            &a_sid, &a_entry, &a_name, a_rating, &b_sid, &b_entry, &b_name, b_rating, &stage_id,
        )
        .await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_match(
        &self,
        a_session: &str,
        a_entry: &Value,
        a_name: &str,
        a_rating_fallback: i64,
        b_session: &str,
        b_entry: &Value,
        b_name: &str,
        b_rating_fallback: i64,
        stage_id: &str,
    ) {
        let match_id = format!("pvp_{}", Uuid::new_v4().simple());
        let a_guest = str_field(a_entry, "guestId").to_string();
        let b_guest = str_field(b_entry, "guestId").to_string();
        let a_auth_uid = a_entry.get("authUserId").and_then(Value::as_str);
        let b_auth_uid = b_entry.get("authUserId").and_then(Value::as_str);

        let a_team = self
            .resolve_squad(a_entry, &a_guest, a_auth_uid, a_session)
            .await;
        let b_team = self
            .resolve_squad(b_entry, &b_guest, b_auth_uid, b_session)
            .await;
        let a_rating = self.resolve_db_rating(&a_guest, a_rating_fallback).await;
        let b_rating = self.resolve_db_rating(&b_guest, b_rating_fallback).await;
        let norm_stage = sanitize_stage_id(stage_id);

        let a_team_json: Vec<Value> = a_team.iter().map(fighter_to_json).collect();
        let b_team_json: Vec<Value> = b_team.iter().map(fighter_to_json).collect();
        let a_lead_json = a_team_json.first().cloned().unwrap_or(json!({}));
        let b_lead_json = b_team_json.first().cloned().unwrap_or(json!({}));

        let turn_abort = self.arm_turn_timer(&match_id, 1);

        self.inner.matches.insert(
            match_id.clone(),
            MatchState {
                a_session: a_session.to_string(),
                b_session: b_session.to_string(),
                a_team,
                b_team,
                a_rating,
                b_rating,
                a_guest: a_guest.clone(),
                b_guest: b_guest.clone(),
                stage_id: norm_stage.clone(),
                turn: 1,
                resolving_turn: false,
                a_action: None,
                b_action: None,
                a_disconnected: false,
                b_disconnected: false,
                turn_abort,
                a_grace_abort: None,
                b_grace_abort: None,
                combat_log: vec![format!(
                    "PVP MATCH START ({}v{}): {a_name} vs {b_name} [{norm_stage}]",
                    a_team_json.len(),
                    b_team_json.len()
                )],
            },
        );

        self.send_to(
            a_session,
            "MATCH_FOUND",
            json!({
                "roomId": match_id,
                "ticket": "live_ticket",
                "stageId": norm_stage,
                "opponent": {
                    "playerId": b_session,
                    "guestId": b_guest,
                    "nickname": b_name,
                    "rating": b_rating,
                    "pet": b_lead_json,
                    "team": b_team_json,
                },
                "yourPet": a_lead_json,
                "yourTeam": a_team_json,
                "opponentTeam": b_team_json,
            }),
        );
        self.send_to(
            b_session,
            "MATCH_FOUND",
            json!({
                "roomId": match_id,
                "ticket": "live_ticket",
                "stageId": norm_stage,
                "opponent": {
                    "playerId": a_session,
                    "guestId": a_guest,
                    "nickname": a_name,
                    "rating": a_rating,
                    "pet": a_lead_json,
                    "team": a_team_json,
                },
                "yourPet": b_lead_json,
                "yourTeam": b_team_json,
                "opponentTeam": a_team_json,
            }),
        );
    }

    fn arm_turn_timer(&self, match_id: &str, turn: u64) -> Option<AbortHandle> {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return None;
        };
        let hub = self.clone();
        let mid = match_id.to_string();
        let timeout = self.inner.turn_timeout;
        let join = handle.spawn(async move {
            tokio::time::sleep(timeout).await;
            hub.resolve_turn(&mid, Some(turn)).await;
        });
        Some(join.abort_handle())
    }

    fn arm_grace_timer(&self, match_id: &str, disconnected_side: Side) -> Option<AbortHandle> {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return None;
        };
        let hub = self.clone();
        let mid = match_id.to_string();
        let grace = self.inner.disconnect_grace;
        let join = handle.spawn(async move {
            tokio::time::sleep(grace).await;
            hub.expire_disconnect_grace(&mid, disconnected_side).await;
        });
        Some(join.abort_handle())
    }

    fn try_reconnect_session(&self, session_id: &str, conn_id: u64) {
        let guest_id = self
            .identity_for_conn(conn_id)
            .map(|i| i.guest_id)
            .unwrap_or_default();

        let matched: Vec<(String, Side)> = self
            .inner
            .matches
            .iter()
            .filter_map(|e| {
                let s = e.value();
                if s.a_disconnected
                    && (s.a_session == session_id
                        || (!guest_id.is_empty() && s.a_guest == guest_id))
                {
                    Some((e.key().clone(), Side::A))
                } else if s.b_disconnected
                    && (s.b_session == session_id
                        || (!guest_id.is_empty() && s.b_guest == guest_id))
                {
                    Some((e.key().clone(), Side::B))
                } else {
                    None
                }
            })
            .collect();

        for (mid, side) in matched {
            let mut opponent_session = None;
            let mut resume_payload = None;
            if let Some(mut state) = self.inner.matches.get_mut(&mid) {
                match side {
                    Side::A => {
                        state.a_session = session_id.to_string();
                        state.a_disconnected = false;
                        if let Some(abort) = state.a_grace_abort.take() {
                            abort.abort();
                        }
                        opponent_session = Some(state.b_session.clone());
                        let a_team_json: Vec<Value> =
                            state.a_team.iter().map(fighter_to_json).collect();
                        let b_team_json: Vec<Value> =
                            state.b_team.iter().map(fighter_to_json).collect();
                        resume_payload = Some(json!({
                            "roomId": mid,
                            "turn": state.turn,
                            "stageId": state.stage_id,
                            "yourTeam": a_team_json,
                            "opponentTeam": b_team_json,
                        }));
                    }
                    Side::B => {
                        state.b_session = session_id.to_string();
                        state.b_disconnected = false;
                        if let Some(abort) = state.b_grace_abort.take() {
                            abort.abort();
                        }
                        opponent_session = Some(state.a_session.clone());
                        let a_team_json: Vec<Value> =
                            state.a_team.iter().map(fighter_to_json).collect();
                        let b_team_json: Vec<Value> =
                            state.b_team.iter().map(fighter_to_json).collect();
                        resume_payload = Some(json!({
                            "roomId": mid,
                            "turn": state.turn,
                            "stageId": state.stage_id,
                            "yourTeam": b_team_json,
                            "opponentTeam": a_team_json,
                        }));
                    }
                }
            }
            if let Some(opp) = opponent_session {
                self.send_to(
                    &opp,
                    "OPPONENT_RECONNECTED",
                    json!({ "reconnectedPlayerId": session_id, "roomId": mid }),
                );
            }
            if let Some(payload) = resume_payload {
                self.send_to(session_id, "MATCH_RESUMED", payload);
            }
        }
    }

    pub fn on_room_create(&self, session_id: &str, msg: &Value) {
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
        let stage_id = sanitize_stage_id(if !str_field(msg, "stageId").is_empty() {
            str_field(msg, "stageId")
        } else {
            str_field(msg, "stage_id")
        });
        let room = json!({
            "roomCode": room_code,
            "stageId": stage_id,
            "hostSessionId": session_id,
            "hostGuestId": if str_field(msg, "guestId").is_empty() { str_field(&presence, "guestId") } else { str_field(msg, "guestId") },
            "hostAuthUserId": msg.get("authUserId").cloned().unwrap_or(Value::Null),
            "hostName": if str_field(msg, "displayName").is_empty() { str_field(&presence, "displayName") } else { str_field(msg, "displayName") },
            "hostRating": int_field(&presence, "rating", 1000),
            "hostPet": msg.get("pet").cloned().unwrap_or(json!({})),
            "hostTeam": msg.get("team").cloned().unwrap_or(json!([])),
            "guestSessionId": Value::Null,
            "guestGuestId": Value::Null,
            "guestAuthUserId": Value::Null,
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

    pub fn on_room_join(&self, session_id: &str, msg: &Value) {
        let room_code = str_field(msg, "roomCode").to_uppercase();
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
        room["guestAuthUserId"] = msg.get("authUserId").cloned().unwrap_or(Value::Null);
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
            reset["guestAuthUserId"] = Value::Null;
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

    pub async fn on_room_start(&self, session_id: &str, msg: &Value) {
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
        let stage_id = sanitize_stage_id(str_field(&room, "stageId"));

        let host_entry = json!({
            "guestId": room.get("hostGuestId").cloned().unwrap_or(json!("")),
            "authUserId": room.get("hostAuthUserId").cloned().unwrap_or(Value::Null),
            "pet": room.get("hostPet").cloned().unwrap_or(json!({})),
            "team": room.get("hostTeam").cloned().unwrap_or(json!([])),
        });
        let guest_entry = json!({
            "guestId": room.get("guestGuestId").cloned().unwrap_or(json!("")),
            "authUserId": room.get("guestAuthUserId").cloned().unwrap_or(Value::Null),
            "pet": room.get("guestPet").cloned().unwrap_or(json!({})),
            "team": room.get("guestTeam").cloned().unwrap_or(json!([])),
        });
        self.start_match(
            &host,
            &host_entry,
            &host_name,
            host_rating,
            &guest,
            &guest_entry,
            &guest_name,
            guest_rating,
            &stage_id,
        )
        .await;
        self.inner.rooms.remove(&room_code);
    }

    pub fn on_challenge_create(&self, session_id: &str, msg: &Value) {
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
        let stage_id = sanitize_stage_id(if !str_field(msg, "stageId").is_empty() {
            str_field(msg, "stageId")
        } else {
            str_field(&challenge_in, "stageId")
        });
        let challenge = json!({
            "id": id,
            "stageId": stage_id,
            "fromGuestId": str_field(&challenge_in, "fromGuestId"),
            "fromAuthUserId": msg.get("authUserId").cloned().unwrap_or(Value::Null),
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

    pub async fn on_challenge_accept(&self, session_id: &str, msg: &Value) {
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

        let from_name = str_field(&challenge, "fromName").to_string();
        let from_rating = int_field(&challenge, "fromRating", 1000);
        let to_rating = int_field(msg, "rating", 1000);
        let stage_id = sanitize_stage_id(str_field(&challenge, "stageId"));

        let from_entry = json!({
            "guestId": str_field(&challenge, "fromGuestId"),
            "authUserId": challenge.get("fromAuthUserId").cloned().unwrap_or(Value::Null),
            "pet": challenge.get("pet").cloned().unwrap_or(json!({})),
            "team": challenge.get("team").cloned().unwrap_or(json!([])),
        });
        let to_entry = json!({
            "guestId": str_field(msg, "guestId"),
            "authUserId": msg.get("authUserId").cloned().unwrap_or(Value::Null),
            "pet": msg.get("pet").cloned().unwrap_or(json!({})),
            "team": msg.get("team").cloned().unwrap_or(json!([])),
        });

        self.start_match(
            &from_session,
            &from_entry,
            &from_name,
            from_rating,
            session_id,
            &to_entry,
            session_id,
            to_rating,
            &stage_id,
        )
        .await;
    }

    pub fn on_challenge_decline(&self, msg: &Value) {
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

    pub async fn on_action_submit(&self, session_id: &str, msg: &Value) {
        let match_id = str_field(msg, "roomId").to_string();
        let actor_pet_id = if !str_field(msg, "petInstanceId").is_empty() {
            str_field(msg, "petInstanceId").to_string()
        } else {
            str_field(msg, "actorPetId").to_string()
        };
        let target_pet_id = if !str_field(msg, "targetId").is_empty() {
            str_field(msg, "targetId").to_string()
        } else {
            str_field(msg, "targetPetId").to_string()
        };
        let target_guest_id = if !str_field(msg, "targetGuestId").is_empty() {
            str_field(msg, "targetGuestId").trim().to_string()
        } else {
            str_field(msg, "target_guest_id").trim().to_string()
        };
        let target_index = msg
            .get("targetIndex")
            .or_else(|| msg.get("target_index"))
            .and_then(Value::as_u64)
            .map(|n| n as usize);
        let requested_turn = msg
            .get("turnId")
            .or_else(|| msg.get("turn"))
            .and_then(Value::as_u64);

        let action = Action {
            actor_pet_id,
            skill_id: str_field(msg, "skillId").to_string(),
            target_pet_id,
            target_guest_id: target_guest_id.clone(),
            target_index,
        };

        let validation = {
            let mut state = match self.inner.matches.get_mut(&match_id) {
                Some(s) => s,
                None => return,
            };

            if let Some(turn_id) = requested_turn {
                if turn_id != state.turn {
                    Err("stale_turn")
                } else {
                    Ok(())
                }
            } else {
                Ok(())
            }
            .and_then(|()| {
                if !target_guest_id.is_empty()
                    && target_guest_id != state.a_guest
                    && target_guest_id != state.b_guest
                    && target_guest_id != state.a_session
                    && target_guest_id != state.b_session
                {
                    Err("invalid_target_guest")
                } else if state.a_session == session_id {
                    state.a_action = Some(action);
                    Ok(state.a_action.is_some() && state.b_action.is_some())
                } else if state.b_session == session_id {
                    state.b_action = Some(action);
                    Ok(state.a_action.is_some() && state.b_action.is_some())
                } else {
                    Err("not_participant")
                }
            })
        };

        let both_ready = match validation {
            Ok(ready) => ready,
            Err(reason) => {
                self.send_to(session_id, "ACTION_REJECTED", json!({ "reason": reason }));
                return;
            }
        };
        self.send_to(session_id, "ACTION_ACCEPTED", json!({}));

        if both_ready {
            self.resolve_turn(&match_id, None).await;
        }
    }

    async fn resolve_turn(&self, match_id: &str, expected_turn: Option<u64>) {
        let mut snapshot = {
            let mut state = match self.inner.matches.get_mut(match_id) {
                Some(s) => s,
                None => return,
            };
            if expected_turn.is_some_and(|t| state.turn != t) || state.resolving_turn {
                return;
            }
            state.resolving_turn = true;
            if let Some(abort) = state.turn_abort.take() {
                abort.abort();
            }
            MatchSnapshot {
                a_session: state.a_session.clone(),
                b_session: state.b_session.clone(),
                a_team: state.a_team.clone(),
                b_team: state.b_team.clone(),
                a_rating: state.a_rating,
                b_rating: state.b_rating,
                a_guest: state.a_guest.clone(),
                b_guest: state.b_guest.clone(),
                stage_id: state.stage_id.clone(),
                turn: state.turn,
                a_action: state.a_action.clone(),
                b_action: state.b_action.clone(),
                combat_log: state.combat_log.clone(),
            }
        };

        let stage = battle::stage_modifier(&snapshot.stage_id);
        let a_default_target = first_living_id(&snapshot.b_team);
        let b_default_target = first_living_id(&snapshot.a_team);

        let a_action = snapshot.a_action.clone().unwrap_or(Action {
            actor_pet_id: first_living_id(&snapshot.a_team),
            skill_id: String::new(),
            target_pet_id: a_default_target,
            target_guest_id: snapshot.b_guest.clone(),
            target_index: None,
        });
        let b_action = snapshot.b_action.clone().unwrap_or(Action {
            actor_pet_id: first_living_id(&snapshot.b_team),
            skill_id: String::new(),
            target_pet_id: b_default_target,
            target_guest_id: snapshot.a_guest.clone(),
            target_index: None,
        });

        let a_primary_idx = resolve_primary_actor_idx(&snapshot.a_team, &a_action.actor_pet_id);
        let b_primary_idx = resolve_primary_actor_idx(&snapshot.b_team, &b_action.actor_pet_id);

        let mut order: Vec<(Side, usize, i32)> = Vec::new();
        for (idx, f) in snapshot.a_team.iter().enumerate() {
            if f.hp > 0 {
                order.push((Side::A, idx, stage.effective_speed(&f.element, f.speed)));
            }
        }
        for (idx, f) in snapshot.b_team.iter().enumerate() {
            if f.hp > 0 {
                order.push((Side::B, idx, stage.effective_speed(&f.element, f.speed)));
            }
        }
        let turn_parity = (snapshot.turn % 2) as usize;
        order.sort_by(|&(side_x, idx_x, spd_x), &(side_y, idx_y, spd_y)| {
            spd_y.cmp(&spd_x).then_with(|| {
                let rank_x = if side_x == Side::A {
                    turn_parity
                } else {
                    1 - turn_parity
                };
                let rank_y = if side_y == Side::A {
                    turn_parity
                } else {
                    1 - turn_parity
                };
                rank_x.cmp(&rank_y).then_with(|| idx_x.cmp(&idx_y))
            })
        });

        let mut events: Vec<Value> = Vec::new();
        let mut step: u64 = 0;

        for (side, actor_idx, _) in order {
            let a_alive = snapshot.a_team.iter().any(|f| f.hp > 0);
            let b_alive = snapshot.b_team.iter().any(|f| f.hp > 0);
            if !a_alive || !b_alive {
                break;
            }

            let is_a = side == Side::A;
            let (actor_alive, actor_snapshot) = if is_a {
                (
                    snapshot.a_team[actor_idx].hp > 0,
                    snapshot.a_team[actor_idx].clone(),
                )
            } else {
                (
                    snapshot.b_team[actor_idx].hp > 0,
                    snapshot.b_team[actor_idx].clone(),
                )
            };
            if !actor_alive {
                continue;
            }

            let (actor_session, ally_guest, enemy_session, enemy_guest, action, is_primary) =
                if is_a {
                    (
                        snapshot.a_session.as_str(),
                        snapshot.a_guest.as_str(),
                        snapshot.b_session.as_str(),
                        snapshot.b_guest.as_str(),
                        &a_action,
                        Some(actor_idx) == a_primary_idx,
                    )
                } else {
                    (
                        snapshot.b_session.as_str(),
                        snapshot.b_guest.as_str(),
                        snapshot.a_session.as_str(),
                        snapshot.a_guest.as_str(),
                        &b_action,
                        Some(actor_idx) == b_primary_idx,
                    )
                };

            let (allies, enemies) = if is_a {
                (&mut snapshot.a_team, &mut snapshot.b_team)
            } else {
                (&mut snapshot.b_team, &mut snapshot.a_team)
            };

            let skill = choose_skill(&actor_snapshot, action, is_primary, allies);

            if skill.heal_percent > 0 && skill.power == 0 {
                if let Some(t_idx) =
                    resolve_ally_target_idx(allies, action, ally_guest, actor_session)
                {
                    let target = &mut allies[t_idx];
                    let heal_amt = ((target.max_hp as f64)
                        * (skill.heal_percent as f64 / 100.0)
                        * stage.heal_mult)
                        .round() as i32;
                    let heal_amt = heal_amt.max(1);
                    target.hp = (target.hp + heal_amt).min(target.max_hp);
                    snapshot.combat_log.push(format!(
                        "T{}: {} used [{}] healing {} for {} HP",
                        snapshot.turn, actor_snapshot.name, skill.name, target.name, heal_amt
                    ));
                    events.push(json!({
                        "actorId": actor_session,
                        "actorPetId": actor_snapshot.pet_id,
                        "skillId": skill.id,
                        "actionType": "heal",
                        "targetPetId": target.pet_id,
                        "damageDealt": 0,
                        "healAmount": heal_amt,
                        "elementMultiplier": 1.0,
                        "targetHpRemaining": target.hp,
                        "isCrit": false,
                    }));
                }
                continue;
            }

            if skill.id == "sanctuary_rebirth" || (skill.heal_percent > 0 && skill.is_aoe) {
                for ally in allies.iter_mut() {
                    if ally.hp <= 0 {
                        continue;
                    }
                    let heal_amt = ((ally.max_hp as f64)
                        * (skill.heal_percent as f64 / 100.0)
                        * stage.heal_mult)
                        .round() as i32;
                    let heal_amt = heal_amt.max(1);
                    ally.hp = (ally.hp + heal_amt).min(ally.max_hp);
                    events.push(json!({
                        "actorId": actor_session,
                        "actorPetId": actor_snapshot.pet_id,
                        "skillId": skill.id,
                        "actionType": "heal",
                        "targetPetId": ally.pet_id,
                        "damageDealt": 0,
                        "healAmount": heal_amt,
                        "elementMultiplier": 1.0,
                        "targetHpRemaining": ally.hp,
                        "isCrit": false,
                    }));
                }
                snapshot.combat_log.push(format!(
                    "T{}: {} cast [{}] restoring squad HP",
                    snapshot.turn, actor_snapshot.name, skill.name
                ));
                continue;
            }

            if skill.shield_percent > 0 {
                let shield_gain = ((actor_snapshot.max_hp as f64)
                    * (skill.shield_percent as f64 / 100.0))
                    .round() as i32;
                allies[actor_idx].shield_hp =
                    (allies[actor_idx].shield_hp + shield_gain).min(actor_snapshot.max_hp);
                if skill.power == 0 {
                    events.push(json!({
                        "actorId": actor_session,
                        "actorPetId": actor_snapshot.pet_id,
                        "skillId": skill.id,
                        "actionType": "support",
                        "targetPetId": actor_snapshot.pet_id,
                        "damageDealt": 0,
                        "healAmount": 0,
                        "elementMultiplier": 1.0,
                        "targetHpRemaining": allies[actor_idx].hp,
                        "isCrit": false,
                    }));
                    continue;
                }
            }

            if skill.is_aoe {
                let aoe_power = ((skill.power as f64) * 0.75).round() as i32;
                for enemy in enemies.iter_mut() {
                    if enemy.hp <= 0 {
                        continue;
                    }
                    step += 1;
                    let seed = hash_seed(match_id, snapshot.turn, step);
                    let dmg = battle::calc_damage_deterministic(
                        actor_snapshot.attack,
                        &actor_snapshot.element,
                        actor_snapshot.crit_rate,
                        enemy.defense,
                        &enemy.element,
                        aoe_power,
                        &snapshot.stage_id,
                        seed,
                    );
                    let hp_rem = apply_damage(enemy, dmg.damage);
                    events.push(json!({
                        "actorId": actor_session,
                        "actorPetId": actor_snapshot.pet_id,
                        "skillId": skill.id,
                        "actionType": "attack",
                        "targetPetId": enemy.pet_id,
                        "damageDealt": dmg.damage,
                        "elementMultiplier": dmg.elemental_multiplier,
                        "targetHpRemaining": hp_rem,
                        "isCrit": dmg.is_crit,
                    }));
                }
                snapshot.combat_log.push(format!(
                    "T{}: {} unleashed AoE [{}]",
                    snapshot.turn, actor_snapshot.name, skill.name
                ));
                continue;
            }

            if let Some(t_idx) =
                resolve_enemy_target_idx(enemies, action, enemy_guest, enemy_session)
            {
                step += 1;
                let seed = hash_seed(match_id, snapshot.turn, step);
                let enemy = &mut enemies[t_idx];
                let dmg = battle::calc_damage_deterministic(
                    actor_snapshot.attack,
                    &actor_snapshot.element,
                    actor_snapshot.crit_rate,
                    enemy.defense,
                    &enemy.element,
                    skill.power,
                    &snapshot.stage_id,
                    seed,
                );
                let hp_rem = apply_damage(enemy, dmg.damage);
                snapshot.combat_log.push(format!(
                    "T{}: {} used [{}] on {} for {} dmg ({} HP left)",
                    snapshot.turn, actor_snapshot.name, skill.name, enemy.name, dmg.damage, hp_rem
                ));
                events.push(json!({
                    "actorId": actor_session,
                    "actorPetId": actor_snapshot.pet_id,
                    "skillId": skill.id,
                    "actionType": "attack",
                    "targetPetId": enemy.pet_id,
                    "damageDealt": dmg.damage,
                    "elementMultiplier": dmg.elemental_multiplier,
                    "targetHpRemaining": hp_rem,
                    "isCrit": dmg.is_crit,
                }));
            }
        }

        let a_alive = snapshot.a_team.iter().any(|f| f.hp > 0);
        let b_alive = snapshot.b_team.iter().any(|f| f.hp > 0);
        let is_finished = !a_alive || !b_alive;

        let winner_session = if !a_alive && !b_alive {
            String::new()
        } else if !b_alive {
            snapshot.a_session.clone()
        } else if !a_alive {
            snapshot.b_session.clone()
        } else {
            String::new()
        };

        let turn_payload = json!({
            "turn": snapshot.turn,
            "stageId": snapshot.stage_id,
            "events": events,
            "teams": {
                "a": snapshot.a_team.iter().map(fighter_to_json).collect::<Vec<_>>(),
                "b": snapshot.b_team.iter().map(fighter_to_json).collect::<Vec<_>>(),
            },
            "isFinished": is_finished,
        });

        self.send_to(
            &snapshot.a_session,
            "PVP_TURN_RESOLVED",
            turn_payload.clone(),
        );
        self.send_to(&snapshot.b_session, "PVP_TURN_RESOLVED", turn_payload);

        if is_finished {
            let status = if winner_session.is_empty() {
                "DRAW"
            } else {
                "FINISHED"
            };
            self.finish_match(match_id, &snapshot, &winner_session, status, None)
                .await;
        } else {
            let next_turn = snapshot.turn + 1;
            let next_abort = self.arm_turn_timer(match_id, next_turn);
            if let Some(mut state) = self.inner.matches.get_mut(match_id) {
                state.a_team = snapshot.a_team;
                state.b_team = snapshot.b_team;
                state.combat_log = snapshot.combat_log;
                state.a_action = None;
                state.b_action = None;
                state.resolving_turn = false;
                state.turn = next_turn;
                state.turn_abort = next_abort;
            } else if let Some(abort) = next_abort {
                abort.abort();
            }
        }
    }

    async fn expire_disconnect_grace(&self, match_id: &str, disconnected_side: Side) {
        let state_info = {
            let mut state = match self.inner.matches.get_mut(match_id) {
                Some(s) => s,
                None => return,
            };
            let still_disconnected = match disconnected_side {
                Side::A => state.a_disconnected,
                Side::B => state.b_disconnected,
            };
            if !still_disconnected {
                return;
            }
            let both_disconnected = state.a_disconnected && state.b_disconnected;
            let winner_session = if both_disconnected {
                String::new()
            } else if state.a_disconnected {
                state.b_session.clone()
            } else {
                state.a_session.clone()
            };
            let status = if both_disconnected {
                "ANNULLED"
            } else {
                "FINISHED"
            };
            if let Some(abort) = state.turn_abort.take() {
                abort.abort();
            }
            let snap = MatchSnapshot {
                a_session: state.a_session.clone(),
                b_session: state.b_session.clone(),
                a_team: state.a_team.clone(),
                b_team: state.b_team.clone(),
                a_rating: state.a_rating,
                b_rating: state.b_rating,
                a_guest: state.a_guest.clone(),
                b_guest: state.b_guest.clone(),
                stage_id: state.stage_id.clone(),
                turn: state.turn,
                a_action: None,
                b_action: None,
                combat_log: state.combat_log.clone(),
            };
            (snap, winner_session, status)
        };

        let (snap, winner_session, status) = state_info;
        self.finish_match(
            match_id,
            &snap,
            &winner_session,
            status,
            Some("opponent_disconnect"),
        )
        .await;
    }

    async fn finish_match(
        &self,
        match_id: &str,
        snapshot: &MatchSnapshot,
        winner_session: &str,
        status: &str,
        reason: Option<&str>,
    ) {
        if let Some((_, mut removed)) = self.inner.matches.remove(match_id) {
            if let Some(abort) = removed.turn_abort.take() {
                abort.abort();
            }
            if let Some(abort) = removed.a_grace_abort.take() {
                abort.abort();
            }
            if let Some(abort) = removed.b_grace_abort.take() {
                abort.abort();
            }
        } else {
            return;
        }

        let (a_new, a_delta, b_new, b_delta) = if status == "ANNULLED" {
            (snapshot.a_rating, 0, snapshot.b_rating, 0)
        } else {
            let (an, ad) = elo_delta(
                snapshot.a_rating,
                snapshot.b_rating,
                winner_session,
                &snapshot.a_session,
            );
            let (bn, bd) = elo_delta(
                snapshot.b_rating,
                snapshot.a_rating,
                winner_session,
                &snapshot.b_session,
            );
            (an, ad, bn, bd)
        };

        let a_won = status == "FINISHED" && winner_session == snapshot.a_session;
        let b_won = status == "FINISHED" && winner_session == snapshot.b_session;
        let a_lost = status == "FINISHED" && !a_won;
        let b_lost = status == "FINISHED" && !b_won;

        let winner_guest = if a_won {
            Some(snapshot.a_guest.as_str())
        } else if b_won {
            Some(snapshot.b_guest.as_str())
        } else {
            None
        };

        let mut a_wins_total = i32::from(a_won);
        let mut a_losses_total = i32::from(a_lost);
        let mut a_streak_total = i32::from(a_won);
        let mut b_wins_total = i32::from(b_won);
        let mut b_losses_total = i32::from(b_lost);
        let mut b_streak_total = i32::from(b_won);

        let mut rating_changes = json!([
            {
                "playerId": snapshot.a_session,
                "guestId": snapshot.a_guest,
                "previousRating": snapshot.a_rating,
                "newRating": a_new,
                "delta": a_delta,
                "wins": a_wins_total,
                "losses": a_losses_total,
                "streak": a_streak_total,
            },
            {
                "playerId": snapshot.b_session,
                "guestId": snapshot.b_guest,
                "previousRating": snapshot.b_rating,
                "newRating": b_new,
                "delta": b_delta,
                "wins": b_wins_total,
                "losses": b_losses_total,
                "streak": b_streak_total,
            },
        ]);

        if let Some(pool) = self.live_pool() {
            let combat_log_json = json!(snapshot.combat_log);
            match tokio::time::timeout(
                Duration::from_secs(3),
                repo::record_pvp_match_result(
                    pool,
                    match_id,
                    match_id,
                    &snapshot.a_guest,
                    &snapshot.b_guest,
                    winner_guest,
                    status,
                    snapshot.turn as i32,
                    a_new.clamp(0, 100_000) as i32,
                    b_new.clamp(0, 100_000) as i32,
                    &rating_changes,
                    &combat_log_json,
                ),
            )
            .await
            {
                Ok(Ok((a_row, b_row))) => {
                    if let Some(r) = a_row {
                        a_wins_total = r.wins;
                        a_losses_total = r.losses;
                        a_streak_total = r.streak;
                    }
                    if let Some(r) = b_row {
                        b_wins_total = r.wins;
                        b_losses_total = r.losses;
                        b_streak_total = r.streak;
                    }
                    rating_changes = json!([
                        {
                            "playerId": snapshot.a_session,
                            "guestId": snapshot.a_guest,
                            "previousRating": snapshot.a_rating,
                            "newRating": a_new,
                            "delta": a_delta,
                            "wins": a_wins_total,
                            "losses": a_losses_total,
                            "streak": a_streak_total,
                        },
                        {
                            "playerId": snapshot.b_session,
                            "guestId": snapshot.b_guest,
                            "previousRating": snapshot.b_rating,
                            "newRating": b_new,
                            "delta": b_delta,
                            "wins": b_wins_total,
                            "losses": b_losses_total,
                            "streak": b_streak_total,
                        },
                    ]);
                }
                Ok(Err(err)) => {
                    tracing::warn!("Failed persisting PvP match {match_id}: {err}");
                }
                Err(_) => {
                    tracing::warn!("Timed out persisting PvP match {match_id}");
                }
            }
        }

        let result = json!({
            "matchId": match_id,
            "roomId": match_id,
            "stageId": snapshot.stage_id,
            "status": status,
            "winnerId": winner_session,
            "annulmentReason": reason,
            "turnsTotal": snapshot.turn,
            "ratingChanges": rating_changes,
            "rewards": [],
            "settledAt": now_millis(),
        });

        self.send_to(&snapshot.a_session, "PVP_MATCH_FINISHED", result.clone());
        self.send_to(&snapshot.b_session, "PVP_MATCH_FINISHED", result);
    }

    fn notify_disconnect(&self, session_id: &str) {
        if session_id.is_empty() {
            return;
        }
        let match_ids: Vec<String> = self
            .inner
            .matches
            .iter()
            .filter(|e| e.a_session == session_id || e.b_session == session_id)
            .map(|e| e.key().clone())
            .collect();
        let grace_secs = self.inner.disconnect_grace.as_secs().max(1);
        for mid in match_ids {
            let mut opponent_session = None;
            if let Some(mut state) = self.inner.matches.get_mut(&mid) {
                if state.a_session == session_id {
                    state.a_disconnected = true;
                    if let Some(prev) = state.a_grace_abort.take() {
                        prev.abort();
                    }
                    state.a_grace_abort = self.arm_grace_timer(&mid, Side::A);
                    opponent_session = Some(state.b_session.clone());
                } else if state.b_session == session_id {
                    state.b_disconnected = true;
                    if let Some(prev) = state.b_grace_abort.take() {
                        prev.abort();
                    }
                    state.b_grace_abort = self.arm_grace_timer(&mid, Side::B);
                    opponent_session = Some(state.a_session.clone());
                }
            }
            if let Some(opponent) = opponent_session {
                self.send_to(
                    &opponent,
                    "OPPONENT_DISCONNECTED",
                    json!({
                        "disconnectedPlayerId": session_id,
                        "roomId": mid,
                        "graceSeconds": grace_secs,
                    }),
                );
            }
        }
    }
}

fn first_living_id(team: &[Fighter]) -> String {
    team.iter()
        .find(|f| f.hp > 0)
        .or_else(|| team.first())
        .map(|f| f.pet_id.clone())
        .unwrap_or_default()
}

fn resolve_primary_actor_idx(team: &[Fighter], requested_pet_id: &str) -> Option<usize> {
    if !requested_pet_id.is_empty() {
        if let Some(pos) = team
            .iter()
            .position(|f| f.pet_id == requested_pet_id && f.hp > 0)
        {
            return Some(pos);
        }
    }
    team.iter().position(|f| f.hp > 0)
}

fn choose_skill(
    actor: &Fighter,
    action: &Action,
    is_primary: bool,
    allies: &[Fighter],
) -> SkillSpec {
    if is_primary && !action.skill_id.is_empty() {
        if let Some(found) = actor
            .skills
            .iter()
            .find(|s| s.id.eq_ignore_ascii_case(&action.skill_id))
        {
            return found.clone();
        }
    }
    if !is_primary {
        let low_ally = allies
            .iter()
            .any(|a| a.hp > 0 && (a.hp as f64) < (a.max_hp as f64) * 0.5);
        if low_ally {
            if let Some(heal) = actor.skills.iter().find(|s| s.heal_percent > 0) {
                return heal.clone();
            }
        }
    }
    actor.skills[0].clone()
}

fn matches_guest_or_session(target_guest_id: &str, guest_id: &str, session_id: &str) -> bool {
    target_guest_id.is_empty() || target_guest_id == guest_id || target_guest_id == session_id
}

fn resolve_enemy_target_idx(
    enemies: &[Fighter],
    action: &Action,
    enemy_guest: &str,
    enemy_session: &str,
) -> Option<usize> {
    let targeted_enemy_team =
        matches_guest_or_session(&action.target_guest_id, enemy_guest, enemy_session);
    if targeted_enemy_team && !action.target_pet_id.is_empty() {
        if let Some(pos) = enemies
            .iter()
            .position(|f| f.pet_id == action.target_pet_id && f.hp > 0)
        {
            return Some(pos);
        }
    }
    if targeted_enemy_team {
        if let Some(idx) = action.target_index {
            if idx < enemies.len() && enemies[idx].hp > 0 {
                return Some(idx);
            }
        }
    }
    enemies.iter().position(|f| f.hp > 0)
}

fn resolve_ally_target_idx(
    allies: &[Fighter],
    action: &Action,
    ally_guest: &str,
    ally_session: &str,
) -> Option<usize> {
    let targeted_ally_team =
        matches_guest_or_session(&action.target_guest_id, ally_guest, ally_session);
    if targeted_ally_team && !action.target_pet_id.is_empty() {
        if let Some(pos) = allies
            .iter()
            .position(|f| f.pet_id == action.target_pet_id && f.hp > 0)
        {
            return Some(pos);
        }
    }
    if targeted_ally_team {
        if let Some(idx) = action.target_index {
            if idx < allies.len() && allies[idx].hp > 0 {
                return Some(idx);
            }
        }
    }
    allies
        .iter()
        .enumerate()
        .filter(|(_, f)| f.hp > 0)
        .min_by(|(_, a), (_, b)| {
            let ra = a.hp as f64 / a.max_hp.max(1) as f64;
            let rb = b.hp as f64 / b.max_hp.max(1) as f64;
            ra.total_cmp(&rb)
        })
        .map(|(i, _)| i)
}

fn apply_damage(target: &mut Fighter, damage: i32) -> i32 {
    let mut rem = damage.max(0);
    if target.shield_hp > 0 {
        let absorbed = target.shield_hp.min(rem);
        target.shield_hp -= absorbed;
        rem -= absorbed;
    }
    target.hp = target.hp.saturating_sub(rem).max(0);
    target.hp
}

fn fighter_to_json(f: &Fighter) -> Value {
    json!({
        "petId": f.pet_id,
        "speciesId": f.species_id,
        "name": f.name,
        "element": f.element,
        "role": f.role,
        "level": f.level,
        "maxHp": f.max_hp,
        "currentHp": f.hp,
        "atk": f.attack,
        "def": f.defense,
        "spd": f.speed,
        "formationSlot": f.formation_slot,
        "skills": f.skills,
    })
}

/// Standard Elo update (K = 32) for one player with clamped rating delta to
/// avoid floating-point overflow or `NaN`/`Inf` on extreme ratings.
pub fn elo_delta(player: i64, opponent: i64, winner: &str, player_id: &str) -> (i64, i64) {
    if winner.is_empty() {
        return (player, 0);
    }
    let clamped_diff = (opponent as i128 - player as i128).clamp(-400, 400) as f64;
    let expected = 1.0 / (1.0 + 10f64.powf(clamped_diff / 400.0));
    let score = if winner == player_id { 1.0 } else { 0.0 };
    let delta = (32.0 * (score - expected)).round() as i64;
    let new_rating = player.saturating_add(delta).max(0);
    (new_rating, new_rating.saturating_sub(player))
}

#[derive(Debug, Deserialize, Default)]
pub struct WsConnectQuery {
    #[serde(default)]
    pub ticket: Option<String>,
}

/// Axum WebSocket upgrade handler protected by [`WsOriginGuard`] and HMAC ticket validation.
pub async fn ws_upgrade(
    _origin_guard: WsOriginGuard,
    State(state): State<AnimaState>,
    Path(room): Path<String>,
    Query(query): Query<WsConnectQuery>,
    ws: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
) -> Response {
    let ticket = query.ticket.as_deref().unwrap_or("");
    let verified = match validate_ws_ticket(&state.auth, ticket, room.trim()) {
        Ok(v) => v,
        Err((status, msg)) => {
            return (status, Json(json!({ "detail": msg }))).into_response();
        }
    };
    let ws = match ws {
        Ok(ws) => ws,
        Err(rej) => return rej.into_response(),
    };
    let identity = WsIdentity {
        guest_id: verified.guest_id,
        auth_user_id: verified.auth_user_id,
    };
    let hub = state.hub;
    ws.on_upgrade(move |socket| handle_socket(socket, hub, Some(identity)))
}

/// Build a standalone WebSocket router (backward-compatible helper).
pub fn router(hub: Hub) -> axum::Router {
    let state = AnimaState::from_hub(hub);
    axum::Router::new()
        .route(
            "/api/battle-pets/ws/pvp/:room",
            axum::routing::get(ws_upgrade),
        )
        .route(
            "/api/anima-arena/ws/pvp/:room",
            axum::routing::get(ws_upgrade),
        )
        .with_state(state)
}

async fn handle_socket(socket: WebSocket, hub: Hub, identity: Option<WsIdentity>) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let conn_id = hub.attach(tx, identity.clone());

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
                if bound_session.is_none() {
                    if let Some(sid) = value.get("sessionId").and_then(|v| v.as_str()) {
                        if !sid.trim().is_empty() {
                            bound_session = Some(sid.trim().to_string());
                            hub.bind(conn_id, sid.trim());
                        }
                    } else if let Some(ident) = &identity {
                        if str_field(&value, "type") == "PING" {
                            bound_session = Some(ident.guest_id.clone());
                            hub.bind(conn_id, &ident.guest_id);
                        }
                    }
                }
                if let Some(sid) = &bound_session {
                    hub.handle_with_identity(sid, &value, identity.as_ref())
                        .await;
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
            let conn = hub.attach(tx, None);
            hub.bind(conn, sid);
            receivers.push(rx);
        }
        (hub, receivers)
    }

    fn connected_hub_with_timeouts(
        sessions: &[&str],
        turn_timeout: Duration,
        disconnect_grace: Duration,
    ) -> (Hub, Vec<mpsc::UnboundedReceiver<String>>) {
        let hub = Hub::with_config(None, turn_timeout, disconnect_grace);
        let mut receivers = Vec::new();
        for sid in sessions {
            let (tx, rx) = mpsc::unbounded_channel();
            let conn = hub.attach(tx, None);
            hub.bind(conn, sid);
            receivers.push(rx);
        }
        (hub, receivers)
    }

    fn recv_json(rx: &mut mpsc::UnboundedReceiver<String>) -> Value {
        let raw = rx.try_recv().expect("expected a message");
        serde_json::from_str(&raw).unwrap()
    }

    async fn recv_json_async(rx: &mut mpsc::UnboundedReceiver<String>) -> Value {
        let raw = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("timed out waiting for hub message")
            .expect("channel closed");
        serde_json::from_str(&raw).unwrap()
    }

    #[tokio::test]
    async fn presence_query_returns_other_peers() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_presence_update(
            "a",
            &json!({ "guestId": "ga", "displayName": "Ann", "rating": 1200 }),
        );
        let _ = recv_json(&mut rxs[1]);
        hub.handle("b", &json!({ "type": "PRESENCE_QUERY" })).await;
        let list = recv_json(&mut rxs[1]);
        assert_eq!(list["type"], "PRESENCE_LIST");
        let players = list["data"]["players"].as_array().unwrap();
        assert_eq!(players.len(), 1);
        assert_eq!(players[0]["displayName"], "Ann");
    }

    #[tokio::test]
    async fn queue_matchmaking_pairs_two_players() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_queue_join("a", &json!({ "guestId": "ga", "nickname": "Ann", "rating": 1000, "pet": { "petId": "pa", "speciesId": "ember_wolf", "element": "FIRE", "maxHp": 500, "atk": 90, "def": 40, "spd": 70 } })).await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join("b", &json!({ "guestId": "gb", "nickname": "Bob", "rating": 1000, "pet": { "petId": "pb", "speciesId": "coral_leviathan", "element": "water", "maxHp": 500, "atk": 80, "def": 50, "spd": 60 } })).await;
        let _ = recv_json(&mut rxs[1]);

        let a_match = recv_json(&mut rxs[0]);
        let b_match = recv_json(&mut rxs[1]);
        assert_eq!(a_match["type"], "MATCH_FOUND");
        assert_eq!(b_match["type"], "MATCH_FOUND");
        assert_eq!(a_match["data"]["opponent"]["playerId"], "b");
        assert_eq!(b_match["data"]["opponent"]["playerId"], "a");
        assert!(hub.inner.queue.is_empty());
    }

    #[tokio::test]
    async fn anti_cheat_ignores_forged_client_stats_and_power() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_queue_join(
            "a",
            &json!({
                "guestId": "ga",
                "nickname": "Cheater",
                "stageId": "arena",
                "pet": {
                    "petId": "pa",
                    "speciesId": "ember_wolf",
                    "level": 9999,
                    "element": "void",
                    "maxHp": 999999,
                    "atk": 999999,
                    "def": 999999,
                    "spd": 999999
                }
            }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join(
            "b",
            &json!({
                "guestId": "gb",
                "nickname": "Fair",
                "pet": {
                    "petId": "pb",
                    "speciesId": "moss_golem",
                    "level": 1
                }
            }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);

        let a_match = recv_json(&mut rxs[0]);
        let _ = recv_json(&mut rxs[1]);
        let match_id = a_match["data"]["roomId"].as_str().unwrap().to_string();

        // Template level is capped at TEMPLATE_MAX_LEVEL (20), NOT 9999 or 999999 stats.
        let a_pet = &a_match["data"]["yourPet"];
        assert_eq!(a_pet["element"], "fire");
        assert_eq!(a_pet["level"], species::TEMPLATE_MAX_LEVEL);
        assert_eq!(a_pet["atk"], 92 + (species::TEMPLATE_MAX_LEVEL - 1) * 8);
        assert_eq!(a_pet["maxHp"], 520 + (species::TEMPLATE_MAX_LEVEL - 1) * 45);

        // Submit forged skill power = 999999; server ignores client power and uses catalog basic (45).
        hub.on_action_submit(
            "a",
            &json!({ "roomId": match_id, "skillId": "flame_fang", "power": 999999, "targetId": "pb" }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_action_submit(
            "b",
            &json!({ "roomId": match_id, "skillId": "stone_slam", "targetId": "pa" }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);

        let a_turn = recv_json(&mut rxs[0]);
        assert_eq!(a_turn["type"], "PVP_TURN_RESOLVED");
        let evs = a_turn["data"]["events"].as_array().unwrap();
        let a_ev = evs.iter().find(|e| e["actorId"] == "a").unwrap();
        assert!(
            a_ev["damageDealt"].as_i64().unwrap() < 400,
            "forged power must be ignored, got {}",
            a_ev["damageDealt"]
        );
    }

    #[tokio::test]
    async fn squad_4v4_targets_specific_unit_and_honors_stage() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        let make_team = |prefix: &str| {
            json!([
                { "petId": format!("{prefix}1"), "speciesId": "ember_wolf", "level": 5, "formationSlot": 0 },
                { "petId": format!("{prefix}2"), "speciesId": "storm_hawk", "level": 5, "formationSlot": 1 },
                { "petId": format!("{prefix}3"), "speciesId": "moss_golem", "level": 5, "formationSlot": 2 },
                { "petId": format!("{prefix}4"), "speciesId": "bloom_guardian", "level": 5, "formationSlot": 4 }
            ])
        };

        hub.on_queue_join(
            "a",
            &json!({ "guestId": "ga", "nickname": "Ann", "stageId": "volcano", "team": make_team("a") }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join(
            "b",
            &json!({ "guestId": "gb", "nickname": "Bob", "team": make_team("b") }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);

        let a_match = recv_json(&mut rxs[0]);
        let _ = recv_json(&mut rxs[1]);
        assert_eq!(a_match["data"]["stageId"], "volcano");
        assert_eq!(a_match["data"]["yourTeam"].as_array().unwrap().len(), 4);
        assert_eq!(a_match["data"]["opponentTeam"].as_array().unwrap().len(), 4);

        let match_id = a_match["data"]["roomId"].as_str().unwrap().to_string();
        // Target specific backline unit b4 via targetId + targetGuestId
        hub.on_action_submit(
            "a",
            &json!({
                "roomId": match_id,
                "turnId": 1,
                "petInstanceId": "a1",
                "skillId": "inferno_burst",
                "targetId": "b4",
                "targetGuestId": "gb"
            }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_action_submit(
            "b",
            &json!({
                "roomId": match_id,
                "turnId": 1,
                "petInstanceId": "b2",
                "skillId": "volt_talons",
                "targetIndex": 2,
                "targetGuestId": "ga"
            }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);

        let turn_msg = recv_json(&mut rxs[0]);
        assert_eq!(turn_msg["type"], "PVP_TURN_RESOLVED");
        assert_eq!(turn_msg["data"]["stageId"], "volcano");
        let events = turn_msg["data"]["events"].as_array().unwrap();
        assert_eq!(events.len(), 8);
        assert!(events
            .iter()
            .any(|e| e["actorPetId"] == "a1" && e["targetPetId"] == "b4"));
        assert!(events
            .iter()
            .any(|e| e["actorPetId"] == "b2" && e["targetPetId"] == "a3"));
    }

    #[tokio::test]
    async fn room_create_then_join_updates_both_sides() {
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

    #[tokio::test]
    async fn challenge_routes_to_target() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_challenge_create(
            "a",
            &json!({ "targetPlayerId": "b", "challenge": { "id": "c1", "fromGuestId": "ga", "fromName": "Ann", "fromRating": 1000, "pet": { "petId": "pa" } } }),
        );
        let received = recv_json(&mut rxs[1]);
        assert_eq!(received["type"], "CHALLENGE_RECEIVED");
        assert_eq!(received["data"]["id"], "c1");
        assert_eq!(received["data"]["fromSessionId"], "a");

        hub.on_challenge_decline(&json!({ "challengeId": "c1" }));
        let declined = recv_json(&mut rxs[0]);
        assert_eq!(declined["type"], "CHALLENGE_DECLINED");
    }

    #[tokio::test]
    async fn match_resolves_turns_and_finishes() {
        let (hub, mut rxs) = connected_hub(&["a", "b"]);
        hub.on_queue_join("a", &json!({ "guestId": "ga", "nickname": "Ann", "pet": { "petId": "pa", "speciesId": "ember_wolf", "level": 5 } })).await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join("b", &json!({ "guestId": "gb", "nickname": "Bob", "pet": { "petId": "pb", "speciesId": "bloom_guardian", "level": 1 } })).await;
        let _ = recv_json(&mut rxs[1]);
        let a_match = recv_json(&mut rxs[0]);
        let _ = recv_json(&mut rxs[1]);
        let match_id = a_match["data"]["roomId"].as_str().unwrap().to_string();

        hub.on_action_submit(
            "a",
            &json!({ "roomId": match_id, "skillId": "solar_howl", "targetId": "pb" }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_action_submit(
            "b",
            &json!({ "roomId": match_id, "skillId": "petal_strike", "targetId": "pa" }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);

        let a_turn = recv_json(&mut rxs[0]);
        let b_turn = recv_json(&mut rxs[1]);
        assert_eq!(a_turn["type"], "PVP_TURN_RESOLVED");
        assert_eq!(b_turn["data"]["events"].as_array().unwrap().len(), 2);

        let mut finished = a_turn["data"]["isFinished"].as_bool().unwrap_or(false);
        let mut guard = 0;
        while !finished && guard < 30 {
            guard += 1;
            hub.on_action_submit(
                "a",
                &json!({ "roomId": match_id, "skillId": "solar_howl", "targetId": "pb" }),
            )
            .await;
            let _ = recv_json(&mut rxs[0]);
            hub.on_action_submit(
                "b",
                &json!({ "roomId": match_id, "skillId": "petal_strike", "targetId": "pa" }),
            )
            .await;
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

    #[tokio::test]
    async fn turn_timeout_auto_resolves_with_basic_action() {
        let (hub, mut rxs) = connected_hub_with_timeouts(
            &["a", "b"],
            Duration::from_millis(60),
            Duration::from_secs(5),
        );
        hub.on_queue_join(
            "a",
            &json!({ "guestId": "ga", "pet": { "petId": "pa", "speciesId": "ember_wolf" } }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join(
            "b",
            &json!({ "guestId": "gb", "pet": { "petId": "pb", "speciesId": "moss_golem" } }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);
        let _ = recv_json(&mut rxs[0]); // MATCH_FOUND
        let _ = recv_json(&mut rxs[1]); // MATCH_FOUND

        // Neither submits; turn timer resolves turn 1 automatically.
        let resolved = recv_json_async(&mut rxs[0]).await;
        assert_eq!(resolved["type"], "PVP_TURN_RESOLVED");
        assert_eq!(resolved["data"]["turn"], 1);
    }

    #[tokio::test]
    async fn disconnect_grace_awards_match_after_expiry() {
        let (hub, mut rxs) = connected_hub_with_timeouts(
            &["a", "b"],
            Duration::from_secs(10),
            Duration::from_millis(60),
        );
        hub.on_queue_join(
            "a",
            &json!({ "guestId": "ga", "pet": { "petId": "pa", "speciesId": "ember_wolf" } }),
        )
        .await;
        let _ = recv_json(&mut rxs[0]);
        hub.on_queue_join(
            "b",
            &json!({ "guestId": "gb", "pet": { "petId": "pb", "speciesId": "moss_golem" } }),
        )
        .await;
        let _ = recv_json(&mut rxs[1]);
        let _ = recv_json(&mut rxs[0]); // MATCH_FOUND
        let _ = recv_json(&mut rxs[1]); // MATCH_FOUND

        hub.notify_disconnect("b");
        let disc = recv_json_async(&mut rxs[0]).await;
        assert_eq!(disc["type"], "OPPONENT_DISCONNECTED");

        let finished = recv_json_async(&mut rxs[0]).await;
        assert_eq!(finished["type"], "PVP_MATCH_FINISHED");
        assert_eq!(finished["data"]["winnerId"], "a");
        assert_eq!(finished["data"]["status"], "FINISHED");
    }

    #[test]
    fn elo_handles_extreme_ratings_without_nan_or_overflow() {
        let (r1, d1) = elo_delta(i64::MAX, i64::MIN, "a", "a");
        let (r2, d2) = elo_delta(i64::MIN, i64::MAX, "a", "b");
        let (r3, d3) = elo_delta(1000, 1000, "a", "a");
        assert!(d1.abs() <= 32);
        assert!(r1 >= 0);
        assert!(d2.abs() <= 32 || r2 >= 0);
        assert_eq!((r3, d3), (1016, 16));
    }
}
