use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Instant;
use thiserror::Error;
use tokio::sync::broadcast;
use uuid::Uuid;

use bm_protocol::{BMPhase, RoomConfig};

use crate::simulation::RoomSimulation;

#[derive(Debug, Clone)]
pub enum RoomBroadcast {
    Text(String),
    Binary(Vec<u8>),
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayerInfo {
    pub id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub is_host: bool,
    pub is_ready: bool,
    pub team_id: Option<u8>,
    pub color: Option<String>,
    pub accessory: String,
    pub is_bot: bool,
    pub is_guest: bool,
    pub connected: bool,
    pub joined_at: DateTime<Utc>,
    #[serde(skip)]
    pub last_activity: Instant,
    #[serde(skip)]
    pub disconnected_at: Option<Instant>,
}

impl PlayerInfo {
    pub fn new(
        id: Uuid,
        name: String,
        plushie_type: String,
        is_host: bool,
        is_ready: bool,
        is_guest: bool,
    ) -> Self {
        Self {
            id,
            name,
            plushie_type,
            is_host,
            is_ready,
            team_id: None,
            color: None,
            accessory: "none".to_string(),
            is_bot: false,
            is_guest,
            connected: true,
            joined_at: Utc::now(),
            last_activity: Instant::now(),
            disconnected_at: None,
        }
    }
}

pub struct Room {
    pub room_id: Uuid,
    pub code: String,
    pub config: RoomConfig,
    pub host_id: Option<Uuid>,
    pub players: BTreeMap<Uuid, PlayerInfo>,
    pub state: RoomState,
    pub created_at: DateTime<Utc>,
    pub last_activity: Instant,
    pub simulation: Option<RoomSimulation>,
    pub broadcast_tx: broadcast::Sender<RoomBroadcast>,
    pub countdown_deadline: Option<DateTime<Utc>>,
    pub host_left_at: Option<Instant>,
    pub actor_running: bool,
}

impl Room {
    pub fn new(code: String, config: RoomConfig, host: PlayerInfo) -> Self {
        let (broadcast_tx, _) = broadcast::channel::<RoomBroadcast>(512);
        let host_id = host.id;
        let mut players = BTreeMap::new();
        players.insert(host_id, host);
        Self {
            room_id: Uuid::new_v4(),
            code,
            config,
            host_id: Some(host_id),
            players,
            state: RoomState::Waiting,
            created_at: Utc::now(),
            last_activity: Instant::now(),
            simulation: None,
            broadcast_tx,
            countdown_deadline: None,
            host_left_at: None,
            actor_running: false,
        }
    }
    pub fn build_info_json(&self, player_id: Option<Uuid>) -> serde_json::Value {
        let players: Vec<serde_json::Value> = self
            .players
            .values()
            .map(|p| {
                serde_json::json!({
                    "player_id": p.id.to_string(),
                    "display_name": p.name,
                    "plushie_type": p.plushie_type,
                    "is_host": p.is_host,
                    "ready": p.is_ready,
                    "connected": p.connected,
                    "team_id": p.team_id,
                    "color": p.color,
                    "accessory": p.accessory,
                    "is_bot": p.is_bot,
                })
            })
            .collect();
        serde_json::json!({
            "room_code": self.code,
            "room_id": self.room_id.to_string(),
            "host_player_id": self.host_id.map(|h| h.to_string()),
            "status": self.state,
            "config": self.config,
            "team_mode": self.config.team_mode,
            "bot_count": self.config.bot_count,
            "bot_difficulty": self.config.bot_difficulty,
            "player_count": self.players.len(),
            "max_players": self.config.max_players,
            "players": players,
            "you_are_member": player_id.is_some_and(|pid| self.players.contains_key(&pid)),
            "countdown_deadline_s": self.countdown_deadline
                .map(|d| (d - Utc::now()).num_milliseconds().max(0) as f64 / 1000.0),
        })
    }

