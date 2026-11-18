pub mod cors;
pub mod server;

pub use core_auth::LoginRateLimiter;
pub use server::{build_bm_router, build_bm_state, spawn_background_tasks, AppState};

use bm_protocol::*;
use bm_sim::Vector3;
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use parking_lot::RwLock;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::broadcast;
use uuid::Uuid;

pub type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub room_code: String,
    pub player_id: String,
    pub exp: usize,
    pub iat: usize,
    pub is_guest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomConfig {
    pub mode: BMGameMode,
    pub map_id: BMMapId,
    pub max_players: u8,
    pub max_rounds: u32,
    pub win_target: u32,
    pub round_duration_seconds: f32,
    pub is_private: bool,
    pub password: Option<String>,
}

impl Default for RoomConfig {
    fn default() -> Self {
        Self {
            mode: BMGameMode::PlushieKnockout,
            map_id: BMMapId::SteamingDimsumTable,
            max_players: 8,
            max_rounds: 3,
            win_target: 2,
            round_duration_seconds: 120.0,
            is_private: false,
            password: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerInfo {
    pub id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub is_host: bool,
    pub is_ready: bool,
    pub is_guest: bool,
    pub connected: bool,
    pub joined_at: DateTime<Utc>,
    #[serde(skip)]
    pub last_activity: Instant,
}

pub struct Room {
    pub room_id: Uuid,
    pub code: String,
    pub config: RoomConfig,
    pub host_id: Option<Uuid>,
    pub players: HashMap<Uuid, PlayerInfo>,
    pub state: RoomState,
    pub created_at: DateTime<Utc>,
    pub last_activity: Instant,
    pub simulation: Option<crate::simulation::RoomSimulation>,
    pub broadcast_tx: broadcast::Sender<String>,
    pub countdown_deadline: Option<DateTime<Utc>>,
    pub host_left_at: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoomState {
    #[default]
    Waiting,
    Countdown,
    InProgress,
    RoundEnd,
    Finished,
}

impl std::fmt::Display for RoomState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            RoomState::Waiting => "lobby",
            RoomState::Countdown => "starting",
            RoomState::InProgress => "in_progress",
            RoomState::RoundEnd => "round_end",
            RoomState::Finished => "finished",
        };
        write!(f, "{}", s)
    }
}

#[derive(Debug, Error)]
pub enum RoomError {
    #[error("Room not found: {0}")]
    NotFound(String),
    #[error("Room full: {0}")]
    Full(String),
    #[error("Invalid password")]
    InvalidPassword,
    #[error("Player not in room: {0}")]
    PlayerNotInRoom(Uuid),
    #[error("Already in room")]
    AlreadyInRoom,
    #[error("Not host")]
    NotHost,
    #[error("Game already started")]
    GameAlreadyStarted,
    #[error("Invalid state transition")]
    InvalidStateTransition,
}

pub type RoomResult<T> = std::result::Result<T, RoomError>;

pub struct RoomManager {
    pub rooms: DashMap<String, Arc<RwLock<Room>>>,
    pub player_rooms: DashMap<Uuid, String>,
    config: RoomManagerConfig,
    cleanup_interval: Duration,
    stale_room_ttl: Duration,
}

impl Clone for RoomManager {
    fn clone(&self) -> Self {
        Self {
            rooms: self.rooms.clone(),
            player_rooms: self.player_rooms.clone(),
            config: self.config.clone(),
            cleanup_interval: self.cleanup_interval,
            stale_room_ttl: self.stale_room_ttl,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RoomManagerConfig {
    pub default_max_players: u8,
    pub default_max_rounds: u32,
    pub default_round_duration: f32,
    pub cleanup_interval_seconds: u64,
    pub stale_room_ttl_seconds: u64,
    pub host_migration_grace_seconds: u64,
}

impl Default for RoomManagerConfig {
    fn default() -> Self {
        Self {
            default_max_players: 8,
            default_max_rounds: 3,
            default_round_duration: 120.0,
            cleanup_interval_seconds: 60,
            stale_room_ttl_seconds: 300,
            host_migration_grace_seconds: 15,
        }
    }
}

impl RoomManager {
    pub fn new(config: RoomManagerConfig) -> Self {
        Self {
            rooms: DashMap::new(),
            player_rooms: DashMap::new(),
            config,
            cleanup_interval: Duration::from_secs(60),
            stale_room_ttl: Duration::from_secs(300),
        }
    }

    pub fn generate_room_code(&self) -> String {
        const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..6)
            .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
            .collect()
    }

    pub fn create_room(
        &self,
        host_id: Uuid,
        host_name: String,
        plushie_type: String,
        config: Option<RoomConfig>,
        is_guest: bool,
    ) -> RoomResult<(String, Uuid)> {
        if self.player_rooms.contains_key(&host_id) {
            return Err(RoomError::AlreadyInRoom);
        }

        let room_code = self.generate_room_code();
        let room_config = config.unwrap_or_default();
        let (broadcast_tx, _) = broadcast::channel::<String>(256);

        let mut room = Room {
            room_id: Uuid::new_v4(),
            code: room_code.clone(),
            config: room_config,
            host_id: Some(host_id),
            players: HashMap::new(),
            state: RoomState::Waiting,
            created_at: Utc::now(),
            last_activity: Instant::now(),
            simulation: None,
            broadcast_tx,
            countdown_deadline: None,
            host_left_at: None,
        };

        let player = PlayerInfo {
            id: host_id,
            name: host_name,
            plushie_type,
            is_host: true,
            is_ready: true,
            is_guest,
            connected: true,
            joined_at: Utc::now(),
            last_activity: Instant::now(),
        };

        room.players.insert(host_id, player);
        self.rooms
            .insert(room_code.clone(), Arc::new(RwLock::new(room)));
        self.player_rooms.insert(host_id, room_code.clone());

        Ok((room_code, host_id))
    }

    pub fn join_room(
        &self,
        room_code: &str,
        player_id: Uuid,
        player_name: String,
        plushie_type: String,
        password: Option<String>,
        is_guest: bool,
    ) -> RoomResult<()> {
        if self.player_rooms.contains_key(&player_id) {
            return Err(RoomError::AlreadyInRoom);
        }

        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();

        if room.players.len() >= room.config.max_players as usize {
            return Err(RoomError::Full(room_code.to_string()));
        }

        if room.config.is_private && room.config.password != password {
            return Err(RoomError::InvalidPassword);
        }

        let is_host = room.host_id.is_none();
        let player = PlayerInfo {
            id: player_id,
            name: player_name,
            plushie_type,
            is_host,
            is_ready: false,
            is_guest,
            connected: true,
            joined_at: Utc::now(),
            last_activity: Instant::now(),
        };

        if is_host {
            room.host_id = Some(player_id);
        }

        room.players.insert(player_id, player);
        room.last_activity = Instant::now();
        self.player_rooms.insert(player_id, room_code.to_string());

        Ok(())
    }

    pub fn leave_room(&self, player_id: Uuid) -> RoomResult<String> {
        let room_code = self
            .player_rooms
            .remove(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?
            .1;

        let room_entry = self
            .rooms
            .get(&room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        let was_host = room.host_id == Some(player_id);
        room.players.remove(&player_id);
        room.last_activity = Instant::now();

        if was_host {
            if room.players.is_empty() {
                room.host_id = None;
                room.host_left_at = None;
            } else {
                room.host_id = None;
                room.host_left_at = Some(Instant::now());
            }
        }

        let should_remove_room =
            room.players.is_empty() && room.host_id.is_none() && room.host_left_at.is_none();
        drop(room);
        drop(room_entry);

        if should_remove_room {
            self.rooms.remove(&room_code);
        }

        Ok(room_code)
    }

    pub fn set_ready(&self, player_id: Uuid, ready: bool) -> RoomResult<()> {
        let room_code = self
            .player_rooms
            .get(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?
            .value()
            .clone();
        let room_entry = self
            .rooms
            .get(&room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        if let Some(player) = room.players.get_mut(&player_id) {
            player.is_ready = ready;
            player.last_activity = Instant::now();
            room.last_activity = Instant::now();
        }

        Ok(())
    }

    pub fn start_game(&self, player_id: Uuid) -> RoomResult<()> {
        let room_code = self
            .player_rooms
            .get(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?
            .value()
            .clone();
        let room_entry = self
            .rooms
            .get(&room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        if room.host_id != Some(player_id) {
            return Err(RoomError::NotHost);
        }

        if room.state != RoomState::Waiting {
            return Err(RoomError::GameAlreadyStarted);
        }

        let all_ready = room.players.values().all(|p| p.is_host || p.is_ready);
        if !all_ready && room.players.len() > 1 {
            return Err(RoomError::InvalidStateTransition);
        }

        room.state = RoomState::Countdown;
        room.last_activity = Instant::now();
        room.countdown_deadline = Some(Utc::now() + chrono::Duration::seconds(3));

        let mut sim = crate::simulation::RoomSimulation::new(
            room.config.mode,
            room.config.map_id,
            room.config.max_rounds,
            room.config.win_target,
            room.config.round_duration_seconds,
            rand::random(),
        );

        for (player_id, player) in &room.players {
            sim.add_player(
                *player_id,
                player.name.clone(),
                player.plushie_type.clone(),
                player.is_host,
                Vector3::new(0.0, 1.0, 0.0),
            )?;
        }

        sim.start_match()?;

        room.simulation = Some(sim);

        Ok(())
    }

    pub fn cancel_start(&self, player_id: Uuid) -> RoomResult<()> {
        let room_code = self
            .player_rooms
            .get(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?
            .value()
            .clone();
        let room_entry = self
            .rooms
            .get(&room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        if room.host_id != Some(player_id) {
            return Err(RoomError::NotHost);
        }

        if room.state != RoomState::Countdown {
            return Err(RoomError::InvalidStateTransition);
        }

        room.state = RoomState::Waiting;
        room.countdown_deadline = None;
        room.last_activity = Instant::now();

        Ok(())
    }

    /// Quick Rematch: host restarts a finished match in place.
    pub fn rematch(&self, player_id: Uuid) -> RoomResult<()> {
        let room_code = self
            .player_rooms
            .get(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?
            .value()
            .clone();
        let room_entry = self
            .rooms
            .get(&room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        if room.host_id != Some(player_id) {
            return Err(RoomError::NotHost);
        }
        if room.state != RoomState::Finished {
            return Err(RoomError::InvalidStateTransition);
        }

        let sim = room
            .simulation
            .as_mut()
            .ok_or(RoomError::InvalidStateTransition)?;
        sim.restart_match()?;

        room.state = RoomState::Countdown;
        room.countdown_deadline = Some(Utc::now() + chrono::Duration::seconds(3));
        room.last_activity = Instant::now();

        Ok(())
    }

    pub fn reconnect_member(&self, room_code: &str, player_id: Uuid) -> RoomResult<()> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();

        let player = room
            .players
            .get_mut(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?;
        player.connected = true;
        room.last_activity = Instant::now();
        self.player_rooms.insert(player_id, room_code.to_string());

        if room.host_id.is_none() && room.host_left_at.is_some() {
            let grace = Duration::from_secs(self.config.host_migration_grace_seconds);
            if let Some(left_at) = room.host_left_at {
                if left_at.elapsed() <= grace {
                    room.host_id = Some(player_id);
                    room.host_left_at = None;
                    if let Some(p) = room.players.get_mut(&player_id) {
                        p.is_host = true;
                    }
                }
            }
        }

        Ok(())
    }

    pub fn try_migrate_host(&self, room_code: &str) -> RoomResult<()> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();

        if room.host_id.is_some() {
            return Ok(());
        }

        let grace = Duration::from_secs(self.config.host_migration_grace_seconds);
        if let Some(left_at) = room.host_left_at {
            if left_at.elapsed() < grace && !grace.is_zero() {
                return Ok(());
            }
        }

        if let Some((&new_host_id, _)) = room.players.iter().next() {
            room.host_id = Some(new_host_id);
            room.host_left_at = None;
            if let Some(new_host) = room.players.get_mut(&new_host_id) {
                new_host.is_host = true;
            }
        } else {
            room.host_id = None;
            room.host_left_at = None;
        }

        Ok(())
    }

    pub fn mark_disconnected(&self, room_code: &str, player_id: Uuid) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let mut room = room_arc.write();
            if let Some(player) = room.players.get_mut(&player_id) {
                player.connected = false;
                room.last_activity = Instant::now();
            }
        }
    }

    pub fn get_room_info(
        &self,
        room_code: &str,
        player_id: Option<Uuid>,
    ) -> RoomResult<serde_json::Value> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let room = room_entry.read();

        let players: Vec<serde_json::Value> = room
            .players
            .values()
            .map(|p| {
                serde_json::json!({
                    "player_id": p.id.to_string(),
                    "display_name": p.name,
                    "is_host": p.is_host,
                    "ready": p.is_ready,
                    "connected": p.connected,
                })
            })
            .collect();

        let you_are_member = player_id
            .map(|pid| room.players.contains_key(&pid))
            .unwrap_or(false);

        let countdown_deadline_s = room
            .countdown_deadline
            .map(|d| (d - Utc::now()).num_milliseconds().max(0) as f64 / 1000.0);

        Ok(serde_json::json!({
            "room_code": room.code,
            "room_id": room.room_id.to_string(),
            "host_player_id": room.host_id.map(|h| h.to_string()),
            "status": room.state,
            "player_count": room.players.len(),
            "max_players": room.config.max_players,
            "players": players,
            "you_are_member": you_are_member,
            "countdown_deadline_s": countdown_deadline_s,
        }))
    }

    pub fn get_match_status(&self, room_code: &str) -> RoomResult<serde_json::Value> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let room = room_entry.read();

        let (engine_state, round_number, players_data) = if let Some(ref sim) = room.simulation {
            let snap = sim.get_snapshot(&room.code);
            let state = match snap.phase {
                bm_protocol::BMPhase::Lobby => "LOBBY",
                bm_protocol::BMPhase::Countdown => "COUNTDOWN",
                bm_protocol::BMPhase::Scramble => "PLAYING",
                bm_protocol::BMPhase::RoundEnd => "ROUND_END",
                bm_protocol::BMPhase::MatchEnd => "FINISHED",
            };
            let players: Vec<serde_json::Value> = snap
                .players
                .iter()
                .map(|p| {
                    serde_json::json!({
                        "player_id": p.id.to_string(),
                        "display_name": p.name,
                        "score": p.score,
                        "state": format!("{:?}", p.state),
                        "stamina": p.stamina,
                    })
                })
                .collect();
            (state.to_string(), snap.round_number, players)
        } else {
            let players: Vec<serde_json::Value> = room
                .players
                .values()
                .map(|p| {
                    serde_json::json!({
                        "player_id": p.id.to_string(),
                        "display_name": p.name,
                        "score": 0,
                        "state": "IDLE",
                        "stamina": 100.0,
                    })
                })
                .collect();
            ("LOBBY".to_string(), 0, players)
        };

        Ok(serde_json::json!({
            "room_code": room.code,
            "room_id": room.room_id.to_string(),
            "status": room.state,
            "state": engine_state,
            "round_number": round_number,
            "max_rounds": room.config.max_rounds,
            "player_count": room.players.len(),
            "max_players": room.config.max_players,
            "host_player_id": room.host_id.map(|h| h.to_string()),
            "countdown_deadline_s": room.countdown_deadline
                .map(|d| (d - Utc::now()).num_milliseconds().max(0) as f64 / 1000.0),
            "players": players_data,
        }))
    }

    pub fn get_room(&self, room_code: &str) -> Option<Arc<RwLock<Room>>> {
        self.rooms.get(room_code).map(|r| r.clone())
    }

    pub fn get_player_room(&self, player_id: Uuid) -> Option<String> {
        self.player_rooms.get(&player_id).map(|r| r.value().clone())
    }

    pub fn subscribe_room(&self, room_code: &str) -> Option<broadcast::Receiver<String>> {
        self.rooms
            .get(room_code)
            .map(|r| r.read().broadcast_tx.subscribe())
    }

    pub fn broadcast_to_room(&self, room_code: &str, message: String) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let _ = room_arc.read().broadcast_tx.send(message);
        }
    }

    pub fn broadcast_server_message(&self, room_code: &str, msg: &ServerMessage) {
        if let Ok(json) = serde_json::to_string(msg) {
            self.broadcast_to_room(room_code, json);
        }
    }

    pub fn cleanup_stale_rooms(&self) {
        let now = Instant::now();
        let Some(stale_cutoff) = now.checked_sub(self.stale_room_ttl) else {
            return;
        };

        let stale_rooms: Vec<String> = self
            .rooms
            .iter()
            .filter(|entry| {
                let room = entry.value().read();
                room.last_activity < stale_cutoff && !room.players.values().any(|p| p.connected)
            })
            .map(|entry| entry.key().clone())
            .collect();

        for room_code in &stale_rooms {
            if let Some(entry) = self.rooms.get(room_code) {
                let room = entry.read();
                for player_id in room.players.keys() {
                    self.player_rooms.remove(player_id);
                }
            }
        }
        for room_code in stale_rooms {
            self.rooms.remove(&room_code);
            tracing::info!("Cleaned up stale room: {}", room_code);
        }
    }

    pub fn list_rooms(&self) -> Vec<String> {
        self.rooms.iter().map(|entry| entry.key().clone()).collect()
    }

    pub fn broadcast_room_state(&self, room_code: &str) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let room = room_arc.read();
            let players: Vec<serde_json::Value> = room
                .players
                .values()
                .map(|p| {
                    serde_json::json!({
                        "id": p.id,
                        "name": p.name,
                        "plushie_type": p.plushie_type,
                        "is_host": p.is_host,
                        "is_ready": p.is_ready,
                        "is_guest": p.is_guest,
                    })
                })
                .collect();

            let payload = serde_json::json!({
                "room_code": room.code,
                "state": room.state,
                "players": players,
                "host_id": room.host_id,
            });

            let msg = ServerMessage {
                message_type: ServerMessageType::RoomState,
                payload,
            };
            drop(room);
            self.broadcast_server_message(room_code, &msg);
        }
    }

    pub fn start_cleanup_task(&self) -> tokio::task::JoinHandle<()> {
        let rooms = self.rooms.clone();
        let player_rooms = self.player_rooms.clone();
        let stale_room_ttl = self.stale_room_ttl;
        let interval = self.cleanup_interval;

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(interval);
            loop {
                interval.tick().await;
                let now = Instant::now();
                let stale_cutoff = now - stale_room_ttl;

                let stale_rooms: Vec<String> = rooms
                    .iter()
                    .filter(|entry| entry.value().read().last_activity < stale_cutoff)
                    .map(|entry| entry.key().clone())
                    .collect();

                for room_code in stale_rooms {
                    if let Some((_, room)) = rooms.remove(&room_code) {
                        for player_id in room.read().players.keys() {
                            player_rooms.remove(player_id);
                        }
                        tracing::info!("Cleaned up stale room: {}", room_code);
                    }
                }
            }
        })
    }
}

pub fn create_jwt_token(
    player_id: Uuid,
    room_code: &str,
    is_guest: bool,
    secret: &[u8],
    expiry_hours: u64,
) -> std::result::Result<String, jsonwebtoken::errors::Error> {
    let now = Utc::now();
    let exp = now + chrono::Duration::hours(expiry_hours as i64);

    let claims = Claims {
        sub: player_id.to_string(),
        room_code: room_code.to_string(),
        player_id: player_id.to_string(),
        exp: exp.timestamp() as usize,
        iat: now.timestamp() as usize,
        is_guest,
    };

    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret),
    )
}

