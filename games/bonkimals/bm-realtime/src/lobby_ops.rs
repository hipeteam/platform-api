use bm_protocol::{
    BMGameMode, ConfigureBotsPayload, RoomConfig, SelectTeamPayload, UpdateConfigPayload,
    UpdateCustomizationPayload,
};
use bm_sim::{BotDifficulty, MapConfig, Vector3};
use std::time::Instant;
use uuid::Uuid;

use crate::room_manager::RoomManager;
use crate::room_types::{Room, RoomError, RoomResult, RoomState};
use crate::simulation::RoomSimulation;

const BOT_SPECIES: [&str; 14] = [
    "bo", "miu", "mochi", "bep", "com", "bong", "hatde", "bu", "bang", "suong", "gai", "bot", "li",
    "mai",
];

pub(crate) fn normalize_config_in_place(cfg: &mut RoomConfig) {
    cfg.max_rounds = cfg.max_rounds.clamp(1, 10);
    cfg.win_target = cfg.win_target.clamp(1, 9);
    cfg.round_duration_seconds = cfg.round_duration_seconds.clamp(30.0, 300.0);
    if cfg.mode == BMGameMode::GummyCandyRush {
        cfg.team_mode = true;
    }
    cfg.bot_count = cfg.bot_count.min(cfg.max_players.saturating_sub(1));
    cfg.bot_difficulty = BotDifficulty::parse(&cfg.bot_difficulty)
        .as_str()
        .to_string();
}

