use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::packet::{CompactPlayerSnapshot, CompactRoomSnapshot};
use crate::BMMapId;

/// Phase 8.1: Delta-compressed room snapshot for low-bandwidth 20Hz broadcast.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomDeltaSnapshot {
    pub base_tick: u32,
    pub tick: u32,
    pub changed_players: Vec<CompactPlayerSnapshot>,
    pub removed_player_ids: Vec<Uuid>,
    pub round_time_remaining: f32,
}

fn player_changed(prev: &CompactPlayerSnapshot, curr: &CompactPlayerSnapshot) -> bool {
    let pos_diff = (prev.position[0] - curr.position[0]).abs()
        + (prev.position[1] - curr.position[1]).abs()
        + (prev.position[2] - curr.position[2]).abs();
    pos_diff > 0.005
        || prev.state != curr.state
        || (prev.dizzy - curr.dizzy).abs() > 0.1
        || (prev.stamina - curr.stamina).abs() > 0.25
        || prev.held_item != curr.held_item
        || prev.score != curr.score
        || prev.rig_poses != curr.rig_poses
}

pub fn compute_room_delta(
    prev: &CompactRoomSnapshot,
    curr: &CompactRoomSnapshot,
) -> RoomDeltaSnapshot {
    let prev_map: HashMap<Uuid, &CompactPlayerSnapshot> =
        prev.players.iter().map(|p| (p.id, p)).collect();
    let curr_ids: HashMap<Uuid, ()> = curr.players.iter().map(|p| (p.id, ())).collect();

    let mut changed_players = Vec::new();
    for p in &curr.players {
        match prev_map.get(&p.id) {
            Some(old) if !player_changed(old, p) => {}
            _ => changed_players.push(p.clone()),
        }
    }

    let removed_player_ids = prev
        .players
        .iter()
        .filter(|p| !curr_ids.contains_key(&p.id))
        .map(|p| p.id)
        .collect();

    RoomDeltaSnapshot {
        base_tick: prev.tick,
        tick: curr.tick,
        changed_players,
        removed_player_ids,
        round_time_remaining: curr.round_time_remaining,
    }
}

pub fn apply_room_delta(
    base: &CompactRoomSnapshot,
    delta: &RoomDeltaSnapshot,
) -> CompactRoomSnapshot {
    let mut next = base.clone();
    next.tick = delta.tick;
    next.round_time_remaining = delta.round_time_remaining;

    if !delta.removed_player_ids.is_empty() {
        next.players
            .retain(|p| !delta.removed_player_ids.contains(&p.id));
    }

    for updated in &delta.changed_players {
        if let Some(slot) = next.players.iter_mut().find(|p| p.id == updated.id) {
            *slot = updated.clone();
        } else {
            next.players.push(updated.clone());
        }
    }
    next
}

/// Phase 8.1: Stateful keyframe + delta encoder for 20Hz room broadcasts.
/// Emits a full `Snapshot` on the first frame and every `keyframe_interval` frames,
/// and a compact `DeltaSnapshot` on intermediate frames.
#[derive(Debug, Clone)]
pub struct SnapshotDeltaEncoder {
    keyframe_interval: u32,
    frames_since_keyframe: u32,
    last_snapshot: Option<CompactRoomSnapshot>,
}

impl SnapshotDeltaEncoder {
    pub fn new(keyframe_interval: u32) -> Self {
        Self {
            keyframe_interval: keyframe_interval.max(1),
            frames_since_keyframe: 0,
            last_snapshot: None,
        }
    }

    pub fn encode_next(&mut self, curr: CompactRoomSnapshot) -> crate::packet::BinaryPacketPayload {
        let should_keyframe = match &self.last_snapshot {
            None => true,
            Some(prev) => {
                self.frames_since_keyframe >= self.keyframe_interval
                    || prev.phase != curr.phase
                    || prev.round_number != curr.round_number
            }
        };

        if should_keyframe {
            self.frames_since_keyframe = 1;
            self.last_snapshot = Some(curr.clone());
            crate::packet::BinaryPacketPayload::Snapshot(curr)
        } else {
            let prev = self.last_snapshot.as_ref().unwrap();
            let delta = compute_room_delta(prev, &curr);
            self.frames_since_keyframe += 1;
            self.last_snapshot = Some(curr);
            crate::packet::BinaryPacketPayload::DeltaSnapshot(delta)
        }
    }
}

/// Phase 8.5: Deterministic Match Replay Log (Seed + Input Stream).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayInputEntry {
    pub tick: u32,
    pub player_id: Uuid,
    pub move_x: i8,
    pub move_z: i8,
    pub look_yaw_mrad: i16,
    pub flags: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchReplayLog {
    pub seed: u64,
    pub map_id: BMMapId,
    pub tick_rate_hz: u16,
    pub inputs: Vec<ReplayInputEntry>,
}

impl MatchReplayLog {
    pub fn new(seed: u64, map_id: BMMapId) -> Self {
        Self {
            seed,
            map_id,
            tick_rate_hz: 60,
            inputs: Vec::new(),
        }
    }