pub fn validate_jwt_token(
    token: &str,
    secret: &[u8],
) -> std::result::Result<Claims, jsonwebtoken::errors::Error> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;

    let token_data = decode::<Claims>(token, &DecodingKey::from_secret(secret), &validation)?;
    Ok(token_data.claims)
}

pub fn create_guest_ticket(player_id: Uuid, room_code: &str, secret: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC can take key of any size");
    let payload = format!("{}:{}:{}", player_id, room_code, Utc::now().timestamp());
    mac.update(payload.as_bytes());
    let result = mac.finalize();
    let code = hex::encode(result.into_bytes());
    format!("{}:{}", payload, code)
}

pub fn validate_guest_ticket(ticket: &str, secret: &[u8]) -> Option<(Uuid, String)> {
    let parts: Vec<&str> = ticket.split(':').collect();
    if parts.len() != 4 {
        return None;
    }

    let player_id_str = parts[0];
    let room_code = parts[1];
    let timestamp_str = parts[2];
    let provided_code = parts[3];

    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    let payload = format!("{}:{}:{}", player_id_str, room_code, timestamp_str);
    mac.update(payload.as_bytes());
    let result = mac.finalize();
    let expected_code = hex::encode(result.into_bytes());

    if !core_auth::constant_time_eq(expected_code.as_bytes(), provided_code.as_bytes()) {
        return None;
    }

    let timestamp: i64 = timestamp_str.parse().ok()?;
    let now = Utc::now().timestamp();
    if now - timestamp > 3600 {
        return None;
    }

    let player_id = Uuid::parse_str(player_id_str).ok()?;
    Some((player_id, room_code.to_string()))
}