    pub fn build_match_status_json(&self) -> serde_json::Value {
        let (engine_state, round_number, players_data) = if let Some(ref sim) = self.simulation {
            let snap = sim.get_snapshot(&self.code);
            let state = match snap.phase {
                BMPhase::Lobby => "LOBBY",
                BMPhase::Countdown => "COUNTDOWN",
                BMPhase::Scramble => "PLAYING",
                BMPhase::RoundEnd => "ROUND_END",
                BMPhase::MatchEnd => "FINISHED",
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
            let players: Vec<serde_json::Value> = self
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
        serde_json::json!({
            "room_code": self.code,
            "room_id": self.room_id.to_string(),
            "status": self.state,
            "state": engine_state,
            "round_number": round_number,
            "max_rounds": self.config.max_rounds,
            "player_count": self.players.len(),
            "max_players": self.config.max_players,
            "host_player_id": self.host_id.map(|h| h.to_string()),
            "countdown_deadline_s": self.countdown_deadline
                .map(|d| (d - Utc::now()).num_milliseconds().max(0) as f64 / 1000.0),
            "players": players_data,
        })
    }

    pub fn build_state_payload(&self) -> serde_json::Value {
        let players: Vec<serde_json::Value> = self
            .players
            .values()
            .map(|p| {
                serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "plushie_type": p.plushie_type,
                    "is_host": p.is_host,
                    "is_ready": p.is_ready,
                    "team_id": p.team_id,
                    "color": p.color,
                    "accessory": p.accessory,
                    "is_bot": p.is_bot,
                    "is_guest": p.is_guest,
                    "connected": p.connected,
                })
            })
            .collect();
        serde_json::json!({
            "room_code": self.code,
            "state": self.state,
            "config": self.config,
            "players": players,
            "host_id": self.host_id,
        })
    }

    pub fn try_migrate_host(&mut self, grace: std::time::Duration) -> bool {
        let host_disconnected = self
            .host_id
            .and_then(|hid| self.players.get(&hid))
            .is_some_and(|p| !p.connected);
        if self.host_id.is_some() && !host_disconnected {
            return false;
        }
        match self.host_left_at {
            Some(left_at) if left_at.elapsed() < grace && !grace.is_zero() => return false,
            None if host_disconnected => return false,
            _ => {}
        }
        if let Some(old_id) = self.host_id.take() {
            if let Some(p) = self.players.get_mut(&old_id) {
                p.is_host = false;
            }
        }
        let candidate = self
            .players
            .iter()
            .find(|(_, p)| p.connected)
            .or_else(|| self.players.iter().next())
            .map(|(id, _)| *id);
        if let Some(new_host_id) = candidate {
            self.host_id = Some(new_host_id);
            self.host_left_at = None;
            if let Some(new_host) = self.players.get_mut(&new_host_id) {
                new_host.is_host = true;
            }
            true
        } else {
            self.host_left_at = None;
            false
        }
    }

    pub fn evict_expired_players(&mut self, grace: std::time::Duration) -> Vec<Uuid> {
        let expired: Vec<Uuid> = self
            .players
            .iter()
            .filter(|(_, p)| {
                !p.connected && p.disconnected_at.is_some_and(|t| t.elapsed() >= grace)
            })
            .map(|(id, _)| *id)
            .collect();
        for &pid in &expired {
            let was_host = self.host_id == Some(pid);
            self.players.remove(&pid);
            if let Some(ref mut sim) = self.simulation {
                let _ = sim.world.remove_player(pid);
            }
            if was_host {
                self.host_id = None;
                if self.host_left_at.is_none() {
                    self.host_left_at = Some(Instant::now() - grace);
                }
            }
        }
        expired
    }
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
        write!(f, "{s}")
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
    #[error("Server restarting")]
    ShuttingDown,
}

pub type RoomResult<T> = std::result::Result<T, RoomError>;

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
