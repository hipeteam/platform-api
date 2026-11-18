use std::f32::consts::FRAC_1_SQRT_2;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    BMGameMode, BMMapId, BMPhase, BMPlayerState, ClientInput, GhostSnapshot, GroundItemSnapshot,
    HazardSnapshot, PlayerSnapshot, PodiumEntry, ProtocolError, Result, RoomSnapshot,
};

pub const BINARY_PACKET_MAGIC: [u8; 2] = *b"BM";
pub const BINARY_PACKET_VERSION: u8 = 2;

const TEN_BIT_MAX: f32 = 1023.0;

/// Smallest-Three 4-byte packed unit quaternion (`[x, y, z, w]`).
///
/// Layout in little-endian `u32`:
/// - bits `30..32`: index of omitted largest component (`0=x, 1=y, 2=z, 3=w`)
/// - bits `20..30`: 10-bit quantized first remaining component in `[-1/sqrt(2), +1/sqrt(2)]`
/// - bits `10..20`: 10-bit quantized second remaining component
/// - bits `0..10`: 10-bit quantized third remaining component
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PackedQuat(pub [u8; 4]);

impl Default for PackedQuat {
    fn default() -> Self {
        Self::pack([0.0, 0.0, 0.0, 1.0])
    }
}

impl PackedQuat {
    pub fn pack(q: [f32; 4]) -> Self {
        if !q.iter().all(|v| v.is_finite()) {
            return Self::pack([0.0, 0.0, 0.0, 1.0]);
        }
        let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
        let mut n = if len_sq > 1e-12 {
            let inv = len_sq.sqrt().recip();
            [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };

        let mut max_idx = 0usize;
        let mut max_abs = n[0].abs();
        for (idx, val) in n.iter().enumerate().skip(1) {
            let a = val.abs();
            if a > max_abs {
                max_abs = a;
                max_idx = idx;
            }
        }

        if n[max_idx] < 0.0 {
            for v in &mut n {
                *v = -*v;
            }
        }

        let mut quantized = [0u32; 3];
        let mut out_i = 0usize;
        for (idx, &val) in n.iter().enumerate() {
            if idx == max_idx {
                continue;
            }
            let norm = ((val / FRAC_1_SQRT_2) * 0.5 + 0.5).clamp(0.0, 1.0);
            quantized[out_i] = (norm * TEN_BIT_MAX).round().clamp(0.0, TEN_BIT_MAX) as u32;
            out_i += 1;
        }

        let packed_u32 = ((max_idx as u32) << 30)
            | ((quantized[0] & 0x3ff) << 20)
            | ((quantized[1] & 0x3ff) << 10)
            | (quantized[2] & 0x3ff);

        Self(packed_u32.to_le_bytes())
    }

    pub fn unpack(self) -> [f32; 4] {
        let packed = u32::from_le_bytes(self.0);
        let max_idx = ((packed >> 30) & 0x3) as usize;
        let c0 = ((packed >> 20) & 0x3ff) as f32 / TEN_BIT_MAX;
        let c1 = ((packed >> 10) & 0x3ff) as f32 / TEN_BIT_MAX;
        let c2 = (packed & 0x3ff) as f32 / TEN_BIT_MAX;

        let vals = [
            (c0 * 2.0 - 1.0) * FRAC_1_SQRT_2,
            (c1 * 2.0 - 1.0) * FRAC_1_SQRT_2,
            (c2 * 2.0 - 1.0) * FRAC_1_SQRT_2,
        ];

        let sum_sq = vals[0] * vals[0] + vals[1] * vals[1] + vals[2] * vals[2];
        let omitted = (1.0 - sum_sq).max(0.0).sqrt();

        let mut q = [0.0f32; 4];
        let mut in_i = 0usize;
        for (idx, slot) in q.iter_mut().enumerate() {
            if idx == max_idx {
                *slot = omitted;
            } else {
                *slot = vals[in_i];
                in_i += 1;
            }
        }

        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        if len > 1e-6 {
            [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    }

    pub fn pack_slice(quats: &[[f32; 4]]) -> Vec<Self> {
        quats.iter().copied().map(Self::pack).collect()
    }

    pub fn unpack_slice(packed: &[Self]) -> Vec<[f32; 4]> {
        packed.iter().copied().map(Self::unpack).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactPlayerSnapshot {
    pub id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub position: [f32; 3],
    pub rotation: PackedQuat,
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub state: BMPlayerState,
    pub stamina: f32,
    pub max_stamina: f32,
    pub score: u32,
    pub round_wins: u32,
    pub is_host: bool,
    pub is_eliminated: bool,
    pub rig_poses: Option<Vec<PackedQuat>>,
    pub look_yaw: f32,
    pub last_processed_input_seq: u32,
    pub muscle_strength: f32,
}

impl CompactPlayerSnapshot {
    pub fn from_snapshot(p: &PlayerSnapshot) -> Self {
        Self {
            id: p.id,
            name: p.name.clone(),
            plushie_type: p.plushie_type.clone(),
            position: p.position,
            rotation: PackedQuat::pack(p.rotation),
            linear_velocity: p.linear_velocity,
            angular_velocity: p.angular_velocity,
            state: p.state,
            stamina: p.stamina,
            max_stamina: p.max_stamina,
            score: p.score,
            round_wins: p.round_wins,
            is_host: p.is_host,
            is_eliminated: p.is_eliminated,
            rig_poses: p.rig_poses.as_deref().map(PackedQuat::pack_slice),
            look_yaw: p.look_yaw,
            last_processed_input_seq: p.last_processed_input_seq,
            muscle_strength: p.muscle_strength,
        }
    }

    pub fn into_snapshot(self) -> PlayerSnapshot {
        PlayerSnapshot {
            id: self.id,
            name: self.name,
            plushie_type: self.plushie_type,
            position: self.position,
            rotation: self.rotation.unpack(),
            linear_velocity: self.linear_velocity,
            angular_velocity: self.angular_velocity,
            state: self.state,
            stamina: self.stamina,
            max_stamina: self.max_stamina,
            score: self.score,
            round_wins: self.round_wins,
            is_host: self.is_host,
            is_eliminated: self.is_eliminated,
            rig_poses: self.rig_poses.as_deref().map(PackedQuat::unpack_slice),
            look_yaw: self.look_yaw,
            last_processed_input_seq: self.last_processed_input_seq,
            muscle_strength: self.muscle_strength,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactHazardSnapshot {
    pub id: Uuid,
    pub hazard_type: String,
    pub position: [f32; 3],
    pub rotation: PackedQuat,
    pub scale: [f32; 3],
    pub active: bool,
    pub params_json: String,
}

impl CompactHazardSnapshot {
    pub fn from_snapshot(h: &HazardSnapshot) -> Self {
        Self {
            id: h.id,
            hazard_type: h.hazard_type.clone(),
            position: h.position,
            rotation: PackedQuat::pack(h.rotation),
            scale: h.scale,
            active: h.active,
            params_json: h.params.to_string(),
        }
    }

    pub fn into_snapshot(self) -> HazardSnapshot {
        let params = serde_json::from_str(&self.params_json).unwrap_or(serde_json::Value::Null);
        HazardSnapshot {
            id: self.id,
            hazard_type: self.hazard_type,
            position: self.position,
            rotation: self.rotation.unpack(),
            scale: self.scale,
            active: self.active,
            params,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactRoomSnapshot {
    pub room_code: String,
    pub mode: BMGameMode,
    pub map_id: BMMapId,
    pub phase: BMPhase,
    pub tick: u32,
    pub round_number: u32,
    pub max_rounds: u32,
    pub win_target: u32,
    pub round_time_remaining: f32,
    pub players: Vec<CompactPlayerSnapshot>,
    pub hazards: Vec<CompactHazardSnapshot>,
    pub ground_items: Vec<GroundItemSnapshot>,
    pub ghosts: Vec<GhostSnapshot>,
    pub podium: Vec<PodiumEntry>,
    pub winner_id: Option<Uuid>,
}

impl CompactRoomSnapshot {
    pub fn from_snapshot(snap: &RoomSnapshot) -> Self {
        Self {
            room_code: snap.room_code.clone(),
            mode: snap.mode,
            map_id: snap.map_id,
            phase: snap.phase,
            tick: snap.tick,
            round_number: snap.round_number,
            max_rounds: snap.max_rounds,
            win_target: snap.win_target,
            round_time_remaining: snap.round_time_remaining,
            players: snap
                .players
                .iter()
                .map(CompactPlayerSnapshot::from_snapshot)
                .collect(),
            hazards: snap
                .hazards
                .iter()
                .map(CompactHazardSnapshot::from_snapshot)
                .collect(),
            ground_items: snap.ground_items.clone(),
            ghosts: snap.ghosts.clone(),
            podium: snap.podium.clone(),
            winner_id: snap.winner_id,
        }
    }

    pub fn into_snapshot(self) -> RoomSnapshot {
        RoomSnapshot {
            room_code: self.room_code,
            mode: self.mode,
            map_id: self.map_id,
            phase: self.phase,
            tick: self.tick,
            round_number: self.round_number,
            max_rounds: self.max_rounds,
            win_target: self.win_target,
            round_time_remaining: self.round_time_remaining,
            players: self
                .players
                .into_iter()
                .map(CompactPlayerSnapshot::into_snapshot)
                .collect(),
            hazards: self
                .hazards
                .into_iter()
                .map(CompactHazardSnapshot::into_snapshot)
                .collect(),
            ground_items: self.ground_items,
            ghosts: self.ghosts,
            podium: self.podium,
            winner_id: self.winner_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BinaryPacketPayload {
    Snapshot(CompactRoomSnapshot),
    Input(ClientInput),
    InputAck {
        player_id: Uuid,
        last_processed_input_seq: u32,
        server_tick: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinaryPacket {
    pub magic: [u8; 2],
    pub version: u8,
    pub payload: BinaryPacketPayload,
}

pub fn encode_binary_packet(payload: &BinaryPacketPayload) -> Result<Vec<u8>> {
    let envelope = BinaryPacket {
        magic: BINARY_PACKET_MAGIC,
        version: BINARY_PACKET_VERSION,
        payload: payload.clone(),
    };
    bincode::serialize(&envelope).map_err(ProtocolError::Bincode)
}

pub fn decode_binary_packet(bytes: &[u8]) -> Result<BinaryPacket> {
    let packet: BinaryPacket = bincode::deserialize(bytes)?;
    if packet.magic != BINARY_PACKET_MAGIC || packet.version != BINARY_PACKET_VERSION {
        return Err(ProtocolError::InvalidPacketHeader);
    }
    Ok(packet)
}