mod simulation {
    use super::*;
    use bm_protocol::{BMGameMode, BMMapId, ClientInput};
    use bm_sim::BMWorld;
    use std::collections::VecDeque;

    pub struct RoomSimulation {
        pub world: BMWorld,
        pub pending_inputs: VecDeque<ClientInput>,
        pub last_snapshot_tick: u32,
        pub mode: BMGameMode,
        pub map_id: BMMapId,
        pub max_rounds: u32,
        pub win_target: u32,
    }

    impl RoomSimulation {
        pub fn new(
            mode: BMGameMode,
            map_id: BMMapId,
            max_rounds: u32,
            win_target: u32,
            round_duration: f32,
            seed: u64,
        ) -> Self {
            let mut world = BMWorld::new(map_id, max_rounds, round_duration, seed);
            world.set_win_target(win_target);
            Self {
                world,
                pending_inputs: VecDeque::new(),
                last_snapshot_tick: 0,
                mode,
                map_id,
                max_rounds,
                win_target,
            }
        }

        pub fn add_player(
            &mut self,
            player_id: Uuid,
            name: String,
            plushie_type: String,
            is_host: bool,
            position: Vector3<f32>,
        ) -> RoomResult<()> {
            self.world
                .add_player(player_id, name, plushie_type, is_host, position)
                .map_err(|_| RoomError::InvalidStateTransition)
        }

