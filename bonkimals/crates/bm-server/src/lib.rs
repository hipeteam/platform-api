use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use parking_lot::RwLock;
use dashmap::DashMap;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use jsonwebtoken::{encode, decode, Header, EncodingKey, DecodingKey, Validation, Algorithm};
use bm_protocol::*;
use thiserror::Error;
use rand::Rng;
use bm_sim::Vector3;
use hex;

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
    pub joined_at: DateTime<Utc>,
    #[serde(skip)]
    pub last_activity: Instant,
}

pub struct Room {
    pub code: String,
    pub config: RoomConfig,
    pub host_id: Option<Uuid>,
    pub players: HashMap<Uuid, PlayerInfo>,
    pub state: RoomState,
    pub created_at: DateTime<Utc>,
    pub last_activity: Instant,
    pub simulation: Option<crate::simulation::RoomSimulation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomState {
    Waiting,
    Countdown,
    InProgress,
    RoundEnd,
    Finished,
}

impl Default for RoomState {
    fn default() -> Self {
        RoomState::Waiting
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
        (0..6).map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char).collect()
    }

    pub fn create_room(&self, host_id: Uuid, host_name: String, plushie_type: String, config: Option<RoomConfig>, is_guest: bool) -> RoomResult<(String, Uuid)> {
        if self.player_rooms.contains_key(&host_id) {
            return Err(RoomError::AlreadyInRoom);
        }

        let room_code = self.generate_room_code();
        let room_config = config.unwrap_or_default();

        let mut room = Room {
            code: room_code.clone(),
            config: room_config,
            host_id: Some(host_id),
            players: HashMap::new(),
            state: RoomState::Waiting,
            created_at: Utc::now(),
            last_activity: Instant::now(),
            simulation: None,
        };

        let player = PlayerInfo {
            id: host_id,
            name: host_name,
            plushie_type,
            is_host: true,
            is_ready: false,
            is_guest,
            joined_at: Utc::now(),
            last_activity: Instant::now(),
        };

        room.players.insert(host_id, player);
        self.rooms.insert(room_code.clone(), Arc::new(RwLock::new(room)));
        self.player_rooms.insert(host_id, room_code.clone());

        Ok((room_code, host_id))
    }