pub(crate) fn deterministic_bot_uuid(seed: u64, index: usize) -> Uuid {
    let idx_u = (index as u64).wrapping_add(1);
    let hi = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (idx_u << 32);
    let lo = (seed ^ 0xBF58_476D_1CE4_E5B9).wrapping_add(idx_u.wrapping_mul(0x94D0_49BB_1331_11EB));
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&hi.to_be_bytes());
    bytes[8..].copy_from_slice(&lo.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

pub(crate) fn spawn_players_and_bots_into_sim(
    room: &Room,
    sim: &mut RoomSimulation,
    map_cfg: &MapConfig,
    seed: u64,
) -> RoomResult<()> {
    let mut spawn_cursor = 0usize;
    let spawn_for_idx = |idx: usize| {
        if map_cfg.spawn_points.is_empty() {
            Vector3::new(0.0, map_cfg.arena.floor_y + 1.0, 0.0)
        } else {
            let sp = map_cfg.spawn_points[idx % map_cfg.spawn_points.len()];
            Vector3::new(sp[0], sp[1], sp[2])
        }
    };

    for (pid, player) in &room.players {
        let spawn = spawn_for_idx(spawn_cursor);
        spawn_cursor += 1;
        sim.add_player(
            *pid,
            player.name.clone(),
            player.plushie_type.clone(),
            player.is_host,
            spawn,
        )?;
        let _ = sim.world.set_player_customization(
            *pid,
            None,
            player.color.clone(),
            Some(player.accessory.clone()),
        );
        let assigned_team = if room.config.team_mode {
            Some(player.team_id.unwrap_or(((spawn_cursor - 1) % 2) as u8))
        } else {
            player.team_id
        };
        let _ = sim.world.set_player_team(*pid, assigned_team);
    }

    let max_bots = (room.config.max_players as usize).saturating_sub(room.players.len());
    let bot_count = (room.config.bot_count as usize).min(max_bots);
    let difficulty = BotDifficulty::parse(&room.config.bot_difficulty);

    for i in 0..bot_count {
        let bot_id = deterministic_bot_uuid(seed, i);
        let species = BOT_SPECIES[(i + room.players.len()) % BOT_SPECIES.len()].to_string();
        let spawn = spawn_for_idx(spawn_cursor);
        spawn_cursor += 1;
        sim.world
            .add_bot(bot_id, format!("Bot {}", i + 1), species, difficulty, spawn)
            .map_err(|_| RoomError::InvalidStateTransition)?;
        if room.config.team_mode {
            let team = ((spawn_cursor - 1) % 2) as u8;
            let _ = sim.world.set_player_team(bot_id, Some(team));
        }
    }

    Ok(())
}

impl RoomManager {
    pub fn update_config(
        &self,
        room_code: &str,
        requester_id: Uuid,
        payload: UpdateConfigPayload,
    ) -> RoomResult<()> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();
        if room.host_id != Some(requester_id) {
            return Err(RoomError::NotHost);
        }
        if room.state != RoomState::Waiting {
            return Err(RoomError::GameAlreadyStarted);
        }

        if let Some(mode) = payload.mode {
            room.config.mode = mode;
        }
        if let Some(map_id) = payload.map_id {
            room.config.map_id = map_id;
        }
        if let Some(max_rounds) = payload.max_rounds {
            room.config.max_rounds = max_rounds;
        }
        if let Some(win_target) = payload.win_target {
            room.config.win_target = win_target;
        }
        if let Some(dur) = payload.round_duration_seconds {
            if dur.is_finite() {
                room.config.round_duration_seconds = dur;
            }
        }
        if let Some(team_mode) = payload.team_mode {
            room.config.team_mode = team_mode;
        }
        normalize_config_in_place(&mut room.config);

        if room.config.team_mode {
            let ids: Vec<Uuid> = room.players.keys().copied().collect();
            for (idx, pid) in ids.into_iter().enumerate() {
                if let Some(p) = room.players.get_mut(&pid) {
                    if p.team_id.is_none() {
                        p.team_id = Some((idx % 2) as u8);
                    }
                }
            }
        }
        room.last_activity = Instant::now();
        Ok(())
    }

    pub fn update_customization(
        &self,
        room_code: &str,
        player_id: Uuid,
        payload: UpdateCustomizationPayload,
    ) -> RoomResult<()> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();
        let player = room
            .players
            .get_mut(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?;

        if let Some(ref pt) = payload.plushie_type {
            let trimmed = pt.trim();
            if !trimmed.is_empty() {
                player.plushie_type = trimmed.to_string();
            }
        }
        if let Some(ref c) = payload.color {
            let trimmed = c.trim();
            player.color = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
        if let Some(ref acc) = payload.accessory {
            let trimmed = acc.trim();
            player.accessory = if trimmed.is_empty() {
                "none".to_string()
            } else {
                trimmed.to_string()
            };
        }
        player.last_activity = Instant::now();
        if let Some(ref mut sim) = room.simulation {
            let _ = sim.world.set_player_customization(
                player_id,
                payload.plushie_type,
                payload.color,
                payload.accessory,
            );
        }
        room.last_activity = Instant::now();
        Ok(())
    }

    pub fn select_team(
        &self,
        room_code: &str,
        player_id: Uuid,
        payload: SelectTeamPayload,
    ) -> RoomResult<()> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();
        if room.state != RoomState::Waiting {
            return Err(RoomError::GameAlreadyStarted);
        }
        let player = room
            .players
            .get_mut(&player_id)
            .ok_or(RoomError::PlayerNotInRoom(player_id))?;
        let tid = payload.team_id.map(|t| t % 2);
        player.team_id = tid;
        player.last_activity = Instant::now();
        if let Some(ref mut sim) = room.simulation {
            let _ = sim.world.set_player_team(player_id, tid);
        }
        room.last_activity = Instant::now();
        Ok(())
    }

    pub fn configure_bots(
        &self,
        room_code: &str,
        requester_id: Uuid,
        payload: ConfigureBotsPayload,
    ) -> RoomResult<()> {
        let room_entry = self
            .rooms
            .get(room_code)
            .ok_or_else(|| RoomError::NotFound(room_code.to_string()))?;
        let mut room = room_entry.write();
        if room.host_id != Some(requester_id) {
            return Err(RoomError::NotHost);
        }
        if room.state != RoomState::Waiting {
            return Err(RoomError::GameAlreadyStarted);
        }
        room.config.bot_count = payload
            .bot_count
            .min(room.config.max_players.saturating_sub(1));
        if let Some(diff) = payload.bot_difficulty {
            room.config.bot_difficulty = BotDifficulty::parse(&diff).as_str().to_string();
        }
        normalize_config_in_place(&mut room.config);
        room.last_activity = Instant::now();
        Ok(())
    }
}