    pub fn record_input(
        &mut self,
        tick: u32,
        player_id: Uuid,
        move_x: f32,
        move_z: f32,
        look_yaw: f32,
        flags: u32,
    ) {
        self.inputs.push(ReplayInputEntry {
            tick,
            player_id,
            move_x: (move_x.clamp(-1.0, 1.0) * 127.0).round() as i8,
            move_z: (move_z.clamp(-1.0, 1.0) * 127.0).round() as i8,
            look_yaw_mrad: (look_yaw * 1000.0).round().clamp(-32768.0, 32767.0) as i16,
            flags,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BMGameMode, BMPlayerState, PlayerSnapshot, RoomSnapshot};

    fn sample_compact(tick: u32, x: f32, pid: Uuid) -> CompactRoomSnapshot {
        let room = RoomSnapshot {
            room_code: "DLT1".into(),
            mode: BMGameMode::PlushieKnockout,
            map_id: BMMapId::SteamingDimsumTable,
            phase: crate::BMPhase::Scramble,
            tick,
            round_number: 1,
            max_rounds: 3,
            win_target: 2,
            round_time_remaining: 60.0,
            players: vec![PlayerSnapshot {
                id: pid,
                name: "Bo".into(),
                plushie_type: "bo".into(),
                is_host: true,
                is_bot: false,
                team_id: None,
                state: BMPlayerState::Idle,
                position: [x, 1.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                linear_velocity: [0.0, 0.0, 0.0],
                angular_velocity: [0.0, 0.0, 0.0],
                stamina: 100.0,
                max_stamina: 100.0,
                dizzy: 0.0,
                ko_remaining: 0.0,
                muscle_strength: 1.0,
                score: 0,
                round_wins: 0,
                is_eliminated: false,
                look_yaw: 0.0,
                held_item: None,
                grab_left_active: false,
                grab_right_active: false,
                color: None,
                accessory: String::new(),
                last_processed_input_seq: tick,
                rig_poses: None,
            }],
            hazards: vec![],
            ground_items: vec![],
            ghosts: vec![],
            podium: vec![],
            winner_id: None,
            team_mode: false,
            bot_count: 0,
            bot_difficulty: "normal".into(),
            safe_color: None,
            safe_icon: None,
            tile_grid: None,
            giant_candy: None,
            team_scores: [0, 0],
            knockout_zone: None,
            active_chaos_card: None,
            party_cup_standings: vec![],
        };
        CompactRoomSnapshot::from_snapshot(&room)
    }

    #[test]
    fn delta_skips_unchanged_players_and_applies_moved_players() {
        let pid = Uuid::new_v4();
        let s1 = sample_compact(10, 0.0, pid);
        let s2_same = sample_compact(11, 0.0, pid);
        let d_same = compute_room_delta(&s1, &s2_same);
        assert!(d_same.changed_players.is_empty());

        let s3_moved = sample_compact(12, 1.25, pid);
        let d_moved = compute_room_delta(&s1, &s3_moved);
        assert_eq!(d_moved.changed_players.len(), 1);
        let restored = apply_room_delta(&s1, &d_moved);
        assert_eq!(restored.tick, 12);
        assert!((restored.players[0].position[0] - 1.25).abs() < 1e-4);
    }

    #[test]
    fn replay_log_roundtrips_compact_inputs() {
        let pid = Uuid::new_v4();
        let mut log = MatchReplayLog::new(42, BMMapId::VelvetValley);
        log.record_input(1, pid, 0.5, -1.0, 1.57, 0b101);
        let bytes = bincode::serialize(&log).expect("serialize replay");
        let decoded: MatchReplayLog = bincode::deserialize(&bytes).expect("deserialize replay");
        assert_eq!(decoded, log);
    }

    #[test]
    fn snapshot_delta_encoder_emits_keyframes_and_smaller_deltas() {
        use crate::packet::{decode_binary_packet, encode_binary_packet, BinaryPacketPayload};

        let pid = Uuid::new_v4();
        let mut enc = SnapshotDeltaEncoder::new(3);

        // Frame 1: full keyframe
        let p1 = enc.encode_next(sample_compact(1, 0.0, pid));
        assert!(matches!(p1, BinaryPacketPayload::Snapshot(_)));
        let full_bytes = encode_binary_packet(&p1).expect("encode full");

        // Frame 2: idle delta (should be strictly smaller than full snapshot)
        let p2 = enc.encode_next(sample_compact(2, 0.0, pid));
        assert!(matches!(p2, BinaryPacketPayload::DeltaSnapshot(_)));
        let delta_bytes = encode_binary_packet(&p2).expect("encode delta");
        assert!(
            delta_bytes.len() < full_bytes.len(),
            "delta ({}) should be smaller than full ({})",
            delta_bytes.len(),
            full_bytes.len()
        );
        let decoded = decode_binary_packet(&delta_bytes).expect("decode delta");
        assert!(matches!(
            decoded.payload,
            BinaryPacketPayload::DeltaSnapshot(_)
        ));

        // Frame 3: delta
        let p3 = enc.encode_next(sample_compact(3, 0.5, pid));
        assert!(matches!(p3, BinaryPacketPayload::DeltaSnapshot(_)));

        // Frame 4: keyframe again (interval = 3)
        let p4 = enc.encode_next(sample_compact(4, 0.5, pid));
        assert!(matches!(p4, BinaryPacketPayload::Snapshot(_)));
    }
}