    pub fn join_room(&self, room_code: &str, player_id: Uuid, player_name: String, plushie_type: String, password: Option<String>, is_guest: bool) -> RoomResult<()> {
        if self.player_rooms.contains_key(&player_id) {
            return Err(RoomError::AlreadyInRoom);
        }

        let room_entry = self.rooms.get(room_code).ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();

        if room.players.len() >= room.config.max_players as usize {
            return Err(RoomError::Full(room_code.to_string()));
        }

        if room.config.is_private {
            if room.config.password != password {
                return Err(RoomError::InvalidPassword);
            }
        }

        let is_host = room.host_id.is_none();
        let player = PlayerInfo {
            id: player_id,
            name: player_name,
            plushie_type,
            is_host,
            is_ready: false,
            is_guest,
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
        let room_code = self.player_rooms.remove(&player_id).ok_or(RoomError::PlayerNotInRoom(player_id))?.1;

        let room_entry = self.rooms.get(&room_code).ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        let was_host = room.host_id == Some(player_id);
        room.players.remove(&player_id);
        room.last_activity = Instant::now();

        if was_host {
            if let Some((&new_host_id, _)) = room.players.iter().next() {
                room.host_id = Some(new_host_id);
                if let Some(new_host) = room.players.get_mut(&new_host_id) {
                    new_host.is_host = true;
                }
            } else {
                room.host_id = None;
            }
        }

        if room.players.is_empty() {
            drop(room);
            self.rooms.remove(&room_code);
        }

        Ok(room_code)
    }

    pub fn set_ready(&self, player_id: Uuid, ready: bool) -> RoomResult<()> {
        let room_code = self.player_rooms.get(&player_id).ok_or(RoomError::PlayerNotInRoom(player_id))?.value().clone();
        let room_entry = self.rooms.get(&room_code).ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        if let Some(player) = room.players.get_mut(&player_id) {
            player.is_ready = ready;
            player.last_activity = Instant::now();
            room.last_activity = Instant::now();
        }

        Ok(())
    }

    pub fn start_game(&self, player_id: Uuid) -> RoomResult<()> {
        let room_code = self.player_rooms.get(&player_id).ok_or(RoomError::PlayerNotInRoom(player_id))?.value().clone();
        let room_entry = self.rooms.get(&room_code).ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        let mut room = room_entry.write();

        if room.host_id != Some(player_id) {
            return Err(RoomError::NotHost);
        }

        if room.state != RoomState::Waiting {
            return Err(RoomError::GameAlreadyStarted);
        }

        let all_ready = room.players.values().all(|p| p.is_ready);
        if !all_ready && room.players.len() > 1 {
            return Err(RoomError::InvalidStateTransition);
        }

        room.state = RoomState::Countdown;
        room.last_activity = Instant::now();

        let mut sim = crate::simulation::RoomSimulation::new(
            room.config.map_id,
            room.config.max_rounds,
            room.config.round_duration_seconds,
            rand::random(),
        );

        for (player_id, player) in &room.players {
            sim.add_player(*player_id, player.name.clone(), player.plushie_type.clone(), player.is_host, Vector3::new(0.0, 1.0, 0.0))?;
        }

        room.simulation = Some(sim);

        Ok(())
    }

    pub fn get_room(&self, room_code: &str) -> Option<Arc<RwLock<Room>>> {
        self.rooms.get(room_code).map(|r| r.clone())
    }

    pub fn get_player_room(&self, player_id: Uuid) -> Option<String> {
        self.player_rooms.get(&player_id).map(|r| r.value().clone())
    }

    pub fn cleanup_stale_rooms(&self) {
        let now = Instant::now();
        let stale_cutoff = now - self.stale_room_ttl;

        let stale_rooms: Vec<String> = self.rooms.iter()
            .filter(|entry| entry.value().read().last_activity < stale_cutoff)
            .map(|entry| entry.key().clone())
            .collect();

        for room_code in stale_rooms {
            if let Some((_, room)) = self.rooms.remove(&room_code) {
                for player_id in room.read().players.keys() {
                    self.player_rooms.remove(player_id);
                }
                tracing::info!("Cleaned up stale room: {}", room_code);
            }
        }
    }

    pub fn list_rooms(&self) -> Vec<String> {
        self.rooms.iter().map(|entry| entry.key().clone()).collect()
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

                let stale_rooms: Vec<String> = rooms.iter()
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

pub fn create_jwt_token(player_id: Uuid, room_code: &str, is_guest: bool, secret: &[u8], expiry_hours: u64) -> std::result::Result<String, jsonwebtoken::errors::Error> {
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

    encode(&Header::default(), &claims, &EncodingKey::from_secret(secret))
}

pub fn validate_jwt_token(token: &str, secret: &[u8]) -> std::result::Result<Claims, jsonwebtoken::errors::Error> {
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

    if expected_code != provided_code {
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
    use bm_sim::BMWorld;
    use bm_protocol::{ClientInput, BMMapId};
    use std::collections::VecDeque;

    pub struct RoomSimulation {
        pub world: BMWorld,
        pub pending_inputs: VecDeque<ClientInput>,
        pub last_snapshot_tick: u32,
    }

    impl RoomSimulation {
        pub fn new(map_id: BMMapId, max_rounds: u32, round_duration: f32, seed: u64) -> Self {
            Self {
                world: BMWorld::new(map_id, max_rounds, round_duration, seed),
                pending_inputs: VecDeque::new(),
                last_snapshot_tick: 0,
            }
        }

        pub fn add_player(&mut self, player_id: Uuid, name: String, plushie_type: String, is_host: bool, position: Vector3<f32>) -> RoomResult<()> {
            self.world.add_player(player_id, name, plushie_type, is_host, position)
                .map_err(|_| RoomError::InvalidStateTransition)
        }

        pub fn queue_input(&mut self, input: ClientInput) {
            self.pending_inputs.push_back(input);
        }

        pub fn tick(&mut self) -> RoomResult<()> {
            let inputs: Vec<ClientInput> = self.pending_inputs.drain(..).collect();
            self.world.step(inputs).map_err(|_| RoomError::InvalidStateTransition)?;
            Ok(())
        }

        pub fn get_snapshot(&self, room_code: &str) -> bm_protocol::RoomSnapshot {
            let sim_snapshot = self.world.snapshot();
            bm_protocol::RoomSnapshot {
                room_code: room_code.to_string(),
                mode: BMGameMode::PlushieKnockout,
                map_id: BMMapId::SteamingDimsumTable,
                phase: sim_snapshot.phase,
                tick: sim_snapshot.tick,
                round_number: sim_snapshot.round_number,
                max_rounds: 3,
                round_time_remaining: sim_snapshot.round_time_remaining,
                players: sim_snapshot.players.into_values().collect(),
                hazards: sim_snapshot.hazards,
                ground_items: sim_snapshot.ground_items,
                ghosts: sim_snapshot.ghosts,
            }
        }

        pub fn get_world(&self) -> &BMWorld {
            &self.world
        }

        pub fn get_world_mut(&mut self) -> &mut BMWorld {
            &mut self.world
        }
    }
}