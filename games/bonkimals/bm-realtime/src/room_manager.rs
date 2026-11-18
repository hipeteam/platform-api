use bm_protocol::{RoomConfig, ServerMessage, ServerMessageType};
use bm_sim::{load_map_config, Vector3};
use chrono::Utc;
use dashmap::DashMap;
use parking_lot::RwLock;
use rand::Rng;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use uuid::Uuid;

pub use crate::room_types::{
    PlayerInfo, Room, RoomBroadcast, RoomError, RoomManagerConfig, RoomResult, RoomState,
};
use crate::simulation::RoomSimulation;

#[derive(Clone)]
pub struct RoomManager {
    pub rooms: DashMap<String, Arc<RwLock<Room>>>,
    pub player_rooms: DashMap<Uuid, String>,
    config: RoomManagerConfig,
    stale_room_ttl: Duration,
}

impl RoomManager {
    pub fn new(config: RoomManagerConfig) -> Self {
        let stale_room_ttl = Duration::from_secs(config.stale_room_ttl_seconds);
        Self {
            rooms: DashMap::new(),
            player_rooms: DashMap::new(),
            config,
            stale_room_ttl,
        }
    }

    pub fn config(&self) -> &RoomManagerConfig {
        &self.config
    }

    pub fn generate_room_code(&self) -> String {
        const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..6)
            .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
            .collect()
    }

    fn room_for_player(&self, player_id: Uuid) -> RoomResult<(String, Arc<RwLock<Room>>)> {
        let room_code = self
            .player_rooms
            .get(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?
            .value()
            .clone();
        let entry = self
            .rooms
            .get(&room_code)
            .map(|r| r.clone())
            .ok_or_else(|| RoomError::NotFound(room_code.clone()))?;
        Ok((room_code, entry))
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
        let host = PlayerInfo::new(host_id, host_name, plushie_type, true, true, is_guest);
        let room = Room::new(room_code.clone(), config.unwrap_or_default(), host);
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
        if is_host {
            room.host_id = Some(player_id);
        }
        room.players.insert(
            player_id,
            PlayerInfo::new(
                player_id,
                player_name,
                plushie_type,
                is_host,
                false,
                is_guest,
            ),
        );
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
        if let Some(ref mut sim) = room.simulation {
            let _ = sim.world.remove_player(player_id);
        }
        room.last_activity = Instant::now();
        if was_host {
            room.host_id = None;
            room.host_left_at = (!room.players.is_empty()).then(Instant::now);
        }
        let empty =
            room.players.is_empty() && room.host_id.is_none() && room.host_left_at.is_none();
        drop(room);
        drop(room_entry);
        if empty {
            self.rooms.remove(&room_code);
        }
        Ok(room_code)
    }

    pub fn set_ready(&self, player_id: Uuid, ready: bool) -> RoomResult<()> {
        let (_, room_arc) = self.room_for_player(player_id)?;
        let mut room = room_arc.write();
        if let Some(player) = room.players.get_mut(&player_id) {
            player.is_ready = ready;
            player.last_activity = Instant::now();
            room.last_activity = Instant::now();
        }
        Ok(())
    }

    pub fn start_game(&self, player_id: Uuid) -> RoomResult<()> {
        let (_, room_arc) = self.room_for_player(player_id)?;
        let mut room = room_arc.write();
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

        let map_cfg = load_map_config(&room.config.map_id);
        let mut sim = RoomSimulation::new(
            room.config.mode,
            room.config.map_id,
            room.config.max_rounds,
            room.config.win_target,
            room.config.round_duration_seconds,
            rand::random(),
        );
        for (idx, (pid, player)) in room.players.iter().enumerate() {
            let spawn = if map_cfg.spawn_points.is_empty() {
                Vector3::new(0.0, map_cfg.arena.floor_y + 1.0, 0.0)
            } else {
                let sp = map_cfg.spawn_points[idx % map_cfg.spawn_points.len()];
                Vector3::new(sp[0], sp[1], sp[2])
            };
            sim.add_player(
                *pid,
                player.name.clone(),
                player.plushie_type.clone(),
                player.is_host,
                spawn,
            )?;
        }
        sim.start_match()?;
        room.state = RoomState::Countdown;
        room.last_activity = Instant::now();
        room.countdown_deadline = Some(Utc::now() + chrono::Duration::seconds(3));
        room.simulation = Some(sim);
        Ok(())
    }

    pub fn cancel_start(&self, player_id: Uuid) -> RoomResult<()> {
        let (_, room_arc) = self.room_for_player(player_id)?;
        let mut room = room_arc.write();
        if room.host_id != Some(player_id) {
            return Err(RoomError::NotHost);
        }
        if room.state != RoomState::Countdown {
            return Err(RoomError::InvalidStateTransition);
        }
        room.state = RoomState::Waiting;
        room.countdown_deadline = None;
        room.simulation = None;
        room.last_activity = Instant::now();
        Ok(())
    }

    pub fn rematch(&self, player_id: Uuid) -> RoomResult<()> {
        let (_, room_arc) = self.room_for_player(player_id)?;
        let mut room = room_arc.write();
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

    pub fn mark_disconnected(&self, room_code: &str, player_id: Uuid) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let mut room = room_arc.write();
            let now = Instant::now();
            if let Some(player) = room.players.get_mut(&player_id) {
                player.connected = false;
                player.disconnected_at = Some(now);
                room.last_activity = now;
            }
            if room.host_id == Some(player_id) && room.host_left_at.is_none() {
                room.host_left_at = Some(now);
            }
        }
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
        player.disconnected_at = None;
        player.last_activity = Instant::now();
        room.last_activity = Instant::now();
        self.player_rooms.insert(player_id, room_code.to_string());

        if room.host_id == Some(player_id) {
            room.host_left_at = None;
        } else if room.host_id.is_none() {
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

    pub fn evict_expired_disconnects(&self, room_code: &str) -> Vec<Uuid> {
        let grace = Duration::from_secs(self.config.host_migration_grace_seconds);
        let Some(room_entry) = self.rooms.get(room_code) else {
            return Vec::new();
        };
        let evicted = {
            let mut room = room_entry.write();
            let list = room.evict_expired_players(grace);
            for pid in &list {
                self.player_rooms.remove(pid);
            }
            if !list.is_empty() {
                room.try_migrate_host(grace);
            }
            list
        };
        evicted
    }

    pub fn try_migrate_host(&self, room_code: &str) -> RoomResult<bool> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let grace = Duration::from_secs(self.config.host_migration_grace_seconds);
        let migrated = room_entry.write().try_migrate_host(grace);
        Ok(migrated)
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
        let info = room_entry.read().build_info_json(player_id);
        Ok(info)
    }

    pub fn get_match_status(&self, room_code: &str) -> RoomResult<serde_json::Value> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let status = room_entry.read().build_match_status_json();
        Ok(status)
    }

    pub fn get_room(&self, room_code: &str) -> Option<Arc<RwLock<Room>>> {
        self.rooms.get(room_code).map(|r| r.clone())
    }

    pub fn get_player_room(&self, player_id: Uuid) -> Option<String> {
        self.player_rooms.get(&player_id).map(|r| r.value().clone())
    }

    pub fn subscribe_room(&self, room_code: &str) -> Option<broadcast::Receiver<RoomBroadcast>> {
        self.rooms
            .get(room_code)
            .map(|r| r.read().broadcast_tx.subscribe())
    }

    pub fn broadcast_to_room(&self, room_code: &str, message: String) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let _ = room_arc
                .read()
                .broadcast_tx
                .send(RoomBroadcast::Text(message));
        }
    }

    pub fn broadcast_binary_to_room(&self, room_code: &str, bytes: Vec<u8>) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let _ = room_arc
                .read()
                .broadcast_tx
                .send(RoomBroadcast::Binary(bytes));
        }
    }

    pub fn broadcast_server_message(&self, room_code: &str, msg: &ServerMessage) {
        if let Ok(json) = serde_json::to_string(msg) {
            self.broadcast_to_room(room_code, json);
        }
    }

    pub fn broadcast_room_state(&self, room_code: &str) {
        if let Some(room_arc) = self.rooms.get(room_code) {
            let payload = room_arc.read().build_state_payload();
            self.broadcast_server_message(
                room_code,
                &ServerMessage {
                    message_type: ServerMessageType::RoomState,
                    payload,
                },
            );
        }
    }

    pub fn cleanup_stale_rooms(&self) {
        let Some(stale_cutoff) = Instant::now().checked_sub(self.stale_room_ttl) else {
            return;
        };
        let stale: Vec<String> = self
            .rooms
            .iter()
            .filter(|e| {
                let r = e.value().read();
                r.last_activity < stale_cutoff && !r.players.values().any(|p| p.connected)
            })
            .map(|e| e.key().clone())
            .collect();
        for code in stale {
            if let Some((_, entry)) = self.rooms.remove(&code) {
                for pid in entry.read().players.keys() {
                    self.player_rooms.remove(pid);
                }
            }
        }
    }

    pub fn list_rooms(&self) -> Vec<String> {
        self.rooms.iter().map(|entry| entry.key().clone()).collect()
    }
}
