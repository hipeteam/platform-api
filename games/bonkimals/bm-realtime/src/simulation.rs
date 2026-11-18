use bm_protocol::{
    BMGameMode, BMMapId, ClientInput, PlayerSnapshot, RoomSnapshot, ServerMessage,
    ServerMessageType,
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
    pub started_at: DateTime<Utc>,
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
            pending_haunts: VecDeque::new(),
            last_snapshot_tick: 0,
            mode,
            map_id,
            max_rounds,
            win_target,
            started_at: Utc::now(),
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
        self.world
            .step(inputs)
            .map_err(|_| RoomError::InvalidStateTransition)?;
        Ok(())
    }

    pub fn drain_events(&mut self) -> Vec<SimEvent> {
        self.world.drain_events()
    }

    pub fn get_snapshot(&self, room_code: &str) -> RoomSnapshot {
        let sim_snapshot = self.world.snapshot();
        RoomSnapshot {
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
                stats: Some(serde_json::json!({ "round_wins": p.round_wins })),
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
    };
    ServerMessage {
        message_type,
        payload,
    }
}
