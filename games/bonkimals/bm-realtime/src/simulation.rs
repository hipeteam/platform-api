use bm_protocol::{
    delta::MatchReplayLog, BMGameMode, BMMapId, ClientInput, PlayerSnapshot, RoomConfig,
    RoomSnapshot, ServerMessage, ServerMessageType,
};
use bm_sim::{BMWorld, SimEvent, Vector3};
use chrono::{DateTime, Utc};
use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};
use uuid::Uuid;

use crate::room_types::{RoomError, RoomResult};

pub struct RoomSimulation {
    pub world: BMWorld,
    pub pending_inputs: VecDeque<ClientInput>,
    pub pending_haunts: VecDeque<(Uuid, Option<Uuid>)>,
    pub last_snapshot_tick: u32,
    pub mode: BMGameMode,
    pub map_id: BMMapId,
    pub max_rounds: u32,
    pub win_target: u32,
    pub bot_count: u8,
    pub bot_difficulty: String,
    pub started_at: DateTime<Utc>,
    pub replay_log: MatchReplayLog,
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
        let config = RoomConfig {
            mode,
            map_id,
            max_rounds,
            win_target,
            round_duration_seconds: round_duration,
            ..RoomConfig::default()
        };
        Self::new_with_config(&config, seed)
    }

    pub fn new_with_config(config: &RoomConfig, seed: u64) -> Self {
        let mut world = BMWorld::new_with_mode(
            config.mode,
            config.map_id,
            config.max_rounds,
            config.round_duration_seconds,
            seed,
            config.team_mode,
        );
        world.set_win_target(config.win_target);
        world.set_mutators(bm_sim::modes::MutatorConfig {
            no_weapons: config.mutators.no_weapons,
            one_hit_ko: config.mutators.one_hit_ko,
            drunk_mode: config.mutators.drunk_mode,
            reverse_controls: config.mutators.reverse_controls,
            insta_kill: config.mutators.insta_kill,
            low_gravity: config.mutators.low_gravity,
            friendly_fire: config.mutators.friendly_fire,
        });
        let bot_difficulty = if config.bot_difficulty.trim().is_empty() {
            "normal".to_string()
        } else {
            config.bot_difficulty.clone()
        };
        Self {
            world,
            pending_inputs: VecDeque::new(),
            pending_haunts: VecDeque::new(),
            last_snapshot_tick: 0,
            mode: config.mode,
            map_id: config.map_id,
            max_rounds: config.max_rounds,
            win_target: config.win_target,
            bot_count: config.bot_count,
            bot_difficulty,
            started_at: Utc::now(),
            replay_log: MatchReplayLog::new(seed, config.map_id),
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
        self.started_at = Utc::now();
        self.world
            .start_match()
            .map_err(|_| RoomError::InvalidStateTransition)
    }

    pub fn queue_input(&mut self, input: ClientInput) {
        self.pending_inputs.push_back(input);
    }

    pub fn queue_haunt(&mut self, player_id: Uuid, target_player_id: Option<Uuid>) {
        self.pending_haunts.push_back((player_id, target_player_id));
    }

    pub fn tick(&mut self) -> RoomResult<()> {
        let haunts: Vec<(Uuid, Option<Uuid>)> = self.pending_haunts.drain(..).collect();
        for (pid, target) in haunts {
            let _ = self.world.do_haunt_with_target(pid, target);
        }
        let inputs: Vec<ClientInput> = self.pending_inputs.drain(..).collect();
        let current_tick = self.world.snapshot().tick;
        for inp in &inputs {
            self.replay_log.record_input(
                current_tick,
                inp.player_id,
                inp.move_x,
                inp.move_z,
                inp.look_yaw,
                inp.flags.bits(),
            );
        }
        self.world
            .step(inputs)
            .map_err(|_| RoomError::InvalidStateTransition)?;
        Ok(())
    }

    pub fn export_replay_bytes(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&self.replay_log)
    }

    pub fn drain_events(&mut self) -> Vec<SimEvent> {
        self.world.drain_events()
    }

    pub fn get_snapshot(&self, room_code: &str) -> RoomSnapshot {
        let sim_snapshot = self.world.snapshot();
        RoomSnapshot {
            room_code: room_code.to_string(),
            mode: sim_snapshot.mode,
            map_id: sim_snapshot.map_id,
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
            team_mode: sim_snapshot.team_mode,
            bot_count: self.bot_count,
            bot_difficulty: self.bot_difficulty.clone(),
            safe_color: sim_snapshot.safe_color,
            safe_icon: sim_snapshot.safe_icon,
            tile_grid: sim_snapshot.tile_grid,
            giant_candy: sim_snapshot.giant_candy,
            team_scores: sim_snapshot.team_scores,
            knockout_zone: sim_snapshot.knockout_zone,
            active_chaos_card: sim_snapshot.active_chaos_card,
            party_cup_standings: sim_snapshot.party_cup_standings,
        }
    }

    pub fn restart_match(&mut self) -> RoomResult<()> {
        self.started_at = Utc::now();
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

/// Sort match results strictly by `(round_wins DESC, score DESC, id ASC)` before DB persistence.
pub fn sort_players_for_match_result(players: &[PlayerSnapshot]) -> Vec<PlayerSnapshot> {
    let mut sorted = players.to_vec();
    sorted.sort_by_key(|p| (Reverse(p.round_wins), Reverse(p.score), p.id));
    sorted
}

pub fn build_sorted_match_player_records(
    match_id: &str,
    players: &[PlayerSnapshot],
    guest_map: &BTreeMap<Uuid, bool>,
    connected_map: &BTreeMap<Uuid, bool>,
    now: DateTime<Utc>,
) -> Vec<core_db::MatchPlayerRecord> {
    sort_players_for_match_result(players)
        .into_iter()
        .enumerate()
        .map(|(idx, p)| {
            let placement = (idx + 1) as i32;
            let outcome = if placement == 1 { "win" } else { "loss" };
            let is_guest = guest_map.get(&p.id).copied().unwrap_or(false);
            let connected_end_state = if connected_map.get(&p.id).copied().unwrap_or(true) {
                "connected"
            } else {
                "disconnected"
            };
            core_db::MatchPlayerRecord {
                id: Uuid::new_v4().to_string(),
                match_id: match_id.to_string(),
                subject_id: p.id.to_string(),
                display_name_snapshot: p.name,
                is_guest,
                score: p.score as i32,
                placement,
                outcome: outcome.to_string(),
                safe_rounds: p.round_wins as i32,
                stats: Some(serde_json::json!({
                    "round_wins": p.round_wins,
                    "is_bot": p.is_bot,
                })),
                connected_end_state: connected_end_state.to_string(),
                created_at: now,
            }
        })
        .collect()
}

pub fn sim_event_to_server_message(event: &SimEvent) -> ServerMessage {
    let (message_type, payload) = match event {
        SimEvent::PhaseChange {
            from,
            to,
            round_number,
        } => (
            ServerMessageType::PhaseChange,
            serde_json::json!({ "from": from, "to": to, "round_number": round_number }),
        ),
        SimEvent::RoundEnd {
            round_number,
            winner_id,
            podium,
        } => (
            ServerMessageType::RoundEnd,
            serde_json::json!({ "round_number": round_number, "winner_id": winner_id, "podium": podium }),
        ),
        SimEvent::MatchEnd { winner_id, podium } => (
            ServerMessageType::MatchEnd,
            serde_json::json!({ "winner_id": winner_id, "podium": podium }),
        ),
        SimEvent::ChaosCard { id, name, duration } => (
            ServerMessageType::ChaosCard,
            serde_json::json!({ "id": id, "name": name, "duration": duration }),
        ),
        SimEvent::SkillTriggered {
            player_id,
            plushie_type,
            position,
            look_yaw,
        } => (
            ServerMessageType::SkillTriggered,
            serde_json::json!({ "player_id": player_id, "plushie_type": plushie_type, "position": position, "look_yaw": look_yaw }),
        ),
        SimEvent::ItemSpawned {
            item_id,
            item_type,
            position,
        } => (
            ServerMessageType::ItemSpawned,
            serde_json::json!({ "item_id": item_id, "item_type": item_type, "position": position }),
        ),
        SimEvent::ItemPickedUp {
            item_id,
            item_type,
            player_id,
        } => (
            ServerMessageType::ItemPickedUp,
            serde_json::json!({ "item_id": item_id, "item_type": item_type, "player_id": player_id }),
        ),
        SimEvent::ItemUsed {
            item_id,
            item_type,
            player_id,
            position,
        } => (
            ServerMessageType::ItemUsed,
            serde_json::json!({ "item_id": item_id, "item_type": item_type, "player_id": player_id, "position": position }),
        ),
        SimEvent::GhostHaunt {
            ghost_id,
            player_id,
            target_player_id,
            position,
        } => (
            ServerMessageType::GhostHaunt,
            serde_json::json!({ "ghost_id": ghost_id, "player_id": player_id, "target_player_id": target_player_id, "position": position }),
        ),
        SimEvent::HitPause {
            duration_ms,
            attacker_id,
            victim_id,
            intensity,
        } => (
            ServerMessageType::HitPause,
            serde_json::json!({ "duration_ms": duration_ms, "attacker_id": attacker_id, "victim_id": victim_id, "intensity": intensity }),
        ),
        SimEvent::ScreenShake {
            intensity,
            duration_ms,
            falloff,
            epicenter,
        } => (
            ServerMessageType::ScreenShake,
            serde_json::json!({ "intensity": intensity, "duration_ms": duration_ms, "falloff": falloff, "epicenter": epicenter }),
        ),
    };
    ServerMessage {
        message_type,
        payload,
    }
}
