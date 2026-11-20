use bitflags::bitflags;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

pub mod delta;
pub mod packet;
pub mod progression;
pub use delta::{
    apply_room_delta, compute_room_delta, MatchReplayLog, ReplayInputEntry, RoomDeltaSnapshot,
};
pub use packet::{
    decode_binary_packet, encode_binary_packet, BinaryPacket, BinaryPacketPayload,
    CompactHazardSnapshot, CompactPlayerSnapshot, CompactRoomSnapshot, PackedQuat,
    BINARY_PACKET_MAGIC, BINARY_PACKET_VERSION,
};
pub use progression::{
    plushie_base_stats, BattlePassProgress, CosmeticRarity, CosmeticSlot, CostumeLoadout,
    DailyChallenge, EmoteWheelLoadout, PlayerWallet, PlushieStats, BATTLE_PASS_MAX_TIER,
    EMOTE_WHEEL_SLOTS, XP_PER_TIER,
};

pub const RIG_BONE_COUNT: usize = 28;
pub const RIG_BONE_NAMES: [&str; RIG_BONE_COUNT] = [
    "pelvis",      // 0
    "spine_01",    // 1
    "spine_02",    // 2
    "spine_03",    // 3
    "neck",        // 4
    "head",        // 5
    "clavicle_l",  // 6
    "upper_arm_l", // 7
    "forearm_l",   // 8
    "hand_l",      // 9
    "clavicle_r",  // 10
    "upper_arm_r", // 11
    "forearm_r",   // 12
    "hand_r",      // 13
    "thigh_l",     // 14
    "shin_l",      // 15
    "foot_l",      // 16
    "toe_l",       // 17
    "thigh_r",     // 18
    "shin_r",      // 19
    "foot_r",      // 20
    "toe_r",       // 21
    "tail_01",     // 22
    "tail_02",     // 23
    "ear_l",       // 24
    "ear_r",       // 25
    "reserved_26", // 26 - reserved for finger metacarpals
    "reserved_27", // 27 - reserved for finger metacarpals
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, Default)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum BMGameMode {
    #[default]
    PlushieKnockout,
    ColorRush,
    GummyCandyRush,
    PartyCup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum BMMapId {
    SteamingDimsumTable,
    FloatingDuckyTub,
    GummySpringBox,
    TetCandyTray,
    BobaMilkTeaFactory,
    ToyTrainStation,
    VelvetValley,
    SweetCanyon,
    MarshmallowMaze,
    GummyPlains,
    CottonPeaks,
    BouncyArena,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum BMActionType {
    Move,
    Jump,
    Dash,
    Slap,
    Grab,
    Throw,
    Skill,
    Taunt,
    Mash,
    LedgeGrab,
    Haunt,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum BMPlayerState {
    Idle,
    Running,
    Jumping,
    Dashing,
    Slapping,
    Grabbing,
    Throwing,
    Tumbling,
    Ragdoll,
    Recovering,
    Stunned,
    LedgeHanging,
    LedgeClimbing,
    Eliminated,
    Ghost,
    Crouching,
    FlinchFront,
    FlinchBack,
    FlinchLeft,
    FlinchRight,
    FlinchFrontLeft,
    FlinchFrontRight,
    FlinchBackLeft,
    FlinchBackRight,
    Stagger,
    LaunchFront,
    LaunchBack,
    LaunchUp,
    Tumble,
    WallSplat,
    GroundBounce,
    KoFront,
    KoBack,
    KoSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum BMPhase {
    Lobby,
    Countdown,
    Scramble,
    RoundEnd,
    MatchEnd,
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BMInputFlags: u32 {
        const NONE = 0;
        const MOVE_LEFT = 1 << 0;
        const MOVE_RIGHT = 1 << 1;
        const MOVE_FORWARD = 1 << 2;
        const MOVE_BACKWARD = 1 << 3;
        const JUMP = 1 << 4;
        const DASH = 1 << 5;
        const SLAP = 1 << 6;
        const GRAB = 1 << 7;
        const THROW = 1 << 8;
        const SKILL = 1 << 9;
        const TAUNT = 1 << 10;
        const MASH = 1 << 11;
        const LEDGE_GRAB = 1 << 12;
        const HAUNT = 1 << 13;
        const GRAB_LEFT = 1 << 14;
        const GRAB_RIGHT = 1 << 15;
        const CHARGED_SLAP = 1 << 16;
        const KICK = 1 << 17;
        const HEADBUTT = 1 << 18;
        const DROPKICK = 1 << 19;
        const WAKE_UP = 1 << 20;
        const BLOCK = 1 << 21;
        const ROLL = 1 << 22;
const CROUCH = 1 << 23;
        // Phase 4: Combat Depth
        const LIGHT_ATTACK = 1 << 24;
        const HEAVY_ATTACK = 1 << 25;
        const PARRY = 1 << 26;
        const POMEL = 1 << 27;
        const THROW_F = 1 << 28;
        const THROW_B = 1 << 29;
        const THROW_U = 1 << 30;
        const THROW_D = 1 << 31;
    }
}

impl Serialize for BMInputFlags {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_u32(self.bits())
    }
}

impl<'de> Deserialize<'de> for BMInputFlags {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        if !deserializer.is_human_readable() {
            let bits = u32::deserialize(deserializer)?;
            return Ok(Self::from_u32(bits));
        }

        struct FlagsVisitor;

        impl<'de> serde::de::Visitor<'de> for FlagsVisitor {
            type Value = BMInputFlags;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a u32 bitmask or `|`-separated BMInputFlags string")
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                let bits = u32::try_from(v)
                    .map_err(|_| E::custom(format!("BMInputFlags out of u32 range: {v}")))?;
                Ok(BMInputFlags::from_u32(bits))
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                let bits = u32::try_from(v)
                    .map_err(|_| E::custom(format!("BMInputFlags out of u32 range: {v}")))?;
                Ok(BMInputFlags::from_u32(bits))
            }

            fn visit_str<E: serde::de::Error>(
                self,
                v: &str,
            ) -> std::result::Result<Self::Value, E> {
                bitflags::parser::from_str(v).map_err(E::custom)
            }
        }

        deserializer.deserialize_any(FlagsVisitor)
    }
}

impl BMInputFlags {
    pub fn to_u32(self) -> u32 {
        self.bits()
    }

    pub fn from_u32(bits: u32) -> Self {
        // Workaround for bitflags bug with highest bit (bit 31):
        // Mask out bit 31 before calling from_bits, since bitflags
        // seems to incorrectly set bit 31 in from_bits/from_bits_truncate.
        let masked_bits = bits & 0x7FFFFFFF;
        Self::from_bits(masked_bits).unwrap_or(BMInputFlags::NONE)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct ClientInput {
    #[ts(type = "string")]
    pub player_id: Uuid,
    pub sequence: u32,
    pub tick: u32,
    #[ts(type = "number")]
    pub flags: BMInputFlags,
    pub move_x: f32,
    pub move_z: f32,
    pub look_yaw: f32,
    pub look_pitch: f32,
    pub timestamp_ms: u64,
}

impl ClientInput {
    pub fn new(player_id: Uuid, sequence: u32, tick: u32) -> Self {
        Self {
            player_id,
            sequence,
            tick,
            flags: BMInputFlags::NONE,
            move_x: 0.0,
            move_z: 0.0,
            look_yaw: 0.0,
            look_pitch: 0.0,
            timestamp_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct GiantCandySnapshot {
    pub position: [f32; 3],
    pub carrier_ids: Vec<String>,
    pub holder_count: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct KnockoutZoneSnapshot {
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub water_level: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct PartyCupStanding {
    #[ts(type = "string")]
    pub player_id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub crowns: u32,
    pub total_score: u32,
    pub placement: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct PlayerSnapshot {
    #[ts(type = "string")]
    pub id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub linear_velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    pub state: BMPlayerState,
    pub stamina: f32,
    pub max_stamina: f32,
    pub score: u32,
    pub round_wins: u32,
    pub is_host: bool,
    pub is_eliminated: bool,
    #[ts(type = "Array<[number, number, number, number]> | undefined")]
    pub rig_poses: Option<Vec<[f32; 4]>>,
    #[serde(default)]
    pub look_yaw: f32,
    #[serde(default)]
    pub last_processed_input_seq: u32,
    #[serde(default)]
    pub muscle_strength: f32,
    #[serde(default)]
    pub dizzy: f32,
    #[serde(default)]
    pub ko_remaining: f32,
    #[serde(default)]
    pub grab_left_active: bool,
    #[serde(default)]
    pub grab_right_active: bool,
    #[serde(default)]
    pub held_item: Option<String>,
    #[serde(default)]
    pub team_id: Option<u8>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub accessory: String,
    #[serde(default)]
    pub is_bot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct RoomSnapshot {
    pub room_code: String,
    pub mode: BMGameMode,
    pub map_id: BMMapId,
    pub phase: BMPhase,
    pub tick: u32,
    pub round_number: u32,
    pub max_rounds: u32,
    pub win_target: u32,
    pub round_time_remaining: f32,
    pub players: Vec<PlayerSnapshot>,
    pub hazards: Vec<HazardSnapshot>,
    pub ground_items: Vec<GroundItemSnapshot>,
    pub ghosts: Vec<GhostSnapshot>,
    #[ts(type = "Array<PodiumEntry>")]
    pub podium: Vec<PodiumEntry>,
    #[ts(type = "string | null")]
    pub winner_id: Option<Uuid>,
    #[serde(default)]
    pub team_mode: bool,
    #[serde(default)]
    pub bot_count: u8,
    #[serde(default)]
    pub bot_difficulty: String,
    #[serde(default)]
    pub safe_color: Option<String>,
    #[serde(default)]
    pub safe_icon: Option<String>,
    #[serde(default)]
    pub tile_grid: Option<Vec<Vec<String>>>,
    #[serde(default)]
    pub giant_candy: Option<GiantCandySnapshot>,
    #[serde(default)]
    pub team_scores: [u32; 2],
    #[serde(default)]
    pub knockout_zone: Option<KnockoutZoneSnapshot>,
    #[serde(default)]
    pub active_chaos_card: Option<String>,
    #[serde(default)]
    pub party_cup_standings: Vec<PartyCupStanding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct PodiumEntry {
    #[ts(type = "string")]
    pub player_id: Uuid,
    pub name: String,
    pub plushie_type: String,
    pub placement: u32,
    pub round_wins: u32,
    pub score: u32,
    pub is_host: bool,
    pub is_eliminated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct HazardSnapshot {
    #[ts(type = "string")]
    pub id: Uuid,
    pub hazard_type: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub active: bool,
    #[ts(type = "Record<string, any>")]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct GroundItemSnapshot {
    #[ts(type = "string")]
    pub id: Uuid,
    pub item_type: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    #[ts(type = "string | null")]
    pub held_by: Option<Uuid>,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct GhostSnapshot {
    #[ts(type = "string")]
    pub id: Uuid,
    #[ts(type = "string")]
    pub player_id: Uuid,
    pub position: [f32; 3],
    pub haunt_cooldown: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct ServerMessage {
    pub message_type: ServerMessageType,
    #[ts(type = "Record<string, any>")]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum ServerMessageType {
    Welcome,
    RoomState,
    PlayerJoined,
    PlayerLeft,
    InputAck,
    Snapshot,
    PhaseChange,
    RoundEnd,
    MatchEnd,
    Error,
    Ping,
    Pong,
    ChaosCard,
    SkillTriggered,
    ItemSpawned,
    ItemPickedUp,
    ItemUsed,
    ItemDropped,
    GhostHaunt,
    EmoteTriggered,
    ServerRestarting,
    HitPause,
    ScreenShake,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct ClientMessage {
    pub message_type: ClientMessageType,
    #[ts(type = "Record<string, any>")]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
#[serde(rename_all = "snake_case")]
pub enum ClientMessageType {
    JoinRoom,
    LeaveRoom,
    Ready,
    Input,
    Chat,
    RequestStart,
    UseSkill,
    Mash,
    Haunt,
    Rematch,
    UpdateConfig,
    UpdateCustomization,
    SelectTeam,
    ConfigureBots,
    Emote,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct JoinRoomPayload {
    pub room_code: String,
    pub player_name: String,
    pub plushie_type: String,
    pub is_guest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct UpdateConfigPayload {
    pub mode: Option<BMGameMode>,
    pub map_id: Option<BMMapId>,
    pub max_rounds: Option<u32>,
    pub win_target: Option<u32>,
    pub round_duration_seconds: Option<f32>,
    pub team_mode: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct UpdateCustomizationPayload {
    pub plushie_type: Option<String>,
    pub color: Option<String>,
    pub accessory: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct SelectTeamPayload {
    pub team_id: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct ConfigureBotsPayload {
    pub bot_count: u8,
    pub bot_difficulty: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, Default)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct EmotePayload {
    pub emote_id: Option<String>,
    pub emote_index: Option<u8>,
}

/// Phase 6.4 Custom Mutator System (+ Phase 4.7 Friendly Fire toggle) for RoomConfig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct BMMutatorConfig {
    #[serde(default)]
    pub no_weapons: bool,
    #[serde(default)]
    pub one_hit_ko: bool,
    #[serde(default)]
    pub drunk_mode: bool,
    #[serde(default)]
    pub reverse_controls: bool,
    #[serde(default)]
    pub insta_kill: bool,
    #[serde(default)]
    pub low_gravity: bool,
    #[serde(default)]
    pub friendly_fire: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export_to = "../../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct RoomConfig {
    pub mode: BMGameMode,
    pub map_id: BMMapId,
    pub max_players: u8,
    pub max_rounds: u32,
    pub win_target: u32,
    pub round_duration_seconds: f32,
    pub is_private: bool,
    pub password: Option<String>,
    #[serde(default)]
    pub team_mode: bool,
    #[serde(default)]
    pub bot_count: u8,
    #[serde(default)]
    pub bot_difficulty: String,
    #[serde(default)]
    pub mutators: BMMutatorConfig,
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
            team_mode: false,
            bot_count: 0,
            bot_difficulty: "normal".to_string(),
            mutators: BMMutatorConfig::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("Invalid room code")]
    InvalidRoomCode,
    #[error("Room full")]
    RoomFull,
    #[error("Room not found")]
    RoomNotFound,
    #[error("Invalid player state")]
    InvalidPlayerState,
    #[error("Invalid binary packet header")]
    InvalidPacketHeader,
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Bincode error: {0}")]
    Bincode(#[from] bincode::Error),
}

pub type Result<T> = std::result::Result<T, ProtocolError>;

/// Renders all `bm-protocol` TypeScript declarations into a single `.ts` file body.
///
/// Using a single combined emitter prevents `ts-rs`'s per-type `export` tests from
/// racing and overwriting `protocol.generated.ts` with only a single type.
pub fn render_protocol_ts() -> String {
    let decls = [
        BMGameMode::decl(),
        BMMapId::decl(),
        BMActionType::decl(),
        BMPlayerState::decl(),
        BMPhase::decl(),
        ClientInput::decl(),
        GiantCandySnapshot::decl(),
        KnockoutZoneSnapshot::decl(),
        PartyCupStanding::decl(),
        PlayerSnapshot::decl(),
        RoomSnapshot::decl(),
        PodiumEntry::decl(),
        HazardSnapshot::decl(),
        GroundItemSnapshot::decl(),
        GhostSnapshot::decl(),
        ServerMessage::decl(),
        ServerMessageType::decl(),
        ClientMessage::decl(),
        ClientMessageType::decl(),
        JoinRoomPayload::decl(),
        UpdateConfigPayload::decl(),
        UpdateCustomizationPayload::decl(),
        SelectTeamPayload::decl(),
        ConfigureBotsPayload::decl(),
        EmotePayload::decl(),
        BMMutatorConfig::decl(),
        RoomConfig::decl(),
    ];

    let mut out = String::from(
        "// This file was generated by [ts-rs](https://github.com/Aleph-Alpha/ts-rs). Do not edit this file manually.\n\n",
    );
    for (idx, decl) in decls.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str("export ");
        out.push_str(decl);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn sample_player(id: Uuid, rig_poses: Option<Vec<[f32; 4]>>) -> PlayerSnapshot {
        PlayerSnapshot {
            id,
            name: "Bơ".to_string(),
            plushie_type: "bo".to_string(),
            position: [1.5, 2.0, -3.25],
            rotation: [
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
            linear_velocity: [0.5, 0.0, -0.25],
            angular_velocity: [0.0, 1.2, 0.0],
            state: BMPlayerState::Running,
            stamina: 82.5,
            max_stamina: 100.0,
            score: 15,
            round_wins: 1,
            is_host: true,
            is_eliminated: false,
            rig_poses,
            look_yaw: 1.25,
            last_processed_input_seq: 42,
            muscle_strength: 1.0,
            dizzy: 35.5,
            ko_remaining: 0.0,
            grab_left_active: true,
            grab_right_active: false,
            held_item: Some("toy_hammer".to_string()),
            team_id: Some(0),
            color: Some("#FF6B6B".to_string()),
            accessory: "crown".to_string(),
            is_bot: false,
        }
    }

    #[test]
    fn bm_input_flags_bitmask_roundtrip() {
        let combined = BMInputFlags::MOVE_LEFT
            | BMInputFlags::JUMP
            | BMInputFlags::SLAP
            | BMInputFlags::HAUNT
            | BMInputFlags::GRAB_LEFT
            | BMInputFlags::GRAB_RIGHT
            | BMInputFlags::CHARGED_SLAP
            | BMInputFlags::KICK
            | BMInputFlags::HEADBUTT
            | BMInputFlags::DROPKICK
            | BMInputFlags::WAKE_UP;
        let bits = combined.to_u32();
        assert_eq!(
            bits,
            (1 << 0)
                | (1 << 4)
                | (1 << 6)
                | (1 << 13)
                | (1 << 14)
                | (1 << 15)
                | (1 << 16)
                | (1 << 17)
                | (1 << 18)
                | (1 << 19)
                | (1 << 20)
        );
        assert_eq!(BMInputFlags::from_u32(bits), combined);

        // Legacy bit positions stay intact.
        assert_eq!(BMInputFlags::GRAB.to_u32(), 1 << 7);
        assert_eq!(BMInputFlags::SLAP.to_u32(), 1 << 6);

        // Unknown high bits must be truncated cleanly rather than leaking invalid state.
        let with_unknown = bits | (1 << 31);
        assert_eq!(BMInputFlags::from_u32(with_unknown), combined);

        // Numeric JSON encoding matches #[ts(type = "number")] and platform-web client payloads.
        let json = serde_json::to_string(&combined).expect("serialize BMInputFlags");
        assert_eq!(json, bits.to_string());
        let decoded: BMInputFlags = serde_json::from_str(&json).expect("deserialize BMInputFlags");
        assert_eq!(decoded, combined);

        // String bitflags format and bincode u32 encoding also deserialize cleanly.
        let from_text: BMInputFlags =
            serde_json::from_str("\"MOVE_LEFT | JUMP | SLAP | HAUNT | GRAB_LEFT | WAKE_UP\"")
                .expect("parse flag text");
        assert_eq!(
            from_text,
            BMInputFlags::MOVE_LEFT
                | BMInputFlags::JUMP
                | BMInputFlags::SLAP
                | BMInputFlags::HAUNT
                | BMInputFlags::GRAB_LEFT
                | BMInputFlags::WAKE_UP
        );
        let bin = bincode::serialize(&combined).expect("bincode serialize BMInputFlags");
        let from_bin: BMInputFlags =
            bincode::deserialize(&bin).expect("bincode deserialize BMInputFlags");
        assert_eq!(from_bin, combined);
    }

    #[test]
    fn client_input_json_serialization_roundtrip() {
        let player_id = Uuid::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
        let mut input = ClientInput::new(player_id, 17, 340);
        input.flags = BMInputFlags::MOVE_FORWARD | BMInputFlags::DASH | BMInputFlags::GRAB;
        input.move_x = -0.5;
        input.move_z = 0.875;
        input.look_yaw = 2.25;
        input.look_pitch = -0.35;
        input.timestamp_ms = 1_700_000_000_123;

        let value = serde_json::to_value(&input).expect("serialize ClientInput");
        assert_eq!(value["player_id"], player_id.to_string());
        assert_eq!(value["sequence"], 17);
        assert_eq!(value["tick"], 340);
        assert_eq!(value["flags"], input.flags.to_u32());

        let decoded: ClientInput = serde_json::from_value(value).expect("deserialize ClientInput");
        assert_eq!(decoded.player_id, player_id);
        assert_eq!(decoded.sequence, 17);
        assert_eq!(decoded.tick, 340);
        assert_eq!(decoded.flags, input.flags);
        assert!((decoded.move_x - input.move_x).abs() < f32::EPSILON);
        assert!((decoded.move_z - input.move_z).abs() < f32::EPSILON);
        assert!((decoded.look_yaw - input.look_yaw).abs() < f32::EPSILON);
        assert!((decoded.look_pitch - input.look_pitch).abs() < f32::EPSILON);
        assert_eq!(decoded.timestamp_ms, input.timestamp_ms);
    }

    #[test]
    fn player_snapshot_last_processed_input_seq_default_and_rig_poses_roundtrip() {
        let id = Uuid::from_u128(0xaaaa_bbbb_cccc_dddd_eeee_ffff_0000_1111);
        let rig_poses = vec![[0.0, 0.0, 0.0, 1.0]; RIG_BONE_COUNT];
        let player = sample_player(id, Some(rig_poses.clone()));

        let mut json_value = serde_json::to_value(&player).expect("serialize PlayerSnapshot");
        assert_eq!(json_value["last_processed_input_seq"], 42);
        let roundtrip: PlayerSnapshot =
            serde_json::from_value(json_value.clone()).expect("deserialize PlayerSnapshot");
        assert_eq!(roundtrip.last_processed_input_seq, 42);
        assert_eq!(roundtrip.rig_poses, Some(rig_poses));

        // Omitting Wave 3/4 optional fields must fall back to #[serde(default)].
        let obj = json_value.as_object_mut().expect("JSON object");
        for field in [
            "last_processed_input_seq",
            "look_yaw",
            "dizzy",
            "ko_remaining",
            "grab_left_active",
            "grab_right_active",
            "held_item",
            "team_id",
            "color",
            "accessory",
            "is_bot",
        ] {
            obj.remove(field);
        }
        let legacy: PlayerSnapshot =
            serde_json::from_value(json_value).expect("deserialize legacy PlayerSnapshot");
        assert_eq!(legacy.last_processed_input_seq, 0);
        assert_eq!(legacy.look_yaw, 0.0);
        assert_eq!(legacy.dizzy, 0.0);
        assert_eq!(legacy.ko_remaining, 0.0);
        assert!(!legacy.grab_left_active);
        assert!(!legacy.grab_right_active);
        assert_eq!(legacy.held_item, None);
        assert_eq!(legacy.team_id, None);
        assert_eq!(legacy.color, None);
        assert_eq!(legacy.accessory, "");
        assert!(!legacy.is_bot);

        // `rig_poses: None` must also survive JSON + bincode roundtrip cleanly.
        let compact = sample_player(id, None);
        let bytes = bincode::serialize(&compact).expect("bincode serialize PlayerSnapshot");
        let decoded_bin: PlayerSnapshot =
            bincode::deserialize(&bytes).expect("bincode deserialize PlayerSnapshot");
        assert_eq!(decoded_bin.rig_poses, None);
        assert_eq!(decoded_bin.last_processed_input_seq, 42);
        assert_eq!(decoded_bin.accessory, "crown");
        assert!(decoded_bin.grab_left_active);
    }

    #[test]
    fn room_snapshot_json_and_bincode_roundtrip() {
        let p1 = Uuid::from_u128(1);
        let h1 = Uuid::from_u128(2);
        let item1 = Uuid::from_u128(3);
        let ghost1 = Uuid::from_u128(4);

        let json_room = RoomSnapshot {
            room_code: "BONK99".to_string(),
            mode: BMGameMode::GummyCandyRush,
            map_id: BMMapId::SteamingDimsumTable,
            phase: BMPhase::Scramble,
            tick: 1200,
            round_number: 2,
            max_rounds: 3,
            win_target: 2,
            round_time_remaining: 74.5,
            players: vec![sample_player(
                p1,
                Some(vec![[0.0, 0.0, 0.0, 1.0]; RIG_BONE_COUNT]),
            )],
            hazards: vec![HazardSnapshot {
                id: h1,
                hazard_type: "steamer".to_string(),
                position: [0.0, 0.5, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [2.0, 1.0, 2.0],
                active: true,
                params: serde_json::json!({ "radius": 2.0, "interval_ticks": 180 }),
            }],
            ground_items: vec![GroundItemSnapshot {
                id: item1,
                item_type: "toy_hammer".to_string(),
                position: [1.0, 0.8, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                held_by: Some(p1),
                state: "held".to_string(),
            }],
            ghosts: vec![GhostSnapshot {
                id: ghost1,
                player_id: p1,
                position: [0.0, 3.0, 0.0],
                haunt_cooldown: 4.5,
            }],
            podium: vec![PodiumEntry {
                player_id: p1,
                name: "Bơ".to_string(),
                plushie_type: "bo".to_string(),
                placement: 1,
                round_wins: 1,
                score: 15,
                is_host: true,
                is_eliminated: false,
            }],
            winner_id: Some(p1),
            team_mode: true,
            bot_count: 2,
            bot_difficulty: "chaotic".to_string(),
            safe_color: Some("yellow".to_string()),
            safe_icon: Some("star".to_string()),
            tile_grid: Some(vec![vec!["yellow".to_string(); 12]; 8]),
            giant_candy: Some(GiantCandySnapshot {
                position: [0.5, 0.6, -0.5],
                carrier_ids: vec![p1.to_string()],
                holder_count: 1,
            }),
            team_scores: [4, 2],
            knockout_zone: Some(KnockoutZoneSnapshot {
                min_x: -5.0,
                max_x: 5.0,
                min_z: -3.5,
                max_z: 3.5,
                water_level: -0.5,
            }),
            active_chaos_card: Some("low_gravity".to_string()),
            party_cup_standings: vec![PartyCupStanding {
                player_id: p1,
                name: "Bơ".to_string(),
                plushie_type: "bo".to_string(),
                crowns: 2,
                total_score: 215,
                placement: 1,
            }],
        };

        let json_str = serde_json::to_string(&json_room).expect("JSON serialize RoomSnapshot");
        let from_json: RoomSnapshot =
            serde_json::from_str(&json_str).expect("JSON deserialize RoomSnapshot");
        assert_eq!(from_json.room_code, "BONK99");
        assert_eq!(from_json.mode, BMGameMode::GummyCandyRush);
        assert_eq!(from_json.map_id, BMMapId::SteamingDimsumTable);
        assert_eq!(from_json.phase, BMPhase::Scramble);
        assert_eq!(from_json.players.len(), 1);
        assert_eq!(from_json.players[0].last_processed_input_seq, 42);
        assert_eq!(from_json.hazards[0].params["radius"], 2.0);
        assert_eq!(from_json.ground_items[0].held_by, Some(p1));
        assert_eq!(from_json.ghosts[0].player_id, p1);
        assert_eq!(from_json.podium[0].placement, 1);
        assert_eq!(from_json.winner_id, Some(p1));
        assert!(from_json.team_mode);
        assert_eq!(from_json.bot_count, 2);
        assert_eq!(from_json.bot_difficulty, "chaotic");
        assert_eq!(from_json.safe_icon.as_deref(), Some("star"));
        assert_eq!(from_json.team_scores, [4, 2]);
        assert_eq!(
            from_json.giant_candy.as_ref().map(|g| g.holder_count),
            Some(1)
        );
        assert_eq!(from_json.party_cup_standings.len(), 1);

        // Bincode is non-self-describing and does not support serde_json::Value (`HazardSnapshot.params`),
        // so binary snapshot roundtrip validates snapshots without untyped JSON hazard params.
        let mut binary_room = json_room;
        binary_room.hazards.clear();
        let bin_bytes = bincode::serialize(&binary_room).expect("bincode serialize RoomSnapshot");
        let from_bin: RoomSnapshot =
            bincode::deserialize(&bin_bytes).expect("bincode deserialize RoomSnapshot");
        assert_eq!(from_bin.room_code, "BONK99");
        assert_eq!(from_bin.tick, 1200);
        assert_eq!(from_bin.players[0].id, p1);
        assert_eq!(from_bin.players[0].last_processed_input_seq, 42);
        assert_eq!(from_bin.players[0].dizzy, 35.5);
        assert_eq!(from_bin.players[0].team_id, Some(0));
        assert_eq!(
            from_bin.players[0].rig_poses.as_ref().map(Vec::len),
            Some(RIG_BONE_COUNT)
        );
        assert_eq!(from_bin.ground_items[0].item_type, "toy_hammer");
        assert_eq!(from_bin.ghosts[0].id, ghost1);
        assert_eq!(from_bin.winner_id, Some(p1));
        assert_eq!(from_bin.team_scores, [4, 2]);
        assert_eq!(from_bin.safe_color.as_deref(), Some("yellow"));
        assert_eq!(from_bin.active_chaos_card.as_deref(), Some("low_gravity"));
    }

    #[test]
    fn room_config_and_message_envelopes_roundtrip() {
        let cfg = RoomConfig::default();
        assert_eq!(cfg.mode, BMGameMode::PlushieKnockout);
        assert_eq!(cfg.map_id, BMMapId::SteamingDimsumTable);
        assert_eq!(cfg.max_players, 8);
        assert!(!cfg.team_mode);
        assert_eq!(cfg.bot_count, 0);
        assert_eq!(cfg.bot_difficulty, "normal");

        // Legacy RoomConfig JSON without team/bot fields still deserializes cleanly.
        let legacy_cfg_json = serde_json::json!({
            "mode": "color_rush",
            "map_id": "gummy_spring_box",
            "max_players": 8,
            "max_rounds": 3,
            "win_target": 2,
            "round_duration_seconds": 90.0,
            "is_private": false,
            "password": null
        });
        let legacy_cfg: RoomConfig =
            serde_json::from_value(legacy_cfg_json).expect("legacy RoomConfig");
        assert!(!legacy_cfg.team_mode);
        assert_eq!(legacy_cfg.bot_count, 0);
        assert_eq!(legacy_cfg.bot_difficulty, "");

        let srv = ServerMessage {
            message_type: ServerMessageType::EmoteTriggered,
            payload: serde_json::json!({ "emote_id": "emote_1" }),
        };
        let srv_json = serde_json::to_value(&srv).expect("serialize ServerMessage");
        assert_eq!(srv_json["message_type"], "emote_triggered");

        let cli = ClientMessage {
            message_type: ClientMessageType::ConfigureBots,
            payload: serde_json::to_value(ConfigureBotsPayload {
                bot_count: 3,
                bot_difficulty: Some("chaotic".to_string()),
            })
            .expect("serialize ConfigureBotsPayload"),
        };
        let cli_json = serde_json::to_string(&cli).expect("serialize ClientMessage");
        let cli_decoded: ClientMessage =
            serde_json::from_str(&cli_json).expect("deserialize ClientMessage");
        assert_eq!(cli_decoded.message_type, ClientMessageType::ConfigureBots);
        let bots: ConfigureBotsPayload =
            serde_json::from_value(cli_decoded.payload).expect("deserialize ConfigureBotsPayload");
        assert_eq!(bots.bot_count, 3);
        assert_eq!(bots.bot_difficulty.as_deref(), Some("chaotic"));
    }

    #[test]
    fn ts_rs_export_consistency() {
        let rendered = render_protocol_ts();

        for expected_decl in [
            "export type BMGameMode =",
            "export type BMMapId =",
            "export type BMActionType =",
            "export type BMPlayerState =",
            "export type BMPhase =",
            "export type ClientInput =",
            "export type GiantCandySnapshot =",
            "export type KnockoutZoneSnapshot =",
            "export type PartyCupStanding =",
            "export type PlayerSnapshot =",
            "export type RoomSnapshot =",
            "export type PodiumEntry =",
            "export type HazardSnapshot =",
            "export type GroundItemSnapshot =",
            "export type GhostSnapshot =",
            "export type ServerMessage =",
            "export type ServerMessageType =",
            "export type ClientMessage =",
            "export type ClientMessageType =",
            "export type JoinRoomPayload =",
            "export type UpdateConfigPayload =",
            "export type UpdateCustomizationPayload =",
            "export type SelectTeamPayload =",
            "export type ConfigureBotsPayload =",
            "export type EmotePayload =",
            "export type RoomConfig =",
        ] {
            assert!(
                rendered.contains(expected_decl),
                "missing TS export declaration: {expected_decl}"
            );
        }

        assert!(
            rendered.contains("rig_poses: Array<[number, number, number, number]> | undefined"),
            "PlayerSnapshot.rig_poses must export as Array<[number, number, number, number]> | undefined\n{rendered}"
        );
        assert!(
            !rendered.contains("Array<number> | undefined"),
            "legacy broken Array<number> | undefined type must not appear"
        );
        assert!(
            rendered.contains("last_processed_input_seq: number"),
            "PlayerSnapshot.last_processed_input_seq must be exported"
        );
        assert!(
            rendered.contains("muscle_strength: number"),
            "PlayerSnapshot.muscle_strength must be exported"
        );
        assert!(
            rendered.contains("\"emote_triggered\""),
            "ServerMessageType::EmoteTriggered must be exported"
        );
        assert!(
            rendered.contains("\"update_config\""),
            "ClientMessageType::UpdateConfig must be exported"
        );
        assert!(
            rendered.contains("\"item_used\""),
            "ServerMessageType::ItemUsed must be exported"
        );

        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../../../platform-web/src/features/bonkimals/transport/protocol.generated.ts",
        );
        if target.parent().is_some_and(Path::exists) {
            std::fs::write(&target, &rendered).expect("write protocol.generated.ts");
            let on_disk = std::fs::read_to_string(&target).expect("read protocol.generated.ts");
            assert_eq!(on_disk, rendered);
        }
    }

    #[test]
    fn smallest_three_quat_pack_unpack_roundtrip() {
        let samples: [[f32; 4]; 9] = [
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.5, 0.5, 0.5, 0.5],
            [-0.5, 0.5, -0.5, 0.5],
            [0.12, -0.44, 0.67, 0.5855],
            [-0.78, 0.21, -0.35, -0.4743],
        ];
        for raw in samples {
            let len =
                (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2] + raw[3] * raw[3]).sqrt();
            let norm = [raw[0] / len, raw[1] / len, raw[2] / len, raw[3] / len];
            let packed = PackedQuat::pack(norm);
            assert_eq!(std::mem::size_of_val(&packed), 4);
            let unpacked = packed.unpack();
            let dot = (norm[0] * unpacked[0]
                + norm[1] * unpacked[1]
                + norm[2] * unpacked[2]
                + norm[3] * unpacked[3])
                .abs();
            assert!(
                dot > 0.9999,
                "smallest-three dot mismatch: norm={norm:?} unpacked={unpacked:?} dot={dot}"
            );
        }

        // Parametric sweep across all 4 omitted-index quadrants.
        for step in 0..200 {
            let a = (step as f32 * 0.37).sin();
            let b = (step as f32 * 0.71).cos();
            let c = (step as f32 * 1.13).sin();
            let d = (step as f32 * 1.49).cos();
            let len = (a * a + b * b + c * c + d * d).sqrt().max(1e-4);
            let q = [a / len, b / len, c / len, d / len];
            let u = PackedQuat::pack(q).unpack();
            let dot = (q[0] * u[0] + q[1] * u[1] + q[2] * u[2] + q[3] * u[3]).abs();
            assert!(dot > 0.9999, "sweep dot={dot} q={q:?} u={u:?}");
        }
    }

    #[test]
    fn binary_packet_envelope_roundtrip_and_header_validation() {
        let p1 = Uuid::from_u128(11);
        let poses = vec![[0.1, -0.2, 0.3, 0.927_361_85]; RIG_BONE_COUNT];
        let room = RoomSnapshot {
            room_code: "BIN123".to_string(),
            mode: BMGameMode::PlushieKnockout,
            map_id: BMMapId::SteamingDimsumTable,
            phase: BMPhase::Scramble,
            tick: 420,
            round_number: 1,
            max_rounds: 3,
            win_target: 2,
            round_time_remaining: 95.0,
            players: vec![sample_player(p1, Some(poses))],
            hazards: vec![HazardSnapshot {
                id: Uuid::from_u128(22),
                hazard_type: "moving_lid".to_string(),
                position: [1.0, 3.0, -0.5],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [2.0, 0.5, 2.0],
                active: true,
                params: serde_json::json!({ "move_range": 2.0 }),
            }],
            ground_items: vec![],
            ghosts: vec![],
            podium: vec![],
            winner_id: None,
            team_mode: false,
            bot_count: 0,
            bot_difficulty: "normal".to_string(),
            safe_color: None,
            safe_icon: None,
            tile_grid: None,
            giant_candy: None,
            team_scores: [0, 0],
            knockout_zone: None,
            active_chaos_card: None,
            party_cup_standings: vec![],
        };

        let compact = CompactRoomSnapshot::from_snapshot(&room);
        let bytes = encode_binary_packet(&BinaryPacketPayload::Snapshot(compact))
            .expect("encode snapshot packet");
        let decoded = decode_binary_packet(&bytes).expect("decode snapshot packet");
        assert_eq!(decoded.magic, BINARY_PACKET_MAGIC);
        assert_eq!(decoded.version, BINARY_PACKET_VERSION);
        match decoded.payload {
            BinaryPacketPayload::Snapshot(c) => {
                let restored = c.into_snapshot();
                assert_eq!(restored.room_code, "BIN123");
                assert_eq!(restored.players.len(), 1);
                assert_eq!(
                    restored.players[0].rig_poses.as_ref().map(Vec::len),
                    Some(RIG_BONE_COUNT)
                );
                assert_eq!(restored.hazards[0].params["move_range"], 2.0);
                assert_eq!(restored.players[0].dizzy, 35.5);
                assert_eq!(restored.players[0].held_item.as_deref(), Some("toy_hammer"));
            }
            other => panic!("unexpected payload: {other:?}"),
        }

        let mut bad_bytes = bytes;
        bad_bytes[0] = b'X';
        assert!(decode_binary_packet(&bad_bytes).is_err());
    }
}