        pub fn start_match(&mut self) -> RoomResult<()> {
            self.world
                .start_match()
                .map_err(|_| RoomError::InvalidStateTransition)
        }

        pub fn queue_input(&mut self, input: ClientInput) {
            self.pending_inputs.push_back(input);
        }

        pub fn tick(&mut self) -> RoomResult<()> {
            let inputs: Vec<ClientInput> = self.pending_inputs.drain(..).collect();
            self.world
                .step(inputs)
                .map_err(|_| RoomError::InvalidStateTransition)?;
            Ok(())
        }

        pub fn get_snapshot(&self, room_code: &str) -> bm_protocol::RoomSnapshot {
            let sim_snapshot = self.world.snapshot();
            bm_protocol::RoomSnapshot {
                room_code: room_code.to_string(),
                mode: self.mode,
                map_id: self.map_id,
                phase: sim_snapshot.phase,
                tick: sim_snapshot.tick,
                round_number: sim_snapshot.round_number,
                max_rounds: self.max_rounds,
                win_target: self.win_target,
                round_time_remaining: sim_snapshot.round_time_remaining,
                players: sim_snapshot.players.into_values().collect(),
                hazards: sim_snapshot.hazards,
                ground_items: sim_snapshot.ground_items,
                ghosts: sim_snapshot.ghosts,
                podium: sim_snapshot.podium,
                winner_id: sim_snapshot.winner_id,
            }
        }

        pub fn restart_match(&mut self) -> RoomResult<()> {
            self.world
                .restart_match()
                .map_err(|_| RoomError::InvalidStateTransition)
        }

        pub fn get_world(&self) -> &BMWorld {
            &self.world
        }

        pub fn get_world_mut(&mut self) -> &mut BMWorld {
            &mut self.world
        }
    }
}
