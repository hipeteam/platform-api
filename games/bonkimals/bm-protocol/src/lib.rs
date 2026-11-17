use bitflags::bitflags;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS, Default)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    #[serde(transparent)]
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
    }
}

impl BMInputFlags {
    pub fn to_u32(self) -> u32 {
        self.bits()
    }

    pub fn from_u32(bits: u32) -> Self {
        Self::from_bits_truncate(bits)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    #[ts(type = "Array<number> | undefined")]
    pub rig_poses: Option<Vec<[f32; 4]>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct ServerMessage {
    pub message_type: ServerMessageType,
    #[ts(type = "Record<string, any>")]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    ItemDropped,
    GhostHaunt,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct ClientMessage {
    pub message_type: ClientMessageType,
    #[ts(type = "Record<string, any>")]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
)]
pub struct JoinRoomPayload {
    pub room_code: String,
    pub player_name: String,
    pub plushie_type: String,
    pub is_guest: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(
    export,
    export_to = "../../../../../devnexus-frontend/src/features/bonkimals/transport/protocol.generated.ts"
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
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Bincode error: {0}")]
    Bincode(#[from] bincode::Error),
}

pub type Result<T> = std::result::Result<T, ProtocolError>;
