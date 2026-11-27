use bm_protocol::*;
pub use nalgebra::{Point, Point3, UnitQuaternion, Vector3};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;
use thiserror::Error;
use uuid::Uuid;

pub mod ai_bots;
pub mod hazards;
pub mod modes;
pub mod pose_library;
pub mod ragdoll;
pub mod weapons;

pub use ai_bots::*;
pub use hazards::*;
pub use modes::*;
pub use pose_library::*;
pub use ragdoll::*;
pub use weapons::*;

pub const FIXED_TIMESTEP: f32 = 1.0 / 60.0;
pub const ARENA_HALF_EXTENTS: Vector3<f32> = Vector3::new(6.0, 0.5, 4.0);
pub const JUMP_IMPULSE: f32 = 8.0;
pub const AIR_CONTROL_FACTOR: f32 = 0.45; // Damping trên không trung (giảm 55% so với mặt đất)
pub const COYOTE_TIME: f32 = 0.12; // 120ms coyote time after leaving ground
pub const JUMP_BUFFER_TIME: f32 = 0.1; // 100ms jump input buffer
pub const MAX_JUMP_HOLD_TIME: f32 = 0.15; // Max hold time for variable jump boost (150ms)
pub const VARIABLE_JUMP_MULT: f32 = 1.8; // Variable jump multiplier (up to 1.8x)
pub const VARIABLE_JUMP_HOLD_ACCEL: f32 = 26.5; // Upward hold acceleration while rising with JUMP held
pub const CROUCH_SPEED_MULT: f32 = 0.4; // Crouch speed multiplier (40%)
pub const CROUCH_HEIGHT_MULT: f32 = 0.5; // Crouch capsule height multiplier (50%)
pub const CROUCH_COOLDOWN: f32 = 0.15; // Crouch/uncrouch cooldown
pub const SLAP_IMPULSE: f32 = 13.5;
pub const SLAP_COOLDOWN: f32 = 0.5;
pub const GRAB_RANGE: f32 = 1.5;
pub const THROW_IMPULSE: f32 = 15.0;
pub const SPIN_THROW_MULT: f32 = 4.0; // Hệ số lực ly tâm từ vận tốc góc quay của người ném
pub const GHOST_MOVE_SPEED: f32 = 8.0;
pub const DEFAULT_BOMB_FUSE_SECS: f32 = 2.5;
pub const BOMB_RAIN_FUSE_SECS: f32 = 2.0;
pub const DEFAULT_ROUND_DURATION_SECS: f32 = 90.0;

/// Per-location surface physics modifiers (friction, movement speed cap, jump boost/penalty,
/// and conveyor belt drift velocity) evaluated deterministically from map ID and world position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePhysicsProfile {
    pub friction: f32,
    pub speed_mult: f32,
    pub jump_mult: f32,
    pub conveyor_vel: Vector3<f32>,
}

impl Default for SurfacePhysicsProfile {
    fn default() -> Self {
        Self {
            friction: 0.6,
            speed_mult: 1.0,
            jump_mult: 1.0,
            conveyor_vel: Vector3::zeros(),
        }
    }
}

/// Resolve the arena surface physics profile for `map_id` at world position `pos`.
pub fn surface_profile_for_map_at(map_id: BMMapId, pos: Vector3<f32>) -> SurfacePhysicsProfile {
    match map_id {
        BMMapId::CottonPeaks => SurfacePhysicsProfile {
            friction: 0.03,
            speed_mult: 1.05,
            jump_mult: 1.0,
            conveyor_vel: Vector3::zeros(),
        },
        BMMapId::BobaMilkTeaFactory if pos.z.abs() < 2.2 => SurfacePhysicsProfile {
            friction: 0.55,
            speed_mult: 1.0,
            jump_mult: 1.0,
            conveyor_vel: Vector3::new(1.85, 0.0, 0.0),
        },
        BMMapId::SweetCanyon | BMMapId::MarshmallowMaze if pos.x.hypot(pos.z) > 4.2 => {
            SurfacePhysicsProfile {
                friction: 0.95,
                speed_mult: 0.58,
                jump_mult: 0.75,
                conveyor_vel: Vector3::zeros(),
            }
        }
        _ => SurfacePhysicsProfile::default(),
    }
}

/// Compute next frame's horizontal velocity with acceleration, braking inertia,
/// airborne control damping, and low-friction surface (ice) slip while preserving
/// vertical velocity and avoiding instant cancellation of high knockback.
pub fn compute_inertial_velocity(
    current: Vector3<f32>,
    desired: Vector3<f32>,
    is_grounded: bool,
    surface_friction: f32,
    dt: f32,
) -> Vector3<f32> {
    let cur_xz = Vector3::new(current.x, 0.0, current.z);
    let des_xz = Vector3::new(desired.x, 0.0, desired.z);
    let mut base_rate = if !is_grounded {
        AIR_ACCEL
    } else if des_xz.magnitude_squared() < 0.01 {
        GROUND_DECEL
    } else {
        GROUND_ACCEL
    };

    if is_grounded && surface_friction < ICE_FRICTION_THRESHOLD {
        base_rate *= ICE_CONTROL_MULT;
    }

    let max_step = (base_rate * dt).max(0.0);
    let delta = des_xz - cur_xz;
    let delta_mag = delta.magnitude();
    let applied = if delta_mag > max_step && delta_mag > 1e-6 {
        delta * (max_step / delta_mag)
    } else {
        delta
    };

    Vector3::new(cur_xz.x + applied.x, current.y, cur_xz.z + applied.z)
}

/// Surface-aware variant of `compute_inertial_velocity` that applies grounded
/// speed scaling (e.g., sticky slime/mud) and conveyor belt drift velocity.
pub fn compute_inertial_velocity_with_surface(
    current: Vector3<f32>,
    desired: Vector3<f32>,
    is_grounded: bool,
    profile: SurfacePhysicsProfile,
    dt: f32,
) -> Vector3<f32> {
    if !is_grounded {
        return compute_inertial_velocity(current, desired, false, profile.friction, dt);
    }
    let effective_desired = Vector3::new(
        desired.x * profile.speed_mult + profile.conveyor_vel.x,
        0.0,
        desired.z * profile.speed_mult + profile.conveyor_vel.z,
    );
    compute_inertial_velocity(current, effective_desired, true, profile.friction, dt)
}

/// Weight class of a plushie — affects knockback resistance, jump height, and throw difficulty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeightClass {
    Light,  // Nhảy cao hơn, bay xa hơn khi bị đánh, dễ bị vác ném hơn
    Medium, // Cân bằng
    Heavy,  // Nhảy thấp hơn, bay ít hơn khi bị đánh, khó bị vác ném hơn
}

/// Knockback multiplier per weight class (index by WeightClass as usize).
/// Light = 1.3x knockback, Medium = 1.0x, Heavy = 0.7x.
pub const WEIGHT_KNOCKBACK_MULT: [f32; 3] = [1.3, 1.0, 0.7];

/// Jump multiplier per weight class (index by WeightClass as usize).
/// Light jumps higher, Heavy jumps lower.
pub const WEIGHT_JUMP_MULT: [f32; 3] = [1.2, 1.0, 0.85];

/// Throw difficulty multiplier per weight class.
/// Higher = harder to throw (requires more spin/force).
pub const WEIGHT_THROW_MULT: [f32; 3] = [0.72, 1.0, 1.55];

/// Dizzy accumulation multiplier per weight class (index by WeightClass as usize).
/// Light = 1.12x dizzy, Medium = 1.0x, Heavy = 0.85x.
pub const WEIGHT_DIZZY_MULT: [f32; 3] = [1.12, 1.0, 0.85];

mod json_value_codec {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(val: &serde_json::Value, ser: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if ser.is_human_readable() {
            val.serialize(ser)
        } else {
            let s = serde_json::to_string(val).map_err(serde::ser::Error::custom)?;
            s.serialize(ser)
        }
    }

    pub fn deserialize<'de, D>(de: D) -> std::result::Result<serde_json::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        if de.is_human_readable() {
            serde_json::Value::deserialize(de)
        } else {
            let s = String::deserialize(de)?;
            serde_json::from_str(&s).map_err(serde::de::Error::custom)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapArenaConfig {
    pub half_extents: [f32; 3],
    pub floor_y: f32,
    pub friction: f32,
    pub restitution: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapHazardConfig {
    #[serde(rename = "type")]
    pub hazard_type: String,
    pub position: [f32; 3],
    #[serde(with = "json_value_codec")]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapConfig {
    pub id: String,
    pub name: String,
    pub arena: MapArenaConfig,
    pub hazards: Vec<MapHazardConfig>,
    pub spawn_points: Vec<[f32; 3]>,
}

pub fn load_map_config(map_id: &BMMapId) -> MapConfig {
    let json = match map_id {
        BMMapId::SteamingDimsumTable => {
            include_str!("../../maps/steaming_dimsum_table.json")
        }
        BMMapId::FloatingDuckyTub => {
            include_str!("../../maps/floating_ducky_tub.json")
        }
        BMMapId::GummySpringBox => {
            include_str!("../../maps/gummy_spring_box.json")
        }
        BMMapId::TetCandyTray => {
            include_str!("../../maps/tet_candy_tray.json")
        }
        BMMapId::BobaMilkTeaFactory => {
            include_str!("../../maps/boba_milk_tea_factory.json")
        }
        BMMapId::ToyTrainStation => {
            include_str!("../../maps/toy_train_station.json")
        }
        BMMapId::VelvetValley => {
            include_str!("../../maps/velvet_valley.json")
        }
        BMMapId::SweetCanyon => {
            include_str!("../../maps/sweet_canyon.json")
        }
        BMMapId::MarshmallowMaze => {
            include_str!("../../maps/marshmallow_maze.json")
        }
        BMMapId::GummyPlains => {
            include_str!("../../maps/gummy_plains.json")
        }
        BMMapId::CottonPeaks => {
            include_str!("../../maps/cotton_peaks.json")
        }
        BMMapId::BouncyArena => {
            include_str!("../../maps/bouncy_arena.json")
        }
    };
    serde_json::from_str(json).unwrap_or_else(|_| MapConfig {
        id: "default".into(),
        name: "Default Arena".into(),
        arena: MapArenaConfig {
            half_extents: [6.0, 0.5, 4.0],
            floor_y: 0.0,
            friction: 0.6,
            restitution: 0.1,
        },
        hazards: vec![],
        spawn_points: vec![
            [-4.5, 1.0, -2.5],
            [4.5, 1.0, -2.5],
            [-4.5, 1.0, 2.5],
            [4.5, 1.0, 2.5],
            [-2.0, 1.0, -2.8],
            [2.0, 1.0, -2.8],
            [-2.0, 1.0, 2.8],
            [2.0, 1.0, 2.8],
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroundItemPhysics {
    pub id: Uuid,
    pub item_type: String,
    pub body_handle: RigidBodyHandle,
    pub collider_handle: ColliderHandle,
    pub held_by: Option<Uuid>,
    pub hold_joint: Option<ImpulseJointHandle>,
    pub state: String,
    pub fuse_timer: Option<f32>,
    pub durability: u32,
    pub max_durability: u32,
    pub ammo_cooldown: f32,
    pub owner_id: Option<Uuid>,
    pub is_projectile: bool,
    pub projectile_vel: Option<Vector3<f32>>,
    pub lifetime: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HazardPhysics {
    pub id: Uuid,
    pub hazard_type: String,
    pub body_handle: Option<RigidBodyHandle>,
    pub collider_handle: Option<ColliderHandle>,
    pub origin: Vector3<f32>,
    pub position: Vector3<f32>,
    pub rotation: UnitQuaternion<f32>,
    pub scale: Vector3<f32>,
    pub active: bool,
    pub timer: f32,
    #[serde(with = "json_value_codec")]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhostPhysics {
    pub id: Uuid,
    pub player_id: Uuid,
    pub position: Vector3<f32>,
    pub velocity: Vector3<f32>,
    pub haunt_cooldown: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SimEvent {
    PhaseChange {
        from: BMPhase,
        to: BMPhase,
        round_number: u32,
    },
    RoundEnd {
        round_number: u32,
        winner_id: Option<Uuid>,
        podium: Vec<PodiumEntry>,
    },
    MatchEnd {
        winner_id: Option<Uuid>,
        podium: Vec<PodiumEntry>,
    },
    ChaosCard {
        id: String,
        name: String,
        duration: f32,
    },
    SkillTriggered {
        player_id: Uuid,
        plushie_type: String,
        position: [f32; 3],
        look_yaw: f32,
    },
    ItemSpawned {
        item_id: Uuid,
        item_type: String,
        position: [f32; 3],
    },
    ItemPickedUp {
        item_id: Uuid,
        item_type: String,
        player_id: Uuid,
    },
    ItemUsed {
        item_id: Uuid,
        item_type: String,
        player_id: Option<Uuid>,
        position: [f32; 3],
    },
    GhostHaunt {
        ghost_id: Uuid,
        player_id: Uuid,
        target_player_id: Option<Uuid>,
        position: [f32; 3],
    },
    HitPause {
        duration_ms: f32,
        attacker_id: Uuid,
        victim_id: Uuid,
        intensity: f32,
    },
    ScreenShake {
        intensity: f32,
        duration_ms: f32,
        falloff: f32,
        epicenter: [f32; 3],
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub tick: u32,
    pub phase: BMPhase,
    pub mode: BMGameMode,
    pub map_id: BMMapId,
    pub round_number: u32,
    pub round_time_remaining: f32,
    pub players: BTreeMap<Uuid, PlayerSnapshot>,
    pub hazards: Vec<HazardSnapshot>,
    pub ground_items: Vec<GroundItemSnapshot>,
    pub ghosts: Vec<GhostSnapshot>,
    pub podium: Vec<PodiumEntry>,
    pub winner_id: Option<Uuid>,
    pub team_mode: bool,
    pub safe_color: Option<String>,
    pub safe_icon: Option<String>,
    pub tile_grid: Option<Vec<Vec<String>>>,
    pub giant_candy: Option<GiantCandySnapshot>,
    pub team_scores: [u32; 2],
    pub knockout_zone: Option<KnockoutZoneSnapshot>,
    pub active_chaos_card: Option<String>,
    pub party_cup_standings: Vec<PartyCupStanding>,
}

#[derive(Debug, Error)]
pub enum SimError {
    #[error("Player not found: {0}")]
    PlayerNotFound(Uuid),
    #[error("Physics error: {0}")]
    Physics(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] bincode::Error),
    #[error("Invalid state transition")]
    InvalidStateTransition,
    #[error("UUID error: {0}")]
    UuidError(#[from] uuid::Error),
    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),
}

pub type SimResult<T> = std::result::Result<T, SimError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChaosCardEffect {
    pub id: String,
    pub name: String,
    pub duration: f32,
    pub effect_type: ChaosEffectType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChaosEffectType {
    LowGravity,
    GiantPlushies,
    IceFloor,
    BombRain,
    TurboStamina,
}

#[derive(Default)]
struct DeterministicContactCollector {
    events: Mutex<Vec<(ColliderHandle, ColliderHandle, f32)>>,
}

impl DeterministicContactCollector {
    fn drain_sorted(&self) -> Vec<(ColliderHandle, ColliderHandle, f32)> {
        let mut drained = {
            let mut guard = self.events.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *guard)
        };
        drained.sort_by(|a, b| {
            a.0.into_raw_parts()
                .cmp(&b.0.into_raw_parts())
                .then_with(|| a.1.into_raw_parts().cmp(&b.1.into_raw_parts()))
        });
        drained
    }
}

impl EventHandler for DeterministicContactCollector {
    fn handle_collision_event(
        &self,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        _event: CollisionEvent,
        _contact_pair: Option<&ContactPair>,
    ) {
    }

    fn handle_contact_force_event(
        &self,
        dt: Real,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        contact_pair: &ContactPair,
        total_force_magnitude: Real,
    ) {
        let impulse = total_force_magnitude * dt;
        if impulse > 0.35 {
            if let Ok(mut guard) = self.events.lock() {
                guard.push((contact_pair.collider1, contact_pair.collider2, impulse));
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub rigid_body_set: RigidBodySet,
    pub collider_set: ColliderSet,
    pub impulse_joint_set: ImpulseJointSet,
    pub multibody_joint_set: MultibodyJointSet,
    pub island_manager: IslandManager,
    pub broad_phase: DefaultBroadPhase,
    pub narrow_phase: NarrowPhase,
    pub players: BTreeMap<Uuid, PlayerPhysics>,
    pub ground_items: BTreeMap<Uuid, GroundItemPhysics>,
    pub hazards: BTreeMap<Uuid, HazardPhysics>,
    pub ghosts: BTreeMap<Uuid, GhostPhysics>,
    pub arena_floor_collider: Option<ColliderHandle>,
    pub arena_floor_body: Option<RigidBodyHandle>,
    pub tick: u32,
    pub phase: BMPhase,
    pub mode: BMGameMode,
    pub active_mode: BMGameMode,
    pub team_mode: bool,
    pub round_number: u32,
    pub max_rounds: u32,
    pub win_target: u32,
    pub round_timer: f32,
    pub round_duration: f32,
    pub map_id: BMMapId,
    pub map_config: MapConfig,
    pub rng_seed: [u8; 32],
    pub rng_word_pos: u128,
    pub chaos_cards: Vec<ChaosCardEffect>,
    pub active_chaos_card: Option<ChaosCardEffect>,
    pub chaos_card_timer: f32,
    pub next_chaos_card_timer: f32,
    pub item_spawn_timer: f32,
    pub gravity: Vector3<f32>,
    pub hit_pause_timer: f32,
    #[serde(default)]
    pub mutators: MutatorConfig,
    pub base_floor_friction: f32,
    pub saved_floor_friction: Option<f32>,
    pub next_player_slot: u32,
    pub color_rush: ColorRushState,
    pub candy_rush: CandyRushState,
    pub knockout_zone: Option<KnockoutZoneSnapshot>,
    pub party_cup: PartyCupState,
    pub bot_difficulties: BTreeMap<Uuid, BotDifficulty>,
    pub tether_pulls: Vec<TetherPull>,
}

pub struct BMWorld {
    physics_pipeline: PhysicsPipeline,
    gravity: Vector3<f32>,
    integration_parameters: IntegrationParameters,
    island_manager: IslandManager,
    broad_phase: DefaultBroadPhase,
    narrow_phase: NarrowPhase,
    impulse_joint_set: ImpulseJointSet,
    multibody_joint_set: MultibodyJointSet,
    ccd_solver: CCDSolver,
    query_pipeline: QueryPipeline,
    physics_hooks: (),
    contact_collector: DeterministicContactCollector,

    rigid_body_set: RigidBodySet,
    collider_set: ColliderSet,

    players: BTreeMap<Uuid, PlayerPhysics>,
    ground_items: BTreeMap<Uuid, GroundItemPhysics>,
    hazards: BTreeMap<Uuid, HazardPhysics>,
    ghosts: BTreeMap<Uuid, GhostPhysics>,

    arena_floor_collider: Option<ColliderHandle>,
    arena_floor_body: Option<RigidBodyHandle>,

    tick: u32,
    phase: BMPhase,
    mode: BMGameMode,
    active_mode: BMGameMode,
    team_mode: bool,
    solo_practice: bool,
    round_number: u32,
    max_rounds: u32,
    win_target: u32,
    round_timer: f32,
    round_duration: f32,
    map_id: BMMapId,
    map_config: MapConfig,
    rng: ChaCha8Rng,
    chaos_cards: Vec<ChaosCardEffect>,
    active_chaos_card: Option<ChaosCardEffect>,
    chaos_card_timer: f32,
    next_chaos_card_timer: f32,
    item_spawn_timer: f32,
    base_floor_friction: f32,
    saved_floor_friction: Option<f32>,
    next_player_slot: u32,
    color_rush: ColorRushState,
    candy_rush: CandyRushState,
    knockout_zone: Option<KnockoutZoneSnapshot>,
    party_cup: PartyCupState,
    bot_difficulties: BTreeMap<Uuid, BotDifficulty>,
    tether_pulls: Vec<TetherPull>,
    spectator_targets: BTreeMap<Uuid, Uuid>,
    pending_events: Vec<SimEvent>,
    hit_pause_timer: f32,
    mutators: MutatorConfig,
    position_history: std::collections::VecDeque<(u32, BTreeMap<Uuid, Vector3<f32>>)>,
}

impl BMWorld {
    fn default_integration_parameters() -> IntegrationParameters {
        IntegrationParameters {
            dt: FIXED_TIMESTEP,
            contact_damping_ratio: 0.2,
            max_ccd_substeps: 4,
            ..IntegrationParameters::default()
        }
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn new(map_id: BMMapId, max_rounds: u32, round_duration: f32, seed: u64) -> Self {
        Self::new_with_mode(
            BMGameMode::PlushieKnockout,
            map_id,
            max_rounds,
            round_duration,
            seed,
            false,
        )
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn new_with_mode(
        mode: BMGameMode,
        map_id: BMMapId,
        max_rounds: u32,
        round_duration: f32,
        seed: u64,
        team_mode: bool,
    ) -> Self {
        let (active_mode, resolved_map_id) = if mode == BMGameMode::PartyCup {
            PartyCupState::stage_mode_and_map(0)
        } else {
            (mode, map_id)
        };
        let effective_team_mode = team_mode || active_mode == BMGameMode::GummyCandyRush;
        let map_config = load_map_config(&resolved_map_id);
        let base_floor_friction = map_config.arena.friction;
        let gravity = Vector3::new(0.0, -9.81, 0.0);

        let mut world = Self {
            physics_pipeline: PhysicsPipeline::new(),
            gravity,
            integration_parameters: Self::default_integration_parameters(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            impulse_joint_set: ImpulseJointSet::new(),
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            query_pipeline: QueryPipeline::new(),
            physics_hooks: (),
            contact_collector: DeterministicContactCollector::default(),
            rigid_body_set: RigidBodySet::new(),
            collider_set: ColliderSet::new(),
            players: BTreeMap::new(),
            ground_items: BTreeMap::new(),
            hazards: BTreeMap::new(),
            ghosts: BTreeMap::new(),
            arena_floor_collider: None,
            arena_floor_body: None,
            tick: 0,
            phase: BMPhase::Lobby,
            mode,
            active_mode,
            team_mode: effective_team_mode,
            solo_practice: false,
            round_number: 0,
            max_rounds,
            win_target: max_rounds.max(1),
            round_timer: 0.0,
            round_duration,
            map_id: resolved_map_id,
            map_config,
            rng: ChaCha8Rng::seed_from_u64(seed),
            chaos_cards: Self::default_chaos_cards(),
            active_chaos_card: None,
            chaos_card_timer: 0.0,
            next_chaos_card_timer: 25.0,
            item_spawn_timer: 5.0,
            base_floor_friction,
            saved_floor_friction: None,
            next_player_slot: 0,
            color_rush: ColorRushState::default(),
            candy_rush: CandyRushState::default(),
            knockout_zone: None,
            party_cup: PartyCupState::default(),
            bot_difficulties: BTreeMap::new(),
            tether_pulls: Vec::new(),
            spectator_targets: BTreeMap::new(),
            pending_events: Vec::new(),
            hit_pause_timer: 0.0,
            mutators: MutatorConfig::default(),
            position_history: std::collections::VecDeque::with_capacity(64),
        };

        world.setup_arena();
        world.setup_mode_objects();
        world.query_pipeline.update(&world.collider_set);
        world
    }

    pub fn set_mutators(&mut self, mutators: MutatorConfig) {
        self.mutators = mutators;
        self.gravity = Vector3::new(0.0, -9.81 * mutators.gravity_scale(), 0.0);
    }

    pub fn mutators(&self) -> MutatorConfig {
        self.mutators
    }

    /// Phase 8.2: Lag-compensation server rewind lookup (up to 60 ticks / 1.0s history).
    pub fn rewind_player_position(
        &self,
        player_id: Uuid,
        target_tick: u32,
    ) -> Option<Vector3<f32>> {
        self.position_history
            .iter()
            .min_by_key(|(t, _)| t.abs_diff(target_tick))
            .and_then(|(_, map)| map.get(&player_id).copied())
    }

    fn record_position_history(&mut self) {
        const MAX_REWIND_TICKS: usize = 60;
        let mut frame = BTreeMap::new();
        for (pid, p) in &self.players {
            if let Some(body) = self.rigid_body_set.get(p.body_handle) {
                frame.insert(*pid, *body.translation());
            }
        }
        if self.position_history.len() >= MAX_REWIND_TICKS {
            self.position_history.pop_front();
        }
        self.position_history.push_back((self.tick, frame));
    }

    /// Phase 4.6: Launch a player's currently held weapon/item along a ballistic projectile arc.
    pub fn throw_held_weapon(&mut self, player_id: Uuid) -> SimResult<Option<Uuid>> {
        let Some((held_id, joint_handle, look_yaw)) =
            self.players.get_mut(&player_id).and_then(|p| {
                let (id, jh) = p.held_item.take()?;
                Some((id, jh, p.last_look_yaw))
            })
        else {
            return Ok(None);
        };
        self.impulse_joint_set.remove(joint_handle, true);
        let fwd = forward_vec_from_yaw(look_yaw);
        let Some(item) = self.ground_items.get_mut(&held_id) else {
            return Ok(None);
        };
        let spec = projectile_arc_for_item(&item.item_type);
        let vel = compute_projectile_velocity(fwd, spec);
        item.held_by = None;
        item.owner_id = Some(player_id);
        item.state = "thrown".into();
        item.is_projectile = true;
        item.projectile_vel = Some(vel);
        item.lifetime = Some(2.5);
        if let Some(body) = self.rigid_body_set.get_mut(item.body_handle) {
            body.set_linvel(vel, true);
            let spin_axis = Vector3::new(-fwd.z, 0.25, fwd.x);
            body.set_angvel(spin_axis * spec.spin_rad_s, true);
        }
        Ok(Some(held_id))
    }

    fn next_deterministic_uuid(&mut self) -> Uuid {
        let mut bytes = [0u8; 16];
        self.rng.fill(&mut bytes);
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Uuid::from_bytes(bytes)
    }

    fn default_chaos_cards() -> Vec<ChaosCardEffect> {
        vec![
            ChaosCardEffect {
                id: "low_gravity".into(),
                name: "Low Gravity".into(),
                duration: 15.0,
                effect_type: ChaosEffectType::LowGravity,
            },
            ChaosCardEffect {
                id: "giant_plushies".into(),
                name: "Giant Plushies".into(),
                duration: 20.0,
                effect_type: ChaosEffectType::GiantPlushies,
            },
            ChaosCardEffect {
                id: "ice_floor".into(),
                name: "Ice Floor".into(),
                duration: 15.0,
                effect_type: ChaosEffectType::IceFloor,
            },
            ChaosCardEffect {
                id: "bomb_rain".into(),
                name: "Bomb Rain".into(),
                duration: 20.0,
                effect_type: ChaosEffectType::BombRain,
            },
            ChaosCardEffect {
                id: "turbo_stamina".into(),
                name: "Turbo Stamina".into(),
                duration: 15.0,
                effect_type: ChaosEffectType::TurboStamina,
            },
        ]
    }

    fn setup_arena(&mut self) {
        let map_config = self.map_config.clone();
        let half = Vector3::new(
            map_config.arena.half_extents[0],
            map_config.arena.half_extents[1],
            map_config.arena.half_extents[2],
        );
        let floor_y = map_config.arena.floor_y;
        let has_tilt_platform = map_config
            .hazards
            .iter()
            .any(|h| h.hazard_type == "tilt_platform")
            && self.active_mode != BMGameMode::ColorRush;

        let floor_center = Vector3::new(0.0, floor_y - half.y, 0.0);
        let floor_body = if has_tilt_platform {
            RigidBodyBuilder::kinematic_position_based()
                .translation(floor_center)
                .build()
        } else {
            RigidBodyBuilder::fixed().translation(floor_center).build()
        };
        let floor_handle = self.rigid_body_set.insert(floor_body);
        self.arena_floor_body = Some(floor_handle);

        let floor_groups = if self.active_mode == BMGameMode::ColorRush {
            InteractionGroups::none()
        } else {
            arena_collision_groups()
        };
        let floor_builder = if self.active_mode != BMGameMode::ColorRush
            && is_cylindrical_knockout_map(self.map_id)
        {
            let radius = half.x.max(half.z);
            ColliderBuilder::cylinder(half.y, radius)
        } else {
            ColliderBuilder::cuboid(half.x, half.y, half.z)
        };
        let floor_collider = floor_builder
            .friction(map_config.arena.friction)
            .restitution(map_config.arena.restitution)
            .collision_groups(floor_groups)
            .build();
        let floor_collider_handle = self.collider_set.insert_with_parent(
            floor_collider,
            floor_handle,
            &mut self.rigid_body_set,
        );
        self.arena_floor_collider = Some(floor_collider_handle);

        for h in &map_config.hazards {
            let hazard_id = self.next_deterministic_uuid();
            let built = build_hazard_physics(
                hazard_id,
                h,
                &map_config.arena,
                floor_handle,
                floor_collider_handle,
                &mut self.rigid_body_set,
                &mut self.collider_set,
            );
            self.hazards.insert(hazard_id, built);
        }
    }

    fn setup_mode_objects(&mut self) {
        self.clear_color_rush_tiles();
        self.knockout_zone = None;

        match self.active_mode {
            BMGameMode::ColorRush => {
                self.build_color_rush_tiles();
            }
            BMGameMode::GummyCandyRush => {
                self.team_mode = true;
                self.candy_rush.configure_baskets(
                    self.map_config.arena.half_extents[0],
                    self.map_config.arena.floor_y,
                );
                self.candy_rush.team_scores = [0, 0];
                self.ensure_giant_candy_spawned();
                let ids: Vec<Uuid> = self.players.keys().copied().collect();
                for (idx, pid) in ids.into_iter().enumerate() {
                    if let Some(p) = self.players.get_mut(&pid) {
                        if p.team_id.is_none() {
                            p.team_id = Some((idx % 2) as u8);
                        }
                    }
                }
            }
            BMGameMode::PlushieKnockout | BMGameMode::PartyCup => {
                self.knockout_zone = Some(initial_knockout_zone(
                    self.map_config.arena.half_extents,
                    self.map_config.arena.floor_y,
                ));
            }
        }
    }

    fn clear_color_rush_tiles(&mut self) {
        let tiles = std::mem::take(&mut self.color_rush.tiles);
        for tile in tiles.into_values() {
            self.rigid_body_set.remove(
                tile.body_handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
        }
        self.color_rush.safe_color = None;
        self.color_rush.safe_icon = None;
        self.color_rush.cycle_timer = 0.0;
        self.color_rush.is_dropped = false;
    }

    fn build_color_rush_tiles(&mut self) {
        let half_x = self.map_config.arena.half_extents[0];
        let half_z = self.map_config.arena.half_extents[2];
        let floor_y = self.map_config.arena.floor_y;
        let tile_w = (half_x * 2.0) / COLOR_RUSH_COLS as f32;
        let tile_d = (half_z * 2.0) / COLOR_RUSH_ROWS as f32;
        let tile_hy = 0.25;

        for r in 0..COLOR_RUSH_ROWS {
            for c in 0..COLOR_RUSH_COLS {
                let x = -half_x + (c as f32 + 0.5) * tile_w;
                let z = -half_z + (r as f32 + 0.5) * tile_d;
                let origin = Vector3::new(x, floor_y - tile_hy, z);
                let body = RigidBodyBuilder::kinematic_position_based()
                    .translation(origin)
                    .build();
                let body_handle = self.rigid_body_set.insert(body);
                let col = ColliderBuilder::cuboid(tile_w * 0.49, tile_hy, tile_d * 0.49)
                    .friction(self.map_config.arena.friction)
                    .restitution(self.map_config.arena.restitution)
                    .collision_groups(arena_collision_groups())
                    .build();
                let collider_handle = self.collider_set.insert_with_parent(
                    col,
                    body_handle,
                    &mut self.rigid_body_set,
                );
                let color_idx = self.rng.gen_range(0..COLOR_RUSH_PALETTE.len());
                self.color_rush.tiles.insert(
                    (r, c),
                    ColorTile {
                        row: r,
                        col: c,
                        body_handle,
                        collider_handle,
                        color: COLOR_RUSH_PALETTE[color_idx].0.to_string(),
                        origin,
                        dropped: false,
                    },
                );
            }
        }
        self.assign_new_color_rush_round();
    }

    fn assign_new_color_rush_round(&mut self) {
        for tile in self.color_rush.tiles.values_mut() {
            let color_idx = self.rng.gen_range(0..COLOR_RUSH_PALETTE.len());
            tile.color = COLOR_RUSH_PALETTE[color_idx].0.to_string();
            tile.dropped = false;
            if let Some(body) = self.rigid_body_set.get_mut(tile.body_handle) {
                body.set_next_kinematic_translation(tile.origin);
                body.set_translation(tile.origin, true);
            }
            if let Some(col) = self.collider_set.get_mut(tile.collider_handle) {
                col.set_collision_groups(arena_collision_groups());
            }
        }
        let safe_idx = self.rng.gen_range(0..COLOR_RUSH_PALETTE.len());
        let (safe_color, safe_icon) = COLOR_RUSH_PALETTE[safe_idx];
        // Guarantee at least one cluster of safe tiles exists.
        if !self
            .color_rush
            .tiles
            .values()
            .any(|t| t.color == safe_color)
        {
            if let Some(tile) = self.color_rush.tiles.get_mut(&(3, 5)) {
                tile.color = safe_color.to_string();
            }
        }
        self.color_rush.safe_color = Some(safe_color.to_string());
        self.color_rush.safe_icon = Some(safe_icon.to_string());
        self.color_rush.cycle_timer = 0.0;
        self.color_rush.is_dropped = false;
    }

    fn rebuild_arena_for_active_mode(&mut self) {
        self.clear_color_rush_tiles();
        let old_hazards = std::mem::take(&mut self.hazards);
        for h in old_hazards.into_values() {
            if let Some(bh) = h.body_handle {
                if Some(bh) != self.arena_floor_body && self.rigid_body_set.get(bh).is_some() {
                    self.rigid_body_set.remove(
                        bh,
                        &mut self.island_manager,
                        &mut self.collider_set,
                        &mut self.impulse_joint_set,
                        &mut self.multibody_joint_set,
                        true,
                    );
                }
            }
        }
        if let Some(floor_bh) = self.arena_floor_body.take() {
            if self.rigid_body_set.get(floor_bh).is_some() {
                self.rigid_body_set.remove(
                    floor_bh,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
        }
        self.arena_floor_collider = None;
        self.candy_rush.giant_candy_id = None;
        self.candy_rush.last_giant_candy_snapshot = None;
        self.setup_arena();
        self.setup_mode_objects();
        self.query_pipeline.update(&self.collider_set);
    }

    pub fn set_team_mode(&mut self, team_mode: bool) {
        self.team_mode = team_mode || self.active_mode == BMGameMode::GummyCandyRush;
        if self.team_mode {
            let ids: Vec<Uuid> = self.players.keys().copied().collect();
            for (idx, pid) in ids.into_iter().enumerate() {
                if let Some(p) = self.players.get_mut(&pid) {
                    if p.team_id.is_none() {
                        p.team_id = Some((idx % 2) as u8);
                    }
                }
            }
        }
    }

    pub fn set_player_team(&mut self, player_id: Uuid, team_id: Option<u8>) -> SimResult<()> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;
        player.team_id = team_id.map(|t| t % 2);
        Ok(())
    }

    pub fn set_player_customization(
        &mut self,
        player_id: Uuid,
        plushie_type: Option<String>,
        color: Option<String>,
        accessory: Option<String>,
    ) -> SimResult<()> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;
        if let Some(pt) = plushie_type {
            if !pt.trim().is_empty() {
                player.plushie_type = pt;
            }
        }
        if color.is_some() {
            player.color = color.filter(|c| !c.trim().is_empty());
        }
        if let Some(acc) = accessory {
            player.accessory = if acc.trim().is_empty() {
                "none".to_string()
            } else {
                acc
            };
        }
        Ok(())
    }

    /// Set a player's weight class (Light/Medium/Heavy). Affects knockback, jump, throw.
    pub fn set_player_weight_class(
        &mut self,
        player_id: Uuid,
        weight_class: WeightClass,
    ) -> SimResult<()> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;
        player.weight_class = weight_class;
        Ok(())
    }

    /// Set a spectator's camera target to another player. Used for spectate mode.
    pub fn spectate_target(&mut self, spectator_id: Uuid, target_id: Uuid) -> SimResult<()> {
        if spectator_id == target_id {
            self.spectator_targets.remove(&spectator_id);
            return Ok(());
        }
        // Validate target exists and is not eliminated/ghost
        let target = self
            .players
            .get(&target_id)
            .ok_or(SimError::PlayerNotFound(target_id))?;
        if target.state == BMPlayerState::Eliminated || target.state == BMPlayerState::Ghost {
            return Err(SimError::InvalidStateTransition);
        }
        self.spectator_targets.insert(spectator_id, target_id);
        Ok(())
    }

    /// Get the spectator's current camera target, if any.
    pub fn spectator_target_for(&self, spectator_id: Uuid) -> Option<Uuid> {
        self.spectator_targets.get(&spectator_id).copied()
    }

    /// Clear a spectator's target.
    pub fn spectator_clear_target(&mut self, spectator_id: Uuid) {
        self.spectator_targets.remove(&spectator_id);
    }

    pub fn add_bot(
        &mut self,
        bot_id: Uuid,
        name: String,
        plushie_type: String,
        difficulty: BotDifficulty,
        position: Vector3<f32>,
    ) -> SimResult<()> {
        self.add_player(bot_id, name, plushie_type, false, position)?;
        if let Some(p) = self.players.get_mut(&bot_id) {
            p.is_bot = true;
        }
        self.bot_difficulties.insert(bot_id, difficulty);
        Ok(())
    }

    pub fn is_color_tile_dropped(&self, row: usize, col: usize) -> Option<bool> {
        self.color_rush.tiles.get(&(row, col)).map(|t| t.dropped)
    }

    pub fn color_rush_safe_color(&self) -> Option<&str> {
        self.color_rush.safe_color.as_deref()
    }

    pub fn apply_contact_dizzy(&mut self, player_id: Uuid, amount: f32) -> SimResult<()> {
        self.add_player_dizzy(player_id, amount);
        Ok(())
    }

    pub fn trigger_emote(&mut self, player_id: Uuid, emote_index: u8) -> SimResult<()> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;
        let clip = match emote_index {
            1 => ClipId::Emote1,
            2 => ClipId::Emote2,
            3 => ClipId::Emote3,
            4 => ClipId::Emote4,
            5 => ClipId::Emote5,
            _ => ClipId::Emote6,
        };
        player.active_clip_override = Some((clip, 0.0));
        Ok(())
    }

    pub fn add_player(
        &mut self,
        player_id: Uuid,
        name: String,
        plushie_type: String,
        is_host: bool,
        position: Vector3<f32>,
    ) -> SimResult<()> {
        if self.players.contains_key(&player_id) {
            return Err(SimError::Physics("Player already exists".into()));
        }

        let slot = self.next_player_slot;
        self.next_player_slot = self.next_player_slot.wrapping_add(1);

        let rig = RigBuilder::create_with_slot(
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            position,
            slot,
        );
        let body_handle = rig.pelvis;
        let collider_handle = rig.colliders[bone_idx::PELVIS];

        let player_physics = PlayerPhysics {
            body_handle,
            collider_handle,
            rig,
            state: BMPlayerState::Idle,
            name,
            plushie_type,
            stamina: MAX_STAMINA,
            max_stamina: MAX_STAMINA,
            score: 0,
            round_wins: 0,
            is_host,
            last_slap_time: -SLAP_COOLDOWN,
            grab_target: None,
            grab_joint: None,
            left_grab: None,
            right_grab: None,
            prev_grab_left_held: false,
            prev_grab_right_held: false,
            prev_legacy_grab_held: false,
            is_grounded: false,
            jump_cooldown: 0.0,
            dash_cooldown: 0.0,
            skill_cooldown: 0.0,
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            jump_hold_timer: 0.0,
            is_crouching: false,
            crouch_cooldown: 0.0,
            was_grounded: false,
            mash_accumulator: 0.0,
            stun_timer: 0.0,
            recovery_timer: 0.0,
            recovery_start_muscle: 1.0,
            muscle_strength: 1.0,
            dizzy: 0.0,
            ko_remaining: 0.0,
            ko_count: 0,
            invuln_timer: 0.0,
            is_blocking: false,
            roll_timer: 0.0,
            roll_cooldown: 0.0,
            last_attacker_id: None,
            dizzy_decay_delay: 0.0,
            slap_charge_time: 0.0,
            slap_was_held: false,
            next_punch_left: true,
            active_move: None,
            active_move_timer: 0.0,
            active_clip_override: None,
            freeze_timer: 0.0,
            taser_timer: 0.0,
            ledge_grab_state: LedgeGrabState::None,
            ledge_contact_normal: None,
            ledge_contact_point: None,
            ledge_hang_timer: 0.0,
            held_item: None,
            upright_correction: 1.0,
            original_scale: None,
            current_scale: 1.0,
            last_look_yaw: 0.0,
            last_processed_input_seq: 0,
            anim_time: 0.0,
            wants_climb: false,
            team_id: if self.team_mode {
                Some((slot % 2) as u8)
            } else {
                None
            },
            color: None,
            accessory: "none".to_string(),
            is_bot: false,
            weight_class: WeightClass::Medium,
            // Phase 4: Combat Depth
            combo_count: 0,
            combo_timer: 0.0,
            last_attack_time: 0.0,
            last_attack_type: None,
            parry_window_timer: 0.0,
            parry_success: false,
            exhaustion_timer: 0.0,
            is_exhausted: false,
            heavy_breathing_timer: 0.0,
            pummel_count: 0,
            pummel_timer: 0.0,
            self_collision_active: false,
        };

        self.players.insert(player_id, player_physics);
        self.query_pipeline.update(&self.collider_set);
        Ok(())
    }

    pub fn spawn_point_for_slot(&self, slot: usize) -> Vector3<f32> {
        if self.map_config.spawn_points.is_empty() {
            return Vector3::new(0.0, self.map_config.arena.floor_y + 1.0, 0.0);
        }
        let sp = self.map_config.spawn_points[slot % self.map_config.spawn_points.len()];
        Vector3::new(sp[0], sp[1], sp[2])
    }

    fn players_are_stacked(&self) -> bool {
        let positions: Vec<Vector3<f32>> = self
            .players
            .values()
            .filter_map(|p| {
                self.rigid_body_set
                    .get(p.body_handle)
                    .map(|b| *b.translation())
            })
            .collect();
        for i in 0..positions.len() {
            for j in (i + 1)..positions.len() {
                let d = positions[i] - positions[j];
                if Vector3::new(d.x, 0.0, d.z).magnitude() < 0.75 && d.y.abs() < 1.5 {
                    return true;
                }
            }
        }
        false
    }

    fn assign_distinct_spawns(&mut self, force_reposition: bool) {
        let should_reposition = force_reposition || self.players_are_stacked();
        let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
        for (idx, pid) in player_ids.into_iter().enumerate() {
            let target_pos = self.spawn_point_for_slot(idx);
            if let Some(player) = self.players.get_mut(&pid) {
                let scale = player.current_scale;
                if should_reposition {
                    player.rig.translate_cohesively(
                        &mut self.rigid_body_set,
                        target_pos,
                        true,
                        scale,
                    );
                } else {
                    for &bh in &player.rig.bones {
                        if let Some(b) = self.rigid_body_set.get_mut(bh) {
                            b.set_linvel(Vector3::zeros(), true);
                            b.set_angvel(Vector3::zeros(), true);
                        }
                    }
                }
                RigBuilder::reset_joint_motors(&player.rig, &mut self.impulse_joint_set);
                player.muscle_strength = 1.0;
                player.upright_correction = 1.0;
            }
        }
    }

    pub fn start_match(&mut self) -> SimResult<()> {
        if self.phase != BMPhase::Lobby {
            return Err(SimError::Physics("Match already started".into()));
        }
        if !self.solo_practice && self.players.len() < 2 {
            return Err(SimError::Physics("Need at least 2 players to start".into()));
        }
        self.assign_distinct_spawns(false);
        let prev = self.phase;
        self.phase = BMPhase::Countdown;
        self.round_timer = 3.0;
        self.round_number = 1;
        self.pending_events.push(SimEvent::PhaseChange {
            from: prev,
            to: BMPhase::Countdown,
            round_number: self.round_number,
        });
        Ok(())
    }

    pub fn set_win_target(&mut self, win_target: u32) {
        if win_target > 0 {
            self.win_target = win_target;
        }
    }

    pub fn set_solo_practice(&mut self, enabled: bool) {
        self.solo_practice = enabled;
    }

    pub fn win_target(&self) -> u32 {
        self.win_target
    }

    pub fn restart_match(&mut self) -> SimResult<()> {
        if self.players.len() < 2 {
            return Err(SimError::Physics(
                "Need at least 2 players to restart".into(),
            ));
        }
        for player in self.players.values_mut() {
            player.score = 0;
            player.round_wins = 0;
            player.dizzy = 0.0;
            player.ko_remaining = 0.0;
            player.ko_count = 0;
            player.invuln_timer = 0.0;
            player.is_blocking = false;
            player.roll_timer = 0.0;
            player.roll_cooldown = 0.0;
            player.last_attacker_id = None;
        }
        self.party_cup = PartyCupState::default();
        self.candy_rush.team_scores = [0, 0];
        if self.mode == BMGameMode::PartyCup {
            let (next_mode, next_map) = PartyCupState::stage_mode_and_map(0);
            self.active_mode = next_mode;
            self.map_id = next_map;
            self.map_config = load_map_config(&next_map);
            self.base_floor_friction = self.map_config.arena.friction;
            self.rebuild_arena_for_active_mode();
        }
        self.round_number = 0;
        self.restore_after_chaos_card();
        self.next_chaos_card_timer = 25.0;
        self.reset_round();
        let prev = self.phase;
        self.phase = BMPhase::Countdown;
        self.round_timer = 3.0;
        self.round_number = 1;
        self.pending_events.push(SimEvent::PhaseChange {
            from: prev,
            to: BMPhase::Countdown,
            round_number: self.round_number,
        });
        Ok(())
    }

    pub fn compute_podium(&self) -> Vec<PodiumEntry> {
        let mut entries: Vec<(Uuid, &PlayerPhysics)> =
            self.players.iter().map(|(id, p)| (*id, p)).collect();
        entries.sort_by(|(id_a, a), (id_b, b)| {
            b.round_wins
                .cmp(&a.round_wins)
                .then(b.score.cmp(&a.score))
                .then(id_a.cmp(id_b))
        });
        entries
            .into_iter()
            .enumerate()
            .map(|(idx, (id, p))| PodiumEntry {
                player_id: id,
                name: p.name.clone(),
                plushie_type: p.plushie_type.clone(),
                placement: (idx + 1) as u32,
                round_wins: p.round_wins,
                score: p.score,
                is_host: p.is_host,
                is_eliminated: p.state == BMPlayerState::Eliminated,
            })
            .collect()
    }

    pub fn remove_player(&mut self, player_id: Uuid) -> SimResult<()> {
        self.bot_difficulties.remove(&player_id);
        self.tether_pulls
            .retain(|t| t.shooter_id != player_id && t.target_id != player_id);

        // Detach any other player that was grabbing the removed player.
        let mut extra_joints = Vec::new();
        for other in self.players.values_mut() {
            if other.grab_target == Some(player_id) {
                other.grab_target = None;
                if let Some(jh) = other.grab_joint.take() {
                    extra_joints.push(jh);
                }
            }
            if other.left_grab.as_ref().is_some_and(
                |g| matches!(g.target, HandGrabTarget::PlayerLimb { player_id: tid, .. } if tid == player_id),
            ) {
                if let Some(g) = other.left_grab.take() {
                    extra_joints.push(g.joint_handle);
                }
            }
            if other.right_grab.as_ref().is_some_and(
                |g| matches!(g.target, HandGrabTarget::PlayerLimb { player_id: tid, .. } if tid == player_id),
            ) {
                if let Some(g) = other.right_grab.take() {
                    extra_joints.push(g.joint_handle);
                }
            }
        }
        for jh in extra_joints {
            self.impulse_joint_set.remove(jh, true);
        }

        if let Some(player) = self.players.remove(&player_id) {
            if let Some(joint_handle) = player.grab_joint {
                self.impulse_joint_set.remove(joint_handle, true);
            }
            if let Some(g) = player.left_grab {
                self.impulse_joint_set.remove(g.joint_handle, true);
            }
            if let Some(g) = player.right_grab {
                self.impulse_joint_set.remove(g.joint_handle, true);
            }
            if let Some((item_id, joint_handle)) = player.held_item {
                self.impulse_joint_set.remove(joint_handle, true);
                if let Some(item) = self.ground_items.get_mut(&item_id) {
                    item.held_by = None;
                    item.hold_joint = None;
                    item.state = "dropped".into();
                }
            }
            for jh in player.rig.joints {
                self.impulse_joint_set.remove(jh, true);
            }
            for bh in player.rig.bones {
                self.rigid_body_set.remove(
                    bh,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
            for ch in player.rig.colliders {
                if self.collider_set.get(ch).is_some() {
                    self.collider_set.remove(
                        ch,
                        &mut self.island_manager,
                        &mut self.rigid_body_set,
                        true,
                    );
                }
            }
            let ghost_ids: Vec<Uuid> = self
                .ghosts
                .iter()
                .filter(|(_, g)| g.player_id == player_id)
                .map(|(gid, _)| *gid)
                .collect();
            for gid in ghost_ids {
                self.ghosts.remove(&gid);
            }
        }
        self.query_pipeline.update(&self.collider_set);
        Ok(())
    }

    pub fn rigid_body_count(&self) -> usize {
        self.rigid_body_set.len()
    }

    pub fn collider_count(&self) -> usize {
        self.collider_set.len()
    }

    pub fn impulse_joint_count(&self) -> usize {
        self.impulse_joint_set.len()
    }

    pub fn arena_floor_friction(&self) -> Option<f32> {
        self.arena_floor_collider
            .and_then(|h| self.collider_set.get(h).map(|c| c.friction()))
    }

    pub fn is_player_grounded(&self, player_id: Uuid) -> Option<bool> {
        self.players.get(&player_id).map(|p| p.is_grounded)
    }

    pub fn is_player_self_collision_active(&self, player_id: Uuid) -> bool {
        self.players
            .get(&player_id)
            .map(|p| p.self_collision_active)
            .unwrap_or(false)
    }

    pub fn player_bone_velocities(
        &self,
        player_id: Uuid,
        bone_index: usize,
    ) -> Option<(Vector3<f32>, Vector3<f32>)> {
        let player = self.players.get(&player_id)?;
        let bh = *player.rig.bones.get(bone_index)?;
        let body = self.rigid_body_set.get(bh)?;
        Some((*body.linvel(), *body.angvel()))
    }

    /// Enable or disable collision (including self-collision) for a player's rig.
    /// When enabled: full collision including self-collision
    /// When disabled: collision with world but no self-collision (ghost mode)
    pub fn set_player_collision_enabled(&mut self, player_id: Uuid, enabled: bool) -> Option<()> {
        let player = self.players.get_mut(&player_id)?;
        player
            .rig
            .set_collision_enabled(&mut self.collider_set, enabled);
        Some(())
    }

    /// Revive a previously eliminated/ghost player by resetting state to Idle
    /// and restoring muscle strength.
    pub fn revive_player(&mut self, player_id: Uuid) -> Option<()> {
        let player = self.players.get_mut(&player_id)?;
        player.state = BMPlayerState::Idle;
        player.muscle_strength = 1.0;
        Some(())
    }

    pub fn player_ledge_state(&self, player_id: Uuid) -> Option<LedgeGrabState> {
        self.players.get(&player_id).map(|p| p.ledge_grab_state)
    }

    pub fn player_rig_positions(&self, player_id: Uuid) -> Option<Vec<[f32; 3]>> {
        let p = self.players.get(&player_id)?;
        let out = p
            .rig
            .bones
            .iter()
            .map(|&bh| {
                self.rigid_body_set
                    .get(bh)
                    .map(|b| {
                        let t = b.translation();
                        [t.x, t.y, t.z]
                    })
                    .unwrap_or([0.0, 0.0, 0.0])
            })
            .collect();
        Some(out)
    }

    /// Get the capsule height of the player's main collider (pelvis)
    pub fn get_player_capsule_height(&self, player_id: Uuid) -> Option<f32> {
        let player = self.players.get(&player_id)?;
        let collider_handle = player.rig.colliders[bone_idx::PELVIS];
        let collider = self.collider_set.get(collider_handle)?;
        match collider.shape().as_typed_shape() {
            rapier3d::geometry::TypedShape::Capsule(capsule) => Some(capsule.half_height() * 2.0),
            _ => None,
        }
    }

    pub fn hazard_physics_info(&self, hazard_type: &str) -> Option<(bool, bool)> {
        let h = self
            .hazards
            .values()
            .find(|h| h.hazard_type == hazard_type)?;
        let is_kinematic = h
            .body_handle
            .and_then(|bh| self.rigid_body_set.get(bh))
            .is_some_and(|b| b.is_kinematic());
        let is_sensor = h
            .collider_handle
            .and_then(|ch| self.collider_set.get(ch))
            .is_some_and(|c| c.is_sensor());
        Some((is_kinematic, is_sensor))
    }

    pub fn drain_events(&mut self) -> Vec<SimEvent> {
        std::mem::take(&mut self.pending_events)
    }

    pub fn process_input(&mut self, player_id: Uuid, input: &ClientInput) -> SimResult<()> {
        let (body_handle, is_ghost_mode, stun_timer, ko_remaining, freeze_t, taser_t, state) = {
            let player = self
                .players
                .get_mut(&player_id)
                .ok_or(SimError::PlayerNotFound(player_id))?;
            if input.sequence > player.last_processed_input_seq {
                player.last_processed_input_seq = input.sequence;
            }
            let is_ghost =
                player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost;
            (
                player.body_handle,
                is_ghost,
                player.stun_timer,
                player.ko_remaining,
                player.freeze_timer,
                player.taser_timer,
                player.state,
            )
        };

        if is_ghost_mode {
            self.process_ghost_input(player_id, input)?;
            return Ok(());
        }

        if ko_remaining > 0.0 {
            if input.flags.contains(BMInputFlags::MASH) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    player.ko_remaining = (player.ko_remaining - 0.16).max(0.05);
                    player.stun_timer = player.ko_remaining;
                    player.mash_accumulator += 1.0;
                }
            }
            return Ok(());
        }

        if freeze_t > 0.0 || taser_t > 0.0 {
            if input.flags.contains(BMInputFlags::MASH) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    player.freeze_timer = (player.freeze_timer - 0.14).max(0.0);
                    player.taser_timer = (player.taser_timer - 0.14).max(0.0);
                    player.mash_accumulator += 0.8;
                }
            }
            return Ok(());
        }

        if stun_timer > 0.0 || state == BMPlayerState::Ragdoll || state == BMPlayerState::Stunned {
            if input.flags.contains(BMInputFlags::MASH) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    player.stun_timer = (player.stun_timer - 0.12).max(0.0);
                    player.mash_accumulator += 1.0;
                }
            }
            return Ok(());
        }

        let mut mx = input.move_x;
        let mut mz = input.move_z;
        if mx.abs() < 1e-5 && mz.abs() < 1e-5 {
            if input.flags.contains(BMInputFlags::MOVE_LEFT) {
                mx -= 1.0;
            }
            if input.flags.contains(BMInputFlags::MOVE_RIGHT) {
                mx += 1.0;
            }
            if input.flags.contains(BMInputFlags::MOVE_FORWARD) {
                mz -= 1.0;
            }
            if input.flags.contains(BMInputFlags::MOVE_BACKWARD) {
                mz += 1.0;
            }
        }
        let move_dir = Vector3::new(mx, 0.0, mz);
        let move_dir = if move_dir.magnitude_squared() > 1.0 {
            let mut d = move_dir;
            d.normalize_mut();
            d
        } else {
            move_dir
        };

        if let Some(player) = self.players.get_mut(&player_id) {
            if input.look_yaw.is_finite() && input.look_yaw.abs() > 1e-4 {
                player.last_look_yaw = input.look_yaw;
            } else if move_dir.magnitude_squared() > 0.01 {
                player.last_look_yaw = move_dir.x.atan2(move_dir.z);
            }

            if player.ledge_grab_state == LedgeGrabState::Hang
                && (input.flags.contains(BMInputFlags::JUMP)
                    || input.flags.contains(BMInputFlags::LEDGE_GRAB)
                    || move_dir.magnitude_squared() > 0.1)
            {
                player.wants_climb = true;
            }
        }

        let is_hanging = self
            .players
            .get(&player_id)
            .map(|p| {
                matches!(
                    p.ledge_grab_state,
                    LedgeGrabState::Reach | LedgeGrabState::Hang | LedgeGrabState::Climb
                )
            })
            .unwrap_or(false);

        if !is_hanging {
            // Block (guard) & Roll dodge
            let wants_block = input.flags.contains(BMInputFlags::BLOCK);
            let mut is_rolling = false;
            if let Some(player) = self.players.get_mut(&player_id) {
                if input.flags.contains(BMInputFlags::ROLL)
                    && player.roll_cooldown <= 0.0
                    && player.stamina >= STAMINA_ROLL_COST
                {
                    player.stamina -= STAMINA_ROLL_COST;
                    player.roll_timer = ROLL_IFRAME_SECS;
                    player.invuln_timer = player.invuln_timer.max(ROLL_IFRAME_SECS);
                    player.roll_cooldown = ROLL_COOLDOWN_SECS;
                    player.is_blocking = false;
                    player.state = BMPlayerState::Dashing;
                }
                is_rolling = player.roll_timer > 0.0;
                player.is_blocking = !is_rolling && wants_block && player.stamina > 0.0;
            }

            let current_speed = if is_rolling {
                ROLL_SPEED
            } else if self.players.get(&player_id).is_some_and(|p| p.is_blocking) {
                MOVE_SPEED * 0.45
            } else if input.flags.contains(BMInputFlags::DASH) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    if player.stamina >= STAMINA_DASH_COST && player.dash_cooldown <= 0.0 {
                        player.stamina -= STAMINA_DASH_COST;
                        player.dash_cooldown = 1.0;
                        player.state = BMPlayerState::Dashing;
                        DASH_SPEED
                    } else {
                        MOVE_SPEED
                    }
                } else {
                    MOVE_SPEED
                }
            } else {
                MOVE_SPEED
            };

            // Apply crouch speed multiplier
            let current_speed = if self.players.get(&player_id).is_some_and(|p| p.is_crouching) {
                current_speed * CROUCH_SPEED_MULT
            } else {
                current_speed
            };

            let (is_grounded, spine_handle) = self
                .players
                .get(&player_id)
                .map(|p| (p.is_grounded, p.rig.spine))
                .unwrap_or((false, body_handle));
            let collider_friction = self
                .arena_floor_collider
                .and_then(|ch| self.collider_set.get(ch))
                .map(|c| c.friction())
                .unwrap_or(0.6);
            let player_pos = self
                .rigid_body_set
                .get(body_handle)
                .map(|b| *b.translation())
                .unwrap_or_else(Vector3::zeros);
            let mut surface_profile = surface_profile_for_map_at(self.map_id, player_pos);
            surface_profile.friction = surface_profile.friction.min(collider_friction);

            let target_vel = move_dir * current_speed;
            let (old_linvel, new_linvel) = {
                let body = self
                    .rigid_body_set
                    .get_mut(body_handle)
                    .ok_or(SimError::Physics("Body not found".into()))?;
                let linvel = *body.linvel();
                let next = compute_inertial_velocity_with_surface(
                    linvel,
                    target_vel,
                    is_grounded,
                    surface_profile,
                    FIXED_TIMESTEP,
                );
                body.set_linvel(next, true);
                (linvel, next)
            };

            let accel_xz = Vector3::new(
                new_linvel.x - old_linvel.x,
                0.0,
                new_linvel.z - old_linvel.z,
            );
            if accel_xz.magnitude_squared() > 1e-6 {
                let bone_handles: Option<[RigidBodyHandle; RIG_BONE_COUNT]> =
                    self.players.get(&player_id).map(|p| p.rig.bones);
                if let Some(bones) = bone_handles {
                    for &bh in &bones {
                        if bh == body_handle {
                            continue;
                        }
                        if let Some(b) = self.rigid_body_set.get_mut(bh) {
                            let lv = *b.linvel();
                            b.set_linvel(
                                Vector3::new(lv.x + accel_xz.x, lv.y, lv.z + accel_xz.z),
                                true,
                            );
                        }
                    }
                }
            }

            if is_grounded && spine_handle != body_handle && accel_xz.magnitude_squared() > 1e-5 {
                if let Some(spine_body) = self.rigid_body_set.get_mut(spine_handle) {
                    let lean_torque = Vector3::new(accel_xz.z, 0.0, -accel_xz.x) * 0.006;
                    spine_body.apply_torque_impulse(lean_torque, true);
                }
            }

            if input.flags.contains(BMInputFlags::JUMP) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    // Prevent jumping while crouching
                    if !player.is_crouching {
                        let can_jump_now = player.is_grounded && player.jump_cooldown <= 0.0;
                        let can_coyote_jump =
                            player.coyote_timer > 0.0 && player.jump_cooldown <= 0.0;

                        if can_jump_now || can_coyote_jump {
                            // Execute base jump impulse cohesively across core rig bones
                            let weight_jump = WEIGHT_JUMP_MULT[player.weight_class as usize];
                            let takeoff_vy = JUMP_IMPULSE * weight_jump * surface_profile.jump_mult;
                            if let Some(body) = self.rigid_body_set.get_mut(body_handle) {
                                let mut vel = *body.linvel();
                                vel.y = takeoff_vy;
                                body.set_linvel(vel, true);
                            }
                            for &bh in &player.rig.bones {
                                if bh == body_handle {
                                    continue;
                                }
                                if let Some(b) = self.rigid_body_set.get_mut(bh) {
                                    let mut v = *b.linvel();
                                    v.y = v.y.max(takeoff_vy * 0.80);
                                    b.set_linvel(v, true);
                                }
                            }
                            player.is_grounded = false;
                            player.jump_cooldown = 0.3;
                            player.state = BMPlayerState::Jumping;
                            player.jump_hold_timer = 0.0;
                            player.coyote_timer = 0.0;
                            player.jump_buffer_timer = 0.0;
                        } else if !player.is_grounded {
                            let cur_vy = self
                                .rigid_body_set
                                .get(body_handle)
                                .map(|b| b.linvel().y)
                                .unwrap_or(0.0);
                            if cur_vy > 0.0 && player.jump_hold_timer < MAX_JUMP_HOLD_TIME {
                                // Sustained JUMP hold boost while rising (variable jump height)
                                let boost_dv = VARIABLE_JUMP_HOLD_ACCEL
                                    * FIXED_TIMESTEP
                                    * WEIGHT_JUMP_MULT[player.weight_class as usize];
                                for &bh in &player.rig.bones {
                                    if let Some(b) = self.rigid_body_set.get_mut(bh) {
                                        let mut v = *b.linvel();
                                        v.y += boost_dv;
                                        b.set_linvel(v, true);
                                    }
                                }
                                player.jump_hold_timer += FIXED_TIMESTEP;
                            } else if cur_vy <= 0.0 {
                                // Falling airborne: buffer the jump input for landing
                                player.jump_buffer_timer = JUMP_BUFFER_TIME;
                            }
                        }
                    }
                }
            } else if let Some(player) = self.players.get_mut(&player_id) {
                if !player.is_grounded {
                    // Releasing JUMP early cuts off the variable jump hold boost
                    player.jump_hold_timer = MAX_JUMP_HOLD_TIME;
                }
            }
        }

        // Crouch handling
        if input.flags.contains(BMInputFlags::CROUCH) {
            if let Some(player) = self.players.get_mut(&player_id) {
                if player.crouch_cooldown <= 0.0 {
                    player.is_crouching = !player.is_crouching;
                    player.crouch_cooldown = CROUCH_COOLDOWN;
                    // Update capsule height based on crouch state
                    let rig = &player.rig;
                    let collider_handle = rig.colliders[bone_idx::PELVIS];
                    if let Some(col) = self.collider_set.get_mut(collider_handle) {
                        // Rebuild pelvis capsule with new height (same radius, half height when crouching)
                        let (half_height, radius) = if player.is_crouching {
                            (0.04 * CROUCH_HEIGHT_MULT, 0.15) // half height = 0.02, same radius
                        } else {
                            (0.04, 0.15) // Full chibi pelvis height
                        };
                        let new_capsule = SharedShape::capsule_y(half_height, radius);
                        col.set_shape(new_capsule);
                    }
                }
            }
        }

        // Combat moveset (7 moves + 12 weapons / gadgets)
        self.handle_combat_input(player_id, body_handle, input.flags)?;

        // 2-hand independent grab & release + legacy GRAB
        self.handle_grab_input(player_id, body_handle, input.flags)?;

        if input.flags.contains(BMInputFlags::THROW) {
            let has_grab_target = self.players.get(&player_id).is_some_and(|p| {
                p.grab_target.is_some() || p.left_grab.is_some() || p.right_grab.is_some()
            });
            let has_held_item = self
                .players
                .get(&player_id)
                .is_some_and(|p| p.held_item.is_some());
            if has_grab_target {
                self.do_throw(player_id, body_handle)?;
            } else if has_held_item {
                self.do_throw_item(player_id, body_handle)?;
            }
        }

        if input.flags.contains(BMInputFlags::WAKE_UP) {
            self.do_wake_up_ally(player_id, body_handle)?;
        }

        if input.flags.contains(BMInputFlags::MASH) {
            if let Some(player) = self.players.get_mut(&player_id) {
                player.mash_accumulator += 1.0;
            }
        }

        if input.flags.contains(BMInputFlags::SKILL) {
            self.use_skill(player_id, body_handle, input.look_yaw)?;
        }

        if input.flags.contains(BMInputFlags::LEDGE_GRAB) {
            self.try_ledge_grab(player_id, body_handle)?;
        }

        if input.flags.contains(BMInputFlags::HAUNT) {
            self.do_haunt_with_target(player_id, None)?;
        }

        Ok(())
    }

    fn handle_combat_input(
        &mut self,
        player_id: Uuid,
        body_handle: RigidBodyHandle,
        flags: BMInputFlags,
    ) -> SimResult<()> {
        let held_kind = self
            .players
            .get(&player_id)
            .and_then(|p| p.held_item)
            .and_then(|(id, _)| self.ground_items.get(&id))
            .map(|g| classify_weapon(&g.item_type));

        let (
            cooldown,
            was_held,
            charge_time,
            is_grounded,
            is_dashing,
            combo_count,
            _combo_timer,
            last_attack_time,
        ) = {
            let p = self
                .players
                .get(&player_id)
                .ok_or(SimError::PlayerNotFound(player_id))?;
            (
                p.last_slap_time,
                p.slap_was_held,
                p.slap_charge_time,
                p.is_grounded,
                p.state == BMPlayerState::Dashing,
                p.combo_count,
                p.combo_timer,
                p.last_attack_time,
            )
        };

        // Phase 4: Perfect Parry - check before other attacks
        if flags.contains(BMInputFlags::PARRY) && cooldown <= 0.0 {
            if let Some(p) = self.players.get_mut(&player_id) {
                p.parry_window_timer = 0.15; // 150ms parry window
                p.parry_success = false;
            }
            return Ok(());
        }

        // Phase 4: Light Attack (combo starter)
        if flags.contains(BMInputFlags::LIGHT_ATTACK) && cooldown <= 0.0 {
            let p = self.players.get_mut(&player_id).unwrap();
            let now = p.anim_time; // use anim_time as current time proxy
            let is_combo = combo_count > 0 && now - last_attack_time < 0.8; // 800ms combo window
            let mv = if is_combo && combo_count == 1 {
                // Second hit: heavy punch
                if p.next_punch_left {
                    p.next_punch_left = false;
                    CombatMove::PunchLHeavy
                } else {
                    p.next_punch_left = true;
                    CombatMove::PunchRHeavy
                }
            } else if is_combo && combo_count >= 2 {
                // Third hit: finisher (heavy)
                CombatMove::PunchRHeavy
            } else {
                // First hit: light punch
                p.next_punch_left = !p.next_punch_left;
                if p.next_punch_left {
                    CombatMove::PunchL
                } else {
                    CombatMove::PunchR
                }
            };
            p.combo_count = if is_combo { combo_count + 1 } else { 1 };
            p.combo_timer = 0.8;
            p.last_attack_time = now;
            self.execute_combat_move(player_id, body_handle, mv)?;
            return Ok(());
        }

        // Phase 4: Heavy Attack (combo finisher)
        if flags.contains(BMInputFlags::HEAVY_ATTACK) && cooldown <= 0.0 {
            let mv = if combo_count > 0 {
                // Combo finisher
                CombatMove::PunchRHeavy
            } else {
                // Standalone heavy attack
                CombatMove::PunchRHeavy
            };
            self.execute_combat_move(player_id, body_handle, mv)?;
            if let Some(p) = self.players.get_mut(&player_id) {
                p.combo_count = 0;
                p.combo_timer = 0.0;
            }
            return Ok(());
        }

        // Phase 4: Heavy Attack release (charged heavy)
        // ... existing CHARGED_SLAP handling for ChargedPunch

        if flags.contains(BMInputFlags::HEADBUTT) && cooldown <= 0.0 {
            self.execute_combat_move(player_id, body_handle, CombatMove::Headbutt)?;
            return Ok(());
        }
        if flags.contains(BMInputFlags::DROPKICK) && cooldown <= 0.0 {
            self.execute_combat_move(player_id, body_handle, CombatMove::Dropkick)?;
            return Ok(());
        }
        if flags.contains(BMInputFlags::KICK) && cooldown <= 0.0 {
            self.execute_combat_move(player_id, body_handle, CombatMove::Kick)?;
            return Ok(());
        }
        if flags.contains(BMInputFlags::CHARGED_SLAP)
            && !flags.contains(BMInputFlags::SLAP)
            && cooldown <= 0.0
        {
            self.execute_combat_move(player_id, body_handle, CombatMove::ChargedPunch)?;
            return Ok(());
        }

        if flags.contains(BMInputFlags::SLAP) {
            if matches!(held_kind, Some(WeaponKind::Gadget(_))) {
                self.fire_held_gadget(player_id, body_handle)?;
                if let Some(p) = self.players.get_mut(&player_id) {
                    p.slap_was_held = true;
                }
                return Ok(());
            }

            let wants_charged = flags.contains(BMInputFlags::CHARGED_SLAP);

            if !was_held {
                if let Some(p) = self.players.get_mut(&player_id) {
                    p.slap_was_held = true;
                    p.slap_charge_time = 0.0;
                }
                if cooldown <= 0.0 {
                    let mv = if !is_grounded {
                        CombatMove::Dropkick
                    } else if is_dashing {
                        CombatMove::Headbutt
                    } else if wants_charged {
                        CombatMove::ChargedPunch
                    } else if let Some(p) = self.players.get_mut(&player_id) {
                        let left = p.next_punch_left;
                        p.next_punch_left = !left;
                        if left {
                            CombatMove::PunchL
                        } else {
                            CombatMove::PunchR
                        }
                    } else {
                        CombatMove::PunchR
                    };
                    self.execute_combat_move(player_id, body_handle, mv)?;
                }
            } else if let Some(p) = self.players.get_mut(&player_id) {
                // Holding slap - accumulate charge time
                p.slap_charge_time += FIXED_TIMESTEP;
                if p.slap_charge_time >= 0.15 {
                    p.active_move = Some(CombatMove::ChargeWindup);
                    p.active_move_timer = p.slap_charge_time;
                }
                // Phase 4: Auto-trigger charged punch after 0.6s charge (for hold-to-charge)
                // Also trigger if CHARGED_SLAP was released while SLAP held
                let auto_charge =
                    p.slap_charge_time >= 0.6 && p.active_move != Some(CombatMove::ChargedPunch);
                let charged_released =
                    was_held && !flags.contains(BMInputFlags::CHARGED_SLAP) && charge_time >= 0.6;
                if auto_charge || charged_released {
                    // Fire charged punch
                    self.execute_combat_move(player_id, body_handle, CombatMove::ChargedPunch)?;
                    // Reset charge state since we fired the charged punch
                    if let Some(p2) = self.players.get_mut(&player_id) {
                        p2.slap_was_held = false;
                        p2.slap_charge_time = 0.0;
                    }
                }
            }
        } else if was_held {
            // Slap released - check for charged punch (including CHARGED_SLAP modifier release)
            let charged_released = was_held && !flags.contains(BMInputFlags::CHARGED_SLAP);
            if (charge_time >= 0.6 || charged_released)
                && !matches!(held_kind, Some(WeaponKind::Gadget(_)))
            {
                self.execute_combat_move(player_id, body_handle, CombatMove::ChargedPunch)?;
            }
            if let Some(p) = self.players.get_mut(&player_id) {
                p.slap_was_held = false;
                p.slap_charge_time = 0.0;
            }
        }
        Ok(())
    }

    fn handle_grab_input(
        &mut self,
        player_id: Uuid,
        body_handle: RigidBodyHandle,
        flags: BMInputFlags,
    ) -> SimResult<()> {
        let want_left = flags.contains(BMInputFlags::GRAB_LEFT);
        let want_right = flags.contains(BMInputFlags::GRAB_RIGHT);
        let want_legacy = flags.contains(BMInputFlags::GRAB);

        let (prev_l, prev_r, prev_leg) = self
            .players
            .get(&player_id)
            .map(|p| {
                (
                    p.prev_grab_left_held,
                    p.prev_grab_right_held,
                    p.prev_legacy_grab_held,
                )
            })
            .unwrap_or((false, false, false));

        if prev_l && !want_left && !want_legacy && !flags.contains(BMInputFlags::THROW) {
            self.release_hand_grab(player_id, true);
        }
        if prev_r && !want_right && !want_legacy && !flags.contains(BMInputFlags::THROW) {
            self.release_hand_grab(player_id, false);
        }
        if prev_leg
            && !want_legacy
            && !want_left
            && !want_right
            && !flags.contains(BMInputFlags::THROW)
            && !flags.contains(BMInputFlags::SLAP)
        {
            self.release_hand_grab(player_id, true);
            self.release_hand_grab(player_id, false);
        }

        if want_left {
            self.try_hand_grab(player_id, body_handle, true)?;
        }
        if want_right {
            self.try_hand_grab(player_id, body_handle, false)?;
        }
        if want_legacy && !want_left && !want_right {
            let has_held = self
                .players
                .get(&player_id)
                .is_some_and(|p| p.held_item.is_some());
            let has_left = self
                .players
                .get(&player_id)
                .is_some_and(|p| p.left_grab.is_some());
            let has_right = self
                .players
                .get(&player_id)
                .is_some_and(|p| p.right_grab.is_some());

            if !has_held
                && !has_left
                && !has_right
                && self.try_pickup_item(player_id, body_handle)?
            {
                // Picked up weapon into hand.
            } else if !has_left {
                self.try_hand_grab(player_id, body_handle, true)?;
            } else if !has_right {
                self.try_hand_grab(player_id, body_handle, false)?;
            }
        }

        if let Some(p) = self.players.get_mut(&player_id) {
            p.prev_grab_left_held = want_left;
            p.prev_grab_right_held = want_right;
            p.prev_legacy_grab_held = want_legacy;
        }
        Ok(())
    }

    fn process_ghost_input(&mut self, player_id: Uuid, input: &ClientInput) -> SimResult<()> {
        let mut move_x = input.move_x;
        let mut move_z = input.move_z;
        if input.flags.contains(BMInputFlags::MOVE_LEFT) {
            move_x -= 1.0;
        }
        if input.flags.contains(BMInputFlags::MOVE_RIGHT) {
            move_x += 1.0;
        }
        if input.flags.contains(BMInputFlags::MOVE_FORWARD) {
            move_z -= 1.0;
        }
        if input.flags.contains(BMInputFlags::MOVE_BACKWARD) {
            move_z += 1.0;
        }
        let horiz = Vector3::new(move_x, 0.0, move_z);
        let horiz = if horiz.magnitude_squared() > 1.0 {
            horiz.normalize()
        } else {
            horiz
        };

        let mut vy = if input.look_pitch.is_finite() && input.look_pitch.abs() > 0.05 {
            input.look_pitch.clamp(-1.0, 1.0) * GHOST_MOVE_SPEED
        } else {
            0.0
        };
        if input.flags.contains(BMInputFlags::JUMP) {
            vy = GHOST_MOVE_SPEED * 0.75;
        } else if input.flags.contains(BMInputFlags::DASH) {
            vy = -GHOST_MOVE_SPEED * 0.75;
        }

        if let Some(ghost) = self.ghosts.values_mut().find(|g| g.player_id == player_id) {
            ghost.velocity =
                Vector3::new(horiz.x * GHOST_MOVE_SPEED, vy, horiz.z * GHOST_MOVE_SPEED);
        }

        if input.flags.contains(BMInputFlags::HAUNT) {
            self.do_haunt_with_target(player_id, None)?;
        }
        Ok(())
    }

    fn add_player_dizzy(&mut self, player_id: Uuid, amount: f32) {
        self.add_player_dizzy_from(player_id, amount, None);
    }

    fn add_player_dizzy_from(&mut self, player_id: Uuid, amount: f32, attacker_id: Option<Uuid>) {
        if amount <= 0.0 {
            return;
        }
        let mut became_ko = false;
        if let Some(player) = self.players.get_mut(&player_id) {
            if player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
                || player.ko_remaining > 0.0
                || player.invuln_timer > 0.0
            {
                return;
            }
            if let Some(aid) = attacker_id {
                player.last_attacker_id = Some(aid);
            }
            let weight_mult = WEIGHT_DIZZY_MULT[player.weight_class as usize];
            let weighted_amount = amount * weight_mult;
            let effective_amount = if player.is_blocking {
                let block_stamina_cost = weighted_amount * 0.5;
                player.stamina = (player.stamina - block_stamina_cost).max(0.0);
                if player.stamina <= 0.0 {
                    // Guard break!
                    player.is_blocking = false;
                    player.stun_timer = player.stun_timer.max(0.6);
                    player.state = BMPlayerState::Stunned;
                }
                weighted_amount * 0.30
            } else {
                weighted_amount
            };
            player.dizzy = (player.dizzy + effective_amount).clamp(0.0, 100.0);
            player.dizzy_decay_delay = DIZZY_DECAY_DELAY_SECS;
            if player.dizzy >= 100.0 {
                became_ko = true;
            }
        }
        if became_ko {
            self.enter_ko_sleep(player_id);
        }
    }

    fn enter_ko_sleep(&mut self, player_id: Uuid) {
        let (ko_duration, attacker_id) = {
            if let Some(p) = self.players.get_mut(&player_id) {
                p.ko_count = p.ko_count.saturating_add(1);
                let dur = (3.0 + (p.ko_count.saturating_sub(1) as f32) * 0.8).clamp(3.0, 6.0);
                (dur, p.last_attacker_id)
            } else {
                (3.0, None)
            }
        };
        if let Some(aid) = attacker_id {
            if aid != player_id {
                if let Some(attacker) = self.players.get_mut(&aid) {
                    attacker.score = attacker.score.saturating_add(3);
                }
            }
        }
        self.release_hand_grab(player_id, true);
        self.release_hand_grab(player_id, false);
        let dropped_item = self
            .players
            .get_mut(&player_id)
            .and_then(|p| p.held_item.take());
        if let Some((item_id, jh)) = dropped_item {
            self.impulse_joint_set.remove(jh, true);
            if let Some(item) = self.ground_items.get_mut(&item_id) {
                item.held_by = None;
                item.hold_joint = None;
                item.state = "dropped".into();
            }
        }
        if let Some(player) = self.players.get_mut(&player_id) {
            player.dizzy = 100.0;
            player.ko_remaining = ko_duration;
            player.stun_timer = ko_duration;
            player.is_blocking = false;
            player.muscle_strength = 0.0;
            player.upright_correction = 0.0;
            player.state = BMPlayerState::Ragdoll;
            player.active_move = None;
            player.active_clip_override = None;
        }
    }

    fn execute_combat_move(
        &mut self,
        attacker_id: Uuid,
        attacker_body: RigidBodyHandle,
        mv: CombatMove,
    ) -> SimResult<()> {
        let attacker_pos = *self
            .rigid_body_set
            .get(attacker_body)
            .ok_or(SimError::Physics("Attacker body missing".into()))?
            .translation();
        let (look_yaw, attacker_team, held_item_id) = self
            .players
            .get(&attacker_id)
            .map(|p| (p.last_look_yaw, p.team_id, p.held_item.map(|(id, _)| id)))
            .unwrap_or((0.0, None, None));

        let held_item_type = held_item_id
            .and_then(|id| self.ground_items.get(&id))
            .map(|it| it.item_type.clone());
        let melee_spec =
            held_item_type
                .as_deref()
                .and_then(|item_type| match classify_weapon(item_type) {
                    WeaponKind::Melee(spec) => Some(spec),
                    _ => None,
                });
        let combo_step = self
            .players
            .get(&attacker_id)
            .map(|p| p.combo_count.saturating_sub(1) as usize)
            .unwrap_or(0);
        let is_heavy_move = matches!(
            mv,
            CombatMove::ChargedPunch | CombatMove::PunchLHeavy | CombatMove::PunchRHeavy
        );
        let json_weapon_attack = held_item_type
            .as_deref()
            .and_then(|t| resolve_weapon_attack(t, combo_step, is_heavy_move));

        let (range, force, lift_y, dizzy_gain, pull_force, deflects) =
            if let Some(spec) = melee_spec {
                let mult = if mv == CombatMove::ChargedPunch {
                    1.3
                } else {
                    1.0
                };
                let (j_range, j_dmg_mult, j_kb_mult) = json_weapon_attack
                    .map(|a| (a.range.max(spec.range), a.damage_mult, a.knockback_mult))
                    .unwrap_or((spec.range, 1.0, 1.0));
                (
                    j_range,
                    SLAP_IMPULSE * spec.force_mult * mult * j_kb_mult,
                    spec.lift_y,
                    spec.dizzy * mult * j_dmg_mult,
                    spec.pull_force,
                    spec.deflects_projectiles,
                )
            } else {
                match mv {
                    CombatMove::ChargedPunch => (2.25, SLAP_IMPULSE * 1.95, 3.6, 52.0, 0.0, false),
                    CombatMove::Dropkick => (2.20, SLAP_IMPULSE * 1.65, 3.2, 42.0, 0.0, false),
                    CombatMove::Headbutt => (2.05, SLAP_IMPULSE * 1.45, 2.4, 38.0, 0.0, false),
                    CombatMove::Kick => (2.0, SLAP_IMPULSE * 1.25, 1.8, 22.0, 0.0, false),
                    CombatMove::PunchLHeavy | CombatMove::PunchRHeavy => {
                        (1.75, SLAP_IMPULSE * 1.35, 1.6, 18.0, 0.0, false)
                    }
                    CombatMove::ThrowF
                    | CombatMove::ThrowB
                    | CombatMove::ThrowU
                    | CombatMove::ThrowD => (1.7, SLAP_IMPULSE * 1.1, 1.2, 20.0, 5.0, false),
                    CombatMove::Pummel => (1.0, SLAP_IMPULSE * 0.5, 0.5, 5.0, 0.0, false),
                    CombatMove::Parry => (0.0, 0.0, 0.0, 0.0, 0.0, true),
                    _ => (1.85, SLAP_IMPULSE * 1.05, 1.7, 20.0, 0.0, false),
                }
            };

        let fwd = forward_vec_from_yaw(look_yaw);
        if matches!(
            mv,
            CombatMove::Dropkick
                | CombatMove::Headbutt
                | CombatMove::ThrowF
                | CombatMove::ThrowB
                | CombatMove::ThrowU
                | CombatMove::ThrowD
        ) {
            let lunge = match mv {
                CombatMove::Dropkick => fwd * 9.5 + Vector3::new(0.0, 2.8, 0.0),
                CombatMove::Headbutt => fwd * 6.0,
                CombatMove::ThrowF => fwd * 4.0 + Vector3::new(0.0, 1.5, 0.0),
                CombatMove::ThrowB => -fwd * 4.0 + Vector3::new(0.0, 1.5, 0.0),
                CombatMove::ThrowU => fwd * 3.0 + Vector3::new(0.0, 4.0, 0.0),
                CombatMove::ThrowD => fwd * 2.0 + Vector3::new(0.0, -1.0, 0.0),
                _ => Vector3::zeros(),
            };
            let lunge_scale = if mv == CombatMove::Dropkick {
                0.42
            } else {
                0.35
            };
            if let Some(p) = self.players.get(&attacker_id) {
                apply_rig_impulse(&p.rig, &mut self.rigid_body_set, lunge * lunge_scale, 0.4);
            }
        }

        if let Some(p) = self.players.get_mut(&attacker_id) {
            let stamina_cost = match mv {
                CombatMove::ChargedPunch => STAMINA_CHARGED_PUNCH_COST,
                CombatMove::Dropkick => STAMINA_DROPKICK_COST,
                CombatMove::Headbutt => STAMINA_HEADBUTT_COST,
                CombatMove::Kick => STAMINA_KICK_COST,
                CombatMove::PunchLHeavy | CombatMove::PunchRHeavy => 15.0,
                CombatMove::ThrowF
                | CombatMove::ThrowB
                | CombatMove::ThrowU
                | CombatMove::ThrowD => 20.0,
                CombatMove::Pummel => 5.0,
                _ => 0.0,
            };
            if stamina_cost > 0.0 {
                p.stamina = (p.stamina - stamina_cost).max(0.0);
            }
            p.last_slap_time = SLAP_COOLDOWN;
            p.active_move = Some(mv);
            p.active_move_timer = 0.0;
            if p.state != BMPlayerState::Dashing && p.state != BMPlayerState::Jumping {
                p.state = BMPlayerState::Slapping;
            }
        }

        // Apply torso twist torque impulse on attacker's spine_02 during punch/slap/throw swings
        if let Some(attacker) = self.players.get(&attacker_id) {
            let twist_sign = if matches!(mv, CombatMove::PunchL | CombatMove::PunchLHeavy)
                || (mv == CombatMove::ChargedPunch && attacker.next_punch_left)
            {
                1.0
            } else {
                -1.0
            };
            let twist_strength = match mv {
                CombatMove::ChargedPunch | CombatMove::PunchLHeavy | CombatMove::PunchRHeavy => {
                    0.018
                }
                CombatMove::Throw
                | CombatMove::ThrowF
                | CombatMove::ThrowB
                | CombatMove::ThrowU
                | CombatMove::ThrowD => 0.014,
                CombatMove::PunchL | CombatMove::PunchR => 0.010,
                _ => 0.0,
            };
            if twist_strength > 0.0 {
                if let Some(spine_body) = self.rigid_body_set.get_mut(attacker.rig.spine) {
                    spine_body.apply_torque_impulse(
                        Vector3::new(0.0, twist_sign * twist_strength, 0.0),
                        true,
                    );
                }
            }
        }

        if deflects {
            let item_ids: Vec<Uuid> = self.ground_items.keys().copied().collect();
            for iid in item_ids {
                if Some(iid) == held_item_id {
                    continue;
                }
                if let Some(item) = self.ground_items.get(&iid) {
                    if item.held_by.is_none() {
                        if let Some(ib) = self.rigid_body_set.get_mut(item.body_handle) {
                            if (*ib.translation() - attacker_pos).magnitude() < range + 0.5 {
                                let mass = ib.mass().max(0.1);
                                ib.apply_impulse(
                                    (fwd * 14.0 + Vector3::new(0.0, 3.0, 0.0)) * mass,
                                    true,
                                );
                            }
                        }
                    }
                }
            }
        }

        let mut targets = Vec::new();
        for (target_id, target_player) in &self.players {
            if *target_id == attacker_id {
                continue;
            }
            if !self.mutators.friendly_fire
                && self.team_mode
                && attacker_team.is_some()
                && target_player.team_id == attacker_team
            {
                continue;
            }
            if target_player.state == BMPlayerState::Eliminated
                || target_player.state == BMPlayerState::Ghost
            {
                continue;
            }
            if let Some(target_body) = self.rigid_body_set.get(target_player.body_handle) {
                let target_pos = target_body.translation();
                let dir = target_pos - attacker_pos;
                let dist = dir.magnitude();
                if dist < range && dist > 0.1 {
                    targets.push((*target_id, target_player.rig.clone(), dir / dist));
                }
            }
        }

        let hit_any = !targets.is_empty();
        for (target_id, rig, force_dir) in &targets {
            let (is_invuln, is_blocking) = self
                .players
                .get(target_id)
                .map(|p| (p.invuln_timer > 0.0, p.is_blocking))
                .unwrap_or((false, false));
            if is_invuln {
                continue;
            }
            let mut impulse = if pull_force > 0.0 {
                -force_dir * pull_force + Vector3::new(0.0, lift_y, 0.0)
            } else {
                force_dir * force + Vector3::new(0.0, lift_y, 0.0)
            };
            // Weight class knockback resistance: Light flies farther, Heavy resists.
            let weight_mult = self
                .players
                .get(target_id)
                .map(|p| WEIGHT_KNOCKBACK_MULT[p.weight_class as usize])
                .unwrap_or(1.0);
            impulse *= weight_mult;
            if mv == CombatMove::Kick {
                impulse *= 0.85;
            }
            if is_blocking {
                impulse *= 0.30;
            }
            apply_rig_impulse(rig, &mut self.rigid_body_set, impulse * 0.45, 0.8);
            if !is_blocking {
                if let Some(head_body) = self.rigid_body_set.get_mut(rig.head) {
                    let head_mass = head_body.mass().max(0.1);
                    let flinch_scale = if is_heavy_move { 1.35 } else { 1.0 };
                    let head_flinch_impulse = (*force_dir * (1.8 * flinch_scale)
                        + Vector3::new(0.0, 0.6 * flinch_scale, 0.0))
                        * head_mass
                        * weight_mult;
                    head_body.apply_impulse(head_flinch_impulse, true);
                    let flinch_torque = Vector3::new(force_dir.z, 0.0, -force_dir.x)
                        * (0.018 * flinch_scale * weight_mult);
                    head_body.apply_torque_impulse(flinch_torque, true);
                }
            }
            if mv == CombatMove::Kick && !is_blocking {
                for leg in [rig.shin_l, rig.shin_r] {
                    if let Some(lb) = self.rigid_body_set.get_mut(leg) {
                        lb.apply_impulse(force_dir * 3.5, true);
                    }
                }
            }
            if !is_blocking {
                if let Some(target_player_mut) = self.players.get_mut(target_id) {
                    if target_player_mut.ko_remaining <= 0.0 {
                        // Directional hit react: determine hit direction relative to target facing.
                        let target_yaw = target_player_mut.last_look_yaw;
                        let target_fwd = forward_vec_from_yaw(target_yaw);
                        // Direction FROM target TO attacker (where hit comes from).
                        let hit_from_dir = -(*force_dir);
                        let hit_from_flat = Vector3::new(hit_from_dir.x, 0.0, hit_from_dir.z);
                        let hit_from_norm = if hit_from_flat.magnitude_squared() > 1e-4 {
                            hit_from_flat.normalize()
                        } else {
                            Vector3::new(0.0, 0.0, 1.0)
                        };
                        let target_fwd_flat = Vector3::new(target_fwd.x, 0.0, target_fwd.z);
                        let target_fwd_norm = if target_fwd_flat.magnitude_squared() > 1e-4 {
                            target_fwd_flat.normalize()
                        } else {
                            Vector3::new(0.0, 0.0, 1.0)
                        };
                        let dot = hit_from_norm.dot(&target_fwd_norm);
                        let cross = target_fwd_norm.x * hit_from_norm.z
                            - target_fwd_norm.z * hit_from_norm.x;

                        let (_hit_state, stun_mult) = if dot > 0.7 {
                            // Hit from front
                            if cross.abs() > 0.3 {
                                if cross > 0.0 {
                                    (BMPlayerState::FlinchFrontRight, 1.0)
                                } else {
                                    (BMPlayerState::FlinchFrontLeft, 1.0)
                                }
                            } else {
                                (BMPlayerState::FlinchFront, 1.0)
                            }
                        } else if dot < -0.7 {
                            // Hit from back — longer stun
                            if cross.abs() > 0.3 {
                                if cross > 0.0 {
                                    (BMPlayerState::FlinchBackRight, 1.25)
                                } else {
                                    (BMPlayerState::FlinchBackLeft, 1.25)
                                }
                            } else {
                                (BMPlayerState::FlinchBack, 1.25)
                            }
                        } else if cross > 0.0 {
                            (BMPlayerState::FlinchRight, 1.1)
                        } else {
                            (BMPlayerState::FlinchLeft, 1.1)
                        };

                        // Preserve original tumbling/ragdoll behavior for slaps/heavy hits.
                        // Flinch states are for lighter hits (bump, light hit).
                        // Regular slaps (force ~13.5) still go to Tumbling, heavy hits (>15) to Ragdoll.
                        target_player_mut.state = if force > 15.0 {
                            BMPlayerState::Ragdoll
                        } else {
                            BMPlayerState::Tumbling
                        };
                        target_player_mut.stun_timer =
                            (if force > 15.0 { 0.75 } else { 0.6 }) * stun_mult;
                        target_player_mut.upright_correction = 0.0;
                        target_player_mut.muscle_strength =
                            default_target_muscle_strength(target_player_mut.state);
                    }
                }
            }
            if !is_blocking && self.mutators.insta_kill {
                if let Some(target_player_mut) = self.players.get_mut(target_id) {
                    target_player_mut.state = BMPlayerState::Eliminated;
                }
            } else {
                let scaled_dizzy = dizzy_gain * self.mutators.dizzy_multiplier();
                self.add_player_dizzy_from(*target_id, scaled_dizzy, Some(attacker_id));
            }
        }
        // Emit HitPause and ScreenShake on successful hit (once per attack)
        if hit_any {
            let hit_intensity = match mv {
                CombatMove::ChargedPunch => 0.8,
                CombatMove::Dropkick => 0.7,
                CombatMove::Headbutt => 0.6,
                CombatMove::Kick => 0.5,
                _ => 0.3, // Slap
            };
            let hit_duration = match mv {
                CombatMove::ChargedPunch => 200.0,
                CombatMove::Dropkick => 200.0,
                CombatMove::Headbutt => 180.0,
                CombatMove::Kick => 150.0,
                _ => 100.0,
            };
            let falloff = match mv {
                CombatMove::ChargedPunch | CombatMove::Dropkick => 2.0,
                _ => 1.0,
            };
            self.pending_events.push(SimEvent::HitPause {
                duration_ms: 80.0,
                attacker_id,
                victim_id: targets.first().map(|(id, _, _)| *id).unwrap_or(attacker_id),
                intensity: hit_intensity,
            });
            self.pending_events.push(SimEvent::ScreenShake {
                intensity: hit_intensity,
                duration_ms: hit_duration,
                falloff,
                epicenter: [attacker_pos.x, attacker_pos.y, attacker_pos.z],
            });
            // Activate global hit pause time dilation (starts NEXT step)
            self.hit_pause_timer = 80.0 + FIXED_TIMESTEP; // ms
        } else if mv == CombatMove::Dropkick {
            // Committed Party Animals Dropkick: whiffing leaves the attacker briefly tumbling.
            if let Some(attacker) = self.players.get_mut(&attacker_id) {
                if attacker.ko_remaining <= 0.0 {
                    attacker.state = BMPlayerState::Tumbling;
                    attacker.stun_timer = attacker.stun_timer.max(0.35);
                    attacker.muscle_strength = 0.25;
                }
            }
        }

        if hit_any {
            if let Some(iid) = held_item_id {
                self.consume_held_weapon_durability(attacker_id, iid, attacker_pos);
            }
        }
        Ok(())
    }

    fn consume_held_weapon_durability(
        &mut self,
        player_id: Uuid,
        item_id: Uuid,
        pos: Vector3<f32>,
    ) {
        let mut broke = false;
        let mut item_type = String::new();
        if let Some(item) = self.ground_items.get_mut(&item_id) {
            item_type = item.item_type.clone();
            if item.durability > 0 {
                item.durability -= 1;
            }
            if item.durability == 0 {
                broke = true;
            }
        }
        if broke {
            if let Some(p) = self.players.get_mut(&player_id) {
                if let Some((_, jh)) = p.held_item.take() {
                    self.impulse_joint_set.remove(jh, true);
                }
            }
            if let Some(item) = self.ground_items.remove(&item_id) {
                if let Some(jh) = item.hold_joint {
                    self.impulse_joint_set.remove(jh, true);
                }
                self.rigid_body_set.remove(
                    item.body_handle,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
            self.pending_events.push(SimEvent::ItemUsed {
                item_id,
                item_type,
                player_id: Some(player_id),
                position: [pos.x, pos.y, pos.z],
            });
        }
    }

    fn fire_held_gadget(
        &mut self,
        shooter_id: Uuid,
        shooter_body: RigidBodyHandle,
    ) -> SimResult<()> {
        let Some((item_id, _)) = self.players.get(&shooter_id).and_then(|p| p.held_item) else {
            return Ok(());
        };
        let (item_type, ammo_cd) = match self.ground_items.get(&item_id) {
            Some(g) => (g.item_type.clone(), g.ammo_cooldown),
            None => return Ok(()),
        };
        if ammo_cd > 0.0 {
            return Ok(());
        }

        let WeaponKind::Gadget(kind) = classify_weapon(&item_type) else {
            return Ok(());
        };
        let shooter_pos = *self
            .rigid_body_set
            .get(shooter_body)
            .ok_or(SimError::Physics("Shooter body missing".into()))?
            .translation();
        let (look_yaw, shooter_team) = self
            .players
            .get(&shooter_id)
            .map(|p| (p.last_look_yaw, p.team_id))
            .unwrap_or((0.0, None));
        let fwd = forward_vec_from_yaw(look_yaw);

        let cooldown = match kind {
            GadgetKind::WaterBlaster => 0.15,
            _ => 0.55,
        };
        if let Some(item) = self.ground_items.get_mut(&item_id) {
            item.ammo_cooldown = cooldown;
        }
        if let Some(p) = self.players.get_mut(&shooter_id) {
            p.last_slap_time = cooldown;
        }

        self.pending_events.push(SimEvent::ItemUsed {
            item_id,
            item_type: item_type.clone(),
            player_id: Some(shooter_id),
            position: [shooter_pos.x, shooter_pos.y, shooter_pos.z],
        });

        match kind {
            GadgetKind::FreezeGun | GadgetKind::TaserGun | GadgetKind::WaterBlaster => {
                let (range, min_dot) = match kind {
                    GadgetKind::FreezeGun => (7.5, 0.55),
                    GadgetKind::TaserGun => (6.5, 0.55),
                    GadgetKind::WaterBlaster => (5.5, 0.45),
                    GadgetKind::PlungerCrossbow => (0.0, 1.0),
                };
                let mut hits = Vec::new();
                for (tid, tp) in &self.players {
                    if *tid == shooter_id
                        || tp.state == BMPlayerState::Eliminated
                        || tp.state == BMPlayerState::Ghost
                        || (self.team_mode && shooter_team.is_some() && tp.team_id == shooter_team)
                    {
                        continue;
                    }
                    if let Some(tb) = self.rigid_body_set.get(tp.body_handle) {
                        let delta = *tb.translation() - shooter_pos;
                        let horiz = Vector3::new(delta.x, 0.0, delta.z);
                        let dist = horiz.magnitude();
                        if dist > 0.05 && dist <= range && (horiz / dist).dot(&fwd) >= min_dot {
                            hits.push((*tid, tp.rig.clone(), horiz / dist));
                        }
                    }
                }
                for (tid, rig, dir) in hits {
                    match kind {
                        GadgetKind::FreezeGun => {
                            if let Some(t) = self.players.get_mut(&tid) {
                                t.freeze_timer = 2.5;
                                t.stun_timer = t.stun_timer.max(2.5);
                                t.state = BMPlayerState::Stunned;
                                t.muscle_strength = 0.05;
                                t.upright_correction = 0.0;
                            }
                            if let Some(tb) = self.rigid_body_set.get_mut(rig.pelvis) {
                                tb.set_linvel(Vector3::zeros(), true);
                            }
                        }
                        GadgetKind::TaserGun => {
                            if let Some(t) = self.players.get_mut(&tid) {
                                t.taser_timer = 2.2;
                                t.stun_timer = t.stun_timer.max(2.2);
                                t.state = BMPlayerState::Stunned;
                                t.muscle_strength = 0.1;
                                t.upright_correction = 0.0;
                            }
                            self.add_player_dizzy(tid, 30.0);
                        }
                        GadgetKind::WaterBlaster => {
                            apply_rig_impulse(
                                &rig,
                                &mut self.rigid_body_set,
                                (dir * 8.5 + Vector3::new(0.0, 1.5, 0.0)) * 0.45,
                                0.5,
                            );
                            if let Some(t) = self.players.get_mut(&tid) {
                                if t.ko_remaining <= 0.0 {
                                    t.state = BMPlayerState::Tumbling;
                                    t.stun_timer = t.stun_timer.max(0.25);
                                }
                            }
                            self.add_player_dizzy(tid, 6.0);
                        }
                        GadgetKind::PlungerCrossbow => {}
                    }
                }
            }
            GadgetKind::PlungerCrossbow => {
                let bolt_id = self.next_deterministic_uuid();
                let spawn_pos = shooter_pos + fwd * 0.75 + Vector3::new(0.0, 0.35, 0.0);
                let vel = fwd * 16.0;
                self.spawn_projectile_item(
                    bolt_id,
                    "plunger_bolt".into(),
                    spawn_pos,
                    vel,
                    shooter_id,
                );
            }
        }

        self.consume_held_weapon_durability(shooter_id, item_id, shooter_pos);
        Ok(())
    }

    fn spawn_projectile_item(
        &mut self,
        item_id: Uuid,
        item_type: String,
        position: Vector3<f32>,
        velocity: Vector3<f32>,
        owner_id: Uuid,
    ) {
        let body = RigidBodyBuilder::dynamic()
            .translation(position)
            .linvel(velocity)
            .gravity_scale(0.15)
            .ccd_enabled(true)
            .build();
        let body_handle = self.rigid_body_set.insert(body);
        let collider = collider_for_item(&item_type);
        let collider_handle =
            self.collider_set
                .insert_with_parent(collider, body_handle, &mut self.rigid_body_set);
        self.ground_items.insert(
            item_id,
            GroundItemPhysics {
                id: item_id,
                item_type: item_type.clone(),
                body_handle,
                collider_handle,
                held_by: None,
                hold_joint: None,
                state: "projectile".into(),
                fuse_timer: None,
                durability: 1,
                max_durability: 1,
                ammo_cooldown: 0.0,
                owner_id: Some(owner_id),
                is_projectile: true,
                projectile_vel: Some(velocity),
                lifetime: Some(1.6),
            },
        );
        self.pending_events.push(SimEvent::ItemSpawned {
            item_id,
            item_type,
            position: [position.x, position.y, position.z],
        });
    }

    fn release_hand_grab(&mut self, player_id: Uuid, is_left: bool) {
        let removed_joint = if let Some(player) = self.players.get_mut(&player_id) {
            let taken = if is_left {
                player.left_grab.take()
            } else {
                player.right_grab.take()
            };
            if player.left_grab.is_none() && player.right_grab.is_none() {
                player.grab_target = None;
                player.grab_joint = None;
                if player.state == BMPlayerState::Grabbing {
                    player.state = BMPlayerState::Idle;
                }
            } else {
                let remaining = player.left_grab.as_ref().or(player.right_grab.as_ref());
                if let Some(rem) = remaining {
                    player.grab_joint = Some(rem.joint_handle);
                    player.grab_target = match rem.target {
                        HandGrabTarget::PlayerLimb { player_id: tid, .. } => Some(tid),
                        _ => None,
                    };
                }
            }
            taken.map(|g| g.joint_handle)
        } else {
            None
        };
        if let Some(jh) = removed_joint {
            self.impulse_joint_set.remove(jh, true);
        }
    }

    fn try_hand_grab(
        &mut self,
        grabber_id: Uuid,
        grabber_body: RigidBodyHandle,
        is_left: bool,
    ) -> SimResult<()> {
        let Some(grabber) = self.players.get(&grabber_id) else {
            return Ok(());
        };
        let already_grabbing = if is_left {
            grabber.left_grab.is_some()
        } else {
            grabber.right_grab.is_some()
        };
        if already_grabbing {
            return Ok(());
        }
        let hand_body = if is_left {
            grabber.rig.forearm_l
        } else {
            grabber.rig.forearm_r
        };
        let yaw = grabber.last_look_yaw;
        let grabber_rig = grabber.rig.clone();

        let grabber_pos = *self
            .rigid_body_set
            .get(grabber_body)
            .ok_or(SimError::Physics("Grabber body missing".into()))?
            .translation();

        // 1. Check Giant Candy (heavy 2-hand carry target)
        if let Some(candy_id) = self.candy_rush.giant_candy_id {
            if let Some(candy) = self.ground_items.get(&candy_id) {
                if let Some(cb) = self.rigid_body_set.get(candy.body_handle) {
                    if (*cb.translation() - grabber_pos).magnitude() < 1.9 {
                        let joint = FixedJointBuilder::new()
                            .local_anchor1(Point::from(Vector3::new(0.0, 0.0, 0.0)))
                            .local_anchor2(Point::from(Vector3::new(0.0, 0.0, 0.0)))
                            .build();
                        let jh = self.impulse_joint_set.insert(
                            hand_body,
                            candy.body_handle,
                            joint,
                            true,
                        );
                        let hand_grab = HandGrab {
                            joint_handle: jh,
                            target: HandGrabTarget::GroundItem {
                                item_id: candy_id,
                                body_handle: candy.body_handle,
                            },
                            break_force: 180.0,
                        };
                        if let Some(g) = self.players.get_mut(&grabber_id) {
                            if is_left {
                                g.left_grab = Some(hand_grab);
                            } else {
                                g.right_grab = Some(hand_grab);
                            }
                            g.state = BMPlayerState::Grabbing;
                        }
                        return Ok(());
                    }
                }
            }
        }

        // 2. Check nearest opponent or KO'd ally limb
        let mut closest_target: Option<Uuid> = None;
        let mut closest_dist = GRAB_RANGE;
        for (target_id, target_player) in &self.players {
            if *target_id == grabber_id
                || target_player.state == BMPlayerState::Eliminated
                || target_player.state == BMPlayerState::Ghost
            {
                continue;
            }
            if let Some(target_body) = self.rigid_body_set.get(target_player.body_handle) {
                let dist = (target_body.translation() - grabber_pos).magnitude();
                if dist < closest_dist {
                    closest_dist = dist;
                    closest_target = Some(*target_id);
                }
            }
        }

        if let Some(target_id) = closest_target {
            if let Some(target_player) = self.players.get(&target_id) {
                let candidates = [
                    target_player.rig.head,
                    target_player.rig.upper_arm_l,
                    target_player.rig.forearm_l,
                    target_player.rig.upper_arm_r,
                    target_player.rig.forearm_r,
                    target_player.rig.chest,
                    target_player.rig.pelvis,
                ];
                let mut target_body_handle = target_player.body_handle;
                let mut best_part_dist = f32::MAX;
                for &part in &candidates {
                    if let Some(b) = self.rigid_body_set.get(part) {
                        let d = (b.translation() - grabber_pos).magnitude();
                        if d < best_part_dist {
                            best_part_dist = d;
                            target_body_handle = part;
                        }
                    }
                }
                let is_ko_target = target_player.ko_remaining > 0.0;
                let is_teammate = self.team_mode
                    && target_player.team_id.is_some()
                    && target_player.team_id
                        == self.players.get(&grabber_id).and_then(|p| p.team_id);

                let joint = FixedJointBuilder::new()
                    .local_anchor1(Point::from(Vector3::new(0.0, 0.0, 0.0)))
                    .local_anchor2(Point::from(Vector3::new(0.0, 0.0, 0.0)))
                    .build();
                let joint_handle =
                    self.impulse_joint_set
                        .insert(hand_body, target_body_handle, joint, true);

                let break_force = if is_ko_target { 160.0 } else { 85.0 };
                let hand_grab = HandGrab {
                    joint_handle,
                    target: HandGrabTarget::PlayerLimb {
                        player_id: target_id,
                        body_handle: target_body_handle,
                    },
                    break_force,
                };
                if let Some(grabber_mut) = self.players.get_mut(&grabber_id) {
                    if is_left {
                        grabber_mut.left_grab = Some(hand_grab);
                    } else {
                        grabber_mut.right_grab = Some(hand_grab);
                    }
                    grabber_mut.grab_target = Some(target_id);
                    grabber_mut.grab_joint = Some(joint_handle);
                    grabber_mut.state = BMPlayerState::Grabbing;
                }
                if !is_ko_target && !is_teammate {
                    if let Some(target_mut) = self.players.get_mut(&target_id) {
                        target_mut.state = BMPlayerState::Tumbling;
                        target_mut.stun_timer = 1.0;
                        target_mut.muscle_strength = 0.3;
                    }
                }
                return Ok(());
            }
        }

        // 3. Check loose weapon/item pickup if unarmed
        if self.try_pickup_item(grabber_id, grabber_body)? {
            return Ok(());
        }

        // 4. Arena wall / ledge hand latch
        let chest_pos = self
            .rigid_body_set
            .get(grabber_rig.chest)
            .map(|b| *b.translation())
            .unwrap_or(grabber_pos + Vector3::new(0.0, 0.5, 0.0));
        let fwd = forward_vec_from_yaw(yaw);
        let filter_fn = |handle: ColliderHandle, _: &Collider| !grabber_rig.owns_collider(handle);
        let filter = QueryFilter::default()
            .exclude_sensors()
            .predicate(&filter_fn);
        let ray = Ray::new(Point::from(chest_pos), fwd);
        if let Some((col_h, hit)) = self.query_pipeline.cast_ray_and_get_normal(
            &self.rigid_body_set,
            &self.collider_set,
            &ray,
            1.4,
            true,
            filter,
        ) {
            if hit.normal.y.abs() < 0.45 {
                if let Some(wall_body) = self.collider_set.get(col_h).and_then(|c| c.parent()) {
                    let hit_pt = ray.point_at(hit.time_of_impact);
                    let wall_pos = self
                        .rigid_body_set
                        .get(wall_body)
                        .map(|b| *b.translation())
                        .unwrap_or(hit_pt.coords);
                    let local_anchor2 = Point::from(hit_pt.coords - wall_pos);
                    let joint = FixedJointBuilder::new()
                        .local_anchor1(Point::from(Vector3::new(0.0, 0.0, 0.0)))
                        .local_anchor2(local_anchor2)
                        .build();
                    let jh = self
                        .impulse_joint_set
                        .insert(hand_body, wall_body, joint, true);
                    let hand_grab = HandGrab {
                        joint_handle: jh,
                        target: HandGrabTarget::WallLedge {
                            body_handle: wall_body,
                            point: [hit_pt.x, hit_pt.y, hit_pt.z],
                        },
                        break_force: 110.0,
                    };
                    if let Some(grabber_mut) = self.players.get_mut(&grabber_id) {
                        if is_left {
                            grabber_mut.left_grab = Some(hand_grab);
                        } else {
                            grabber_mut.right_grab = Some(hand_grab);
                        }
                        grabber_mut.state = BMPlayerState::Grabbing;
                    }
                }
            }
        }
        Ok(())
    }

    fn do_throw(&mut self, thrower_id: Uuid, thrower_body: RigidBodyHandle) -> SimResult<()> {
        let mut target_id = self.players.get(&thrower_id).and_then(|p| p.grab_target);

        let mut grabbed_item_id: Option<Uuid> = None;
        if let Some(p) = self.players.get(&thrower_id) {
            for g in [p.left_grab.as_ref(), p.right_grab.as_ref()]
                .into_iter()
                .flatten()
            {
                match g.target {
                    HandGrabTarget::PlayerLimb { player_id, .. } => {
                        target_id = Some(player_id);
                    }
                    HandGrabTarget::GroundItem { item_id, .. } => {
                        grabbed_item_id = Some(item_id);
                    }
                    HandGrabTarget::WallLedge { .. } => {}
                }
            }
        }

        self.release_hand_grab(thrower_id, true);
        self.release_hand_grab(thrower_id, false);
        if let Some(p) = self.players.get_mut(&thrower_id) {
            if let Some(jh) = p.grab_joint.take() {
                self.impulse_joint_set.remove(jh, true);
            }
            p.grab_target = None;
        }

        let look_yaw = self
            .players
            .get(&thrower_id)
            .map(|p| p.last_look_yaw)
            .unwrap_or(0.0);

        if let Some(target_id) = target_id {
            if let Some(target_player) = self.players.get(&target_id) {
                let target_rig = target_player.rig.clone();
                let thrower_pos = *self
                    .rigid_body_set
                    .get(thrower_body)
                    .ok_or(SimError::Physics("Thrower body missing".into()))?
                    .translation();
                let target_pos = *self
                    .rigid_body_set
                    .get(target_rig.pelvis)
                    .ok_or(SimError::Physics("Target body missing".into()))?
                    .translation();
                let delta = Vector3::new(
                    target_pos.x - thrower_pos.x,
                    0.0,
                    target_pos.z - thrower_pos.z,
                );
                let dir = if look_yaw.abs() > 1e-4 {
                    forward_vec_from_yaw(look_yaw)
                } else if delta.magnitude() > 1e-4 {
                    delta.normalize()
                } else {
                    Vector3::new(0.0, 0.0, 1.0)
                };
                let impulse = dir * (THROW_IMPULSE * 1.15) + Vector3::new(0.0, 8.2, 0.0);

                // Weight class throw resistance: Heavy is harder to throw (shorter distance).
                let throw_weight_mult = self
                    .players
                    .get(&target_id)
                    .map(|p| 1.0 / WEIGHT_THROW_MULT[p.weight_class as usize])
                    .unwrap_or(1.0);

                // Centrifugal throw: lấy vận tốc góc quay (yaw) của người ném để thêm lực ly tâm
                let thrower_ang_y = self
                    .rigid_body_set
                    .get(thrower_body)
                    .map(|b| b.angvel().y)
                    .unwrap_or(0.0);
                let spin_impulse = Vector3::new(
                    thrower_ang_y * SPIN_THROW_MULT,
                    0.0,
                    -thrower_ang_y * SPIN_THROW_MULT,
                );

                let torque_impulse = Vector3::new(
                    self.rng.gen_range(-5.0..5.0),
                    self.rng.gen_range(-5.0..5.0),
                    self.rng.gen_range(-5.0..5.0),
                );

                apply_rig_impulse(
                    &target_rig,
                    &mut self.rigid_body_set,
                    (impulse * 0.55 + spin_impulse) * throw_weight_mult,
                    0.45,
                );
                if let Some(target_body_mut) = self.rigid_body_set.get_mut(target_rig.pelvis) {
                    target_body_mut.apply_torque_impulse(torque_impulse, true);
                }

                if let Some(target_mut) = self.players.get_mut(&target_id) {
                    if target_mut.ko_remaining <= 0.0 {
                        target_mut.state = BMPlayerState::Ragdoll;
                        target_mut.stun_timer = 1.5;
                        target_mut.muscle_strength = 0.0;
                    }
                }
            }

            if let Some(thrower) = self.players.get_mut(&thrower_id) {
                thrower.state = BMPlayerState::Throwing;
                thrower.active_move = Some(CombatMove::Throw);
                thrower.active_move_timer = 0.0;
            }
        } else if let Some(item_id) = grabbed_item_id {
            if let Some(item) = self.ground_items.get(&item_id) {
                let dir = forward_vec_from_yaw(look_yaw);
                if let Some(ib) = self.rigid_body_set.get_mut(item.body_handle) {
                    let mass = ib.mass().max(0.2);
                    ib.apply_impulse((dir * 11.0 + Vector3::new(0.0, 3.5, 0.0)) * mass, true);
                }
            }
            if let Some(thrower) = self.players.get_mut(&thrower_id) {
                thrower.state = BMPlayerState::Throwing;
                thrower.active_move = Some(CombatMove::Throw);
                thrower.active_move_timer = 0.0;
            }
        }
        Ok(())
    }

    fn do_wake_up_ally(&mut self, helper_id: Uuid, helper_body: RigidBodyHandle) -> SimResult<()> {
        let helper_pos = *self
            .rigid_body_set
            .get(helper_body)
            .ok_or(SimError::Physics("Helper body missing".into()))?
            .translation();
        let helper_team = self.players.get(&helper_id).and_then(|p| p.team_id);

        let mut target_ally: Option<(Uuid, RigHandles)> = None;
        let mut best_dist = 2.4f32;
        for (pid, p) in &self.players {
            if *pid == helper_id || p.ko_remaining <= 0.0 || p.state == BMPlayerState::Eliminated {
                continue;
            }
            if self.team_mode && helper_team.is_some() && p.team_id != helper_team {
                continue;
            }
            if let Some(pb) = self.rigid_body_set.get(p.body_handle) {
                let d = (*pb.translation() - helper_pos).magnitude();
                if d < best_dist {
                    best_dist = d;
                    target_ally = Some((*pid, p.rig.clone()));
                }
            }
        }

        if let Some((ally_id, rig)) = target_ally {
            if let Some(helper) = self.players.get_mut(&helper_id) {
                helper.active_move = Some(CombatMove::WakeUpOther);
                helper.active_move_timer = 0.0;
            }
            apply_rig_impulse(
                &rig,
                &mut self.rigid_body_set,
                Vector3::new(0.0, 2.5, 0.0),
                0.3,
            );
            if let Some(ally) = self.players.get_mut(&ally_id) {
                ally.ko_remaining *= 0.5;
                ally.dizzy = (ally.dizzy - 35.0).max(0.0);
                if ally.ko_remaining <= 0.25 {
                    ally.ko_remaining = 0.0;
                    ally.stun_timer = 0.0;
                    ally.dizzy = 0.0;
                    ally.recovery_start_muscle = ally.muscle_strength;
                    ally.state = BMPlayerState::Recovering;
                    ally.recovery_timer = RECOVERY_DURATION_SECS;
                } else {
                    ally.stun_timer = ally.ko_remaining;
                }
            }
        }
        Ok(())
    }

    fn try_pickup_item(
        &mut self,
        player_id: Uuid,
        player_body: RigidBodyHandle,
    ) -> SimResult<bool> {
        let player_pos = *self
            .rigid_body_set
            .get(player_body)
            .ok_or(SimError::Physics("Player body missing".into()))?
            .translation();
        let hand_body = self
            .players
            .get(&player_id)
            .map(|p| p.rig.forearm_r)
            .unwrap_or(player_body);
        let pickup_range = 1.8;

        let mut closest_item: Option<(Uuid, RigidBodyHandle, String)> = None;
        let mut closest_dist = pickup_range;

        for (item_id, item) in &self.ground_items {
            if item.held_by.is_some()
                || item.item_type == "giant_candy"
                || item.item_type == "plunger_bolt"
            {
                continue;
            }
            if let Some(item_body) = self.rigid_body_set.get(item.body_handle) {
                let dist = (item_body.translation() - player_pos).magnitude();
                if dist < closest_dist {
                    closest_dist = dist;
                    closest_item = Some((*item_id, item.body_handle, item.item_type.clone()));
                }
            }
        }

        if let Some((item_id, item_body_handle, item_type)) = closest_item {
            let anchor1 = Point::from(Vector3::new(0.12, 0.0, 0.0));
            let anchor2 = Point::from(Vector3::new(0.0, 0.0, 0.0));
            let joint = FixedJointBuilder::new()
                .local_anchor1(anchor1)
                .local_anchor2(anchor2)
                .build();
            let joint_handle =
                self.impulse_joint_set
                    .insert(hand_body, item_body_handle, joint, true);

            if let Some(player) = self.players.get_mut(&player_id) {
                player.held_item = Some((item_id, joint_handle));
            }
            if let Some(item) = self.ground_items.get_mut(&item_id) {
                item.held_by = Some(player_id);
                item.hold_joint = Some(joint_handle);
                item.owner_id = Some(player_id);
                item.state = "held".into();
            }
            self.pending_events.push(SimEvent::ItemPickedUp {
                item_id,
                item_type,
                player_id,
            });
            return Ok(true);
        }
        Ok(false)
    }

    fn do_throw_item(&mut self, player_id: Uuid, player_body: RigidBodyHandle) -> SimResult<()> {
        let held = self
            .players
            .get_mut(&player_id)
            .and_then(|p| p.held_item.take());

        if let Some((item_id, joint_handle)) = held {
            self.impulse_joint_set.remove(joint_handle, true);

            let look_yaw = if let Some(player) = self.players.get_mut(&player_id) {
                player.state = BMPlayerState::Throwing;
                player.skill_cooldown = 0.3;
                player.active_move = Some(CombatMove::Throw);
                player.active_move_timer = 0.0;
                player.last_look_yaw
            } else {
                0.0
            };

            let torque_impulse = Vector3::new(
                self.rng.gen_range(-3.0..3.0),
                self.rng.gen_range(-3.0..3.0),
                self.rng.gen_range(-3.0..3.0),
            );

            if let Some(item) = self.ground_items.get_mut(&item_id) {
                item.held_by = None;
                item.hold_joint = None;
                item.state = "thrown".into();
                let item_type = item.item_type.clone();
                let item_body_handle = item.body_handle;

                let player_pos = self
                    .rigid_body_set
                    .get(player_body)
                    .map(|b| *b.translation());
                let item_pos = self
                    .rigid_body_set
                    .get(item_body_handle)
                    .map(|b| *b.translation());

                if let (Some(player_pos), Some(item_pos)) = (player_pos, item_pos) {
                    let delta = item_pos - player_pos;
                    let dir = if item_pos.y < player_pos.y - 0.3 && look_yaw.abs() <= 1e-4 {
                        if delta.magnitude() > 0.1 {
                            delta.normalize()
                        } else {
                            Vector3::new(0.0, -1.0, 0.0)
                        }
                    } else if look_yaw.abs() > 1e-4 {
                        forward_vec_from_yaw(look_yaw)
                    } else if delta.magnitude() > 0.1 {
                        delta.normalize()
                    } else {
                        Vector3::new(0.0, 0.0, 1.0)
                    };
                    let throw_vel = dir * 12.0 + Vector3::new(0.0, 3.0, 0.0);
                    if let Some(item_body_mut) = self.rigid_body_set.get_mut(item_body_handle) {
                        let mass = item_body_mut.mass().max(0.05);
                        item_body_mut.apply_impulse(throw_vel * mass, true);
                        item_body_mut.apply_torque_impulse(torque_impulse * mass, true);
                    }
                    self.pending_events.push(SimEvent::ItemUsed {
                        item_id,
                        item_type,
                        player_id: Some(player_id),
                        position: [item_pos.x, item_pos.y, item_pos.z],
                    });
                }
            }
        }
        Ok(())
    }

    /// 2-stage ledge detection:
    /// 1) Horizontal forward ray at chest height to locate a vertical arena wall (`|normal.y| < 0.35`)
    /// 2) Downward ray ahead of the wall hit from above chest level to locate a top ledge (`normal.y > 0.65`)
    fn try_ledge_grab(&mut self, player_id: Uuid, body_handle: RigidBodyHandle) -> SimResult<()> {
        let Some(player) = self.players.get(&player_id) else {
            return Ok(());
        };
        if player.is_grounded
            || player.ledge_grab_state != LedgeGrabState::None
            || player.stun_timer > 0.0
        {
            return Ok(());
        }
        let rig = player.rig.clone();
        let yaw = player.last_look_yaw;

        let pelvis_pos = self
            .rigid_body_set
            .get(body_handle)
            .map(|b| *b.translation())
            .unwrap_or_else(Vector3::zeros);
        let chest_pos = self
            .rigid_body_set
            .get(rig.chest)
            .map(|b| *b.translation())
            .unwrap_or(pelvis_pos + Vector3::new(0.0, 0.54, 0.0));

        let forward = Vector3::new(yaw.sin(), 0.0, yaw.cos());
        let forward = if forward.magnitude_squared() > 1e-4 {
            forward.normalize()
        } else {
            Vector3::new(0.0, 0.0, 1.0)
        };

        let mut hit_wall: Option<(Point3<f32>, Vector3<f32>)> = None;
        let filter_fn = |handle: ColliderHandle, _: &Collider| !rig.owns_collider(handle);
        let filter = QueryFilter::default()
            .exclude_sensors()
            .predicate(&filter_fn);

        // Probe chest height and slight offsets so hanging below the lip still detects the wall.
        for height_off in [0.0f32, 0.35, -0.25] {
            let ray1_origin = Point::from(chest_pos + Vector3::new(0.0, height_off, 0.0));
            let ray1 = Ray::new(ray1_origin, forward);
            if let Some((_col, intersection)) = self.query_pipeline.cast_ray_and_get_normal(
                &self.rigid_body_set,
                &self.collider_set,
                &ray1,
                1.8,
                true,
                filter,
            ) {
                if intersection.normal.y.abs() < 0.35 {
                    let wall_pt = ray1.point_at(intersection.time_of_impact);
                    let horiz_n = Vector3::new(intersection.normal.x, 0.0, intersection.normal.z);
                    if horiz_n.magnitude_squared() > 1e-4 {
                        hit_wall = Some((wall_pt, horiz_n.normalize()));
                        break;
                    }
                }
            }
        }

        let Some((wall_point, wall_normal)) = hit_wall else {
            return Ok(());
        };

        // Stage 2: downward ray slightly past the wall surface (`-wall_normal`) from above chest level.
        let into_wall = -wall_normal;
        let top_ray_origin = Point::from(
            Vector3::new(wall_point.x, chest_pos.y + 1.25, wall_point.z) + into_wall * 0.25,
        );
        let top_ray = Ray::new(top_ray_origin, Vector3::new(0.0, -1.0, 0.0));
        if let Some((_top_col, top_hit)) = self.query_pipeline.cast_ray_and_get_normal(
            &self.rigid_body_set,
            &self.collider_set,
            &top_ray,
            2.4,
            true,
            filter,
        ) {
            if top_hit.normal.y > 0.65 {
                let ledge_top = top_ray.point_at(top_hit.time_of_impact);
                if (ledge_top.y - chest_pos.y).abs() <= 1.35 {
                    if let Some(player_mut) = self.players.get_mut(&player_id) {
                        player_mut.ledge_grab_state = LedgeGrabState::Reach;
                        player_mut.ledge_contact_normal = Some(wall_normal);
                        player_mut.ledge_contact_point = Some(ledge_top.coords);
                        player_mut.ledge_hang_timer = 0.0;
                        player_mut.wants_climb = false;
                        player_mut.state = BMPlayerState::LedgeHanging;
                    }
                }
            }
        }
        Ok(())
    }

    pub fn do_haunt_with_target(
        &mut self,
        player_id: Uuid,
        target_player_id: Option<Uuid>,
    ) -> SimResult<()> {
        let ghost_info = {
            let ghost = self.ghosts.values_mut().find(|g| g.player_id == player_id);
            if let Some(ghost) = ghost {
                if ghost.haunt_cooldown <= 0.0 {
                    ghost.haunt_cooldown = 5.0;
                    Some((ghost.id, ghost.position))
                } else {
                    None
                }
            } else {
                None
            }
        };

        if let Some((ghost_id, ghost_pos)) = ghost_info {
            let spawn_pos = if let Some(tid) = target_player_id {
                self.players
                    .get(&tid)
                    .and_then(|p| self.rigid_body_set.get(p.body_handle))
                    .map(|b| *b.translation() + Vector3::new(0.0, 0.8, 0.0))
                    .unwrap_or(ghost_pos + Vector3::new(0.0, 0.8, 0.0))
            } else {
                ghost_pos + Vector3::new(0.0, 0.8, 0.0)
            };

            let banana_id = self.next_deterministic_uuid();
            self.spawn_ground_item(banana_id, "banana".into(), spawn_pos);
            if let Some(item_body_handle) = self.ground_items.get(&banana_id).map(|i| i.body_handle)
            {
                let aim_target = target_player_id
                    .and_then(|tid| self.players.get(&tid))
                    .and_then(|p| self.rigid_body_set.get(p.body_handle))
                    .map(|b| *b.translation())
                    .unwrap_or_else(|| Vector3::new(0.0, self.map_config.arena.floor_y, 0.0));
                let mut horiz =
                    Vector3::new(aim_target.x - spawn_pos.x, 0.0, aim_target.z - spawn_pos.z);
                let dist = horiz.magnitude();
                if dist > 0.25 {
                    horiz /= dist;
                } else {
                    horiz = Vector3::new(0.0, 0.0, 1.0);
                }
                let launch_speed = (dist * 1.15).clamp(4.5, 9.5);
                if let Some(ib) = self.rigid_body_set.get_mut(item_body_handle) {
                    ib.set_linvel(
                        Vector3::new(horiz.x * launch_speed, 5.2, horiz.z * launch_speed),
                        true,
                    );
                }
            }

            // Apply a light spooky nudge to target or nearby players.
            let mut haunted_targets = Vec::new();
            for (pid, p) in &self.players {
                if p.state == BMPlayerState::Eliminated || p.state == BMPlayerState::Ghost {
                    continue;
                }
                if target_player_id.is_some() && target_player_id != Some(*pid) {
                    continue;
                }
                if let Some(pb) = self.rigid_body_set.get(p.body_handle) {
                    let delta = *pb.translation() - spawn_pos;
                    let dist = delta.magnitude();
                    if dist < 2.5 {
                        let dir = if dist > 0.05 {
                            delta / dist
                        } else {
                            Vector3::new(0.0, 1.0, 0.0)
                        };
                        haunted_targets.push((p.rig.clone(), dir));
                    }
                }
            }
            for (rig, dir) in haunted_targets {
                apply_rig_impulse(
                    &rig,
                    &mut self.rigid_body_set,
                    dir * 4.5 + Vector3::new(0.0, 1.5, 0.0),
                    0.3,
                );
            }

            self.pending_events.push(SimEvent::GhostHaunt {
                ghost_id,
                player_id,
                target_player_id,
                position: [spawn_pos.x, spawn_pos.y, spawn_pos.z],
            });
        }
        Ok(())
    }

    pub fn use_skill(
        &mut self,
        player_id: Uuid,
        body_handle: RigidBodyHandle,
        look_yaw: f32,
    ) -> SimResult<()> {
        let skill_info = {
            let player = self
                .players
                .get(&player_id)
                .ok_or(SimError::PlayerNotFound(player_id))?;
            if player.skill_cooldown > 0.0
                || player.stun_timer > 0.0
                || player.ko_remaining > 0.0
                || player.freeze_timer > 0.0
                || player.taser_timer > 0.0
                || player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
            {
                return Ok(());
            }
            (
                player.plushie_type.clone(),
                player.stamina >= 20.0,
                player.team_id,
            )
        };

        let (ref plushie_type, has_stamina, shooter_team) = skill_info;
        if !has_stamina {
            return Ok(());
        }

        let skill_cd = match plushie_type.as_str() {
            "bu" | "bo" => 16.0,
            "mai" | "suong" | "bang" => 14.0,
            _ => 12.0,
        };
        if let Some(player) = self.players.get_mut(&player_id) {
            player.stamina -= 20.0;
            player.skill_cooldown = skill_cd;
            player.active_clip_override = Some((ClipId::for_species_skill(plushie_type), 0.0));
        }

        let player_pos = *self
            .rigid_body_set
            .get(body_handle)
            .ok_or(SimError::Physics("Player body missing".into()))?
            .translation();

        self.pending_events.push(SimEvent::SkillTriggered {
            player_id,
            plushie_type: plushie_type.clone(),
            position: [player_pos.x, player_pos.y, player_pos.z],
            look_yaw,
        });

        let target_data: Vec<(Uuid, RigHandles, Vector3<f32>, f32)> = self
            .players
            .iter()
            .filter(|(pid, p)| {
                **pid != player_id
                    && p.state != BMPlayerState::Eliminated
                    && p.state != BMPlayerState::Ghost
                    && p.invuln_timer <= 0.0
                    && !(self.team_mode && shooter_team.is_some() && p.team_id == shooter_team)
            })
            .filter_map(|(pid, target)| {
                self.rigid_body_set.get(target.body_handle).map(|t| {
                    let pos = *t.translation();
                    let dist = (pos - player_pos).magnitude();
                    (*pid, target.rig.clone(), pos, dist)
                })
            })
            .collect();

        let mut dizzy_hits: Vec<(Uuid, f32)> = Vec::new();
        let look_dir = forward_vec_from_yaw(look_yaw);

        match plushie_type.as_str() {
            "bo" => {
                let radius = 3.0;
                let force = 20.0;
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        let impulse = dir * force + Vector3::new(0.0, 5.0, 0.0);
                        apply_rig_impulse(rig, &mut self.rigid_body_set, impulse * 0.55, 0.45);
                        if let Some(t) = self.players.get_mut(pid) {
                            t.state = BMPlayerState::Tumbling;
                            t.stun_timer = 0.8;
                            t.muscle_strength = 0.3;
                        }
                        dizzy_hits.push((*pid, 28.0));
                    }
                }
            }
            "miu" => {
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let vel = *body_mut.linvel();
                    let horiz_sq = vel.x * vel.x + vel.z * vel.z;
                    if horiz_sq > 0.25 {
                        let speed_mult = 2.5;
                        body_mut.set_linvel(
                            Vector3::new(vel.x * speed_mult, vel.y, vel.z * speed_mult),
                            true,
                        );
                    } else {
                        body_mut.set_linvel(
                            Vector3::new(look_dir.x * 10.0, vel.y, look_dir.z * 10.0),
                            true,
                        );
                    }
                }
                if let Some(player) = self.players.get_mut(&player_id) {
                    player.stun_timer = 0.0;
                }
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 2.2 && *dist > 0.05 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) > 0.2 {
                            apply_rig_impulse(
                                rig,
                                &mut self.rigid_body_set,
                                (dir * 10.0 + Vector3::new(0.0, 2.0, 0.0)) * 0.45,
                                0.3,
                            );
                            dizzy_hits.push((*pid, 18.0));
                        }
                    }
                }
            }
            "mochi" => {
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let mut vel = *body_mut.linvel();
                    vel.y = 15.0;
                    body_mut.set_linvel(vel, true);
                }
                let radius = 2.5;
                let force = 15.0;
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 1e-4 {
                        let dir = (*tpos - player_pos).normalize();
                        apply_rig_impulse(rig, &mut self.rigid_body_set, dir * force * 0.55, 0.45);
                        dizzy_hits.push((*pid, 22.0));
                    }
                }
            }
            "bep" => {
                let cone_range = 4.0;
                let stun_duration = 1.5;
                for (pid, _rig, tpos, dist) in &target_data {
                    if *dist < cone_range && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) > 0.5 {
                            if let Some(t) = self.players.get_mut(pid) {
                                t.state = BMPlayerState::Stunned;
                                t.stun_timer = stun_duration;
                                t.muscle_strength = 0.3;
                            }
                            dizzy_hits.push((*pid, 35.0));
                        }
                    }
                }
            }
            "com" => {
                let fetch_range = 6.0;
                let mut closest_item: Option<(Uuid, RigidBodyHandle, Vector3<f32>)> = None;
                let mut closest_dist = fetch_range;
                for (item_id, item) in &self.ground_items {
                    if item.held_by.is_some() {
                        continue;
                    }
                    if let Some(ib) = self.rigid_body_set.get(item.body_handle) {
                        let dist = (ib.translation() - player_pos).magnitude();
                        if dist < closest_dist {
                            closest_dist = dist;
                            closest_item = Some((*item_id, item.body_handle, *ib.translation()));
                        }
                    }
                }
                if let Some((item_id, item_body, item_pos)) = closest_item {
                    let delta = player_pos - item_pos;
                    if delta.magnitude() > 1e-4 {
                        let dir = delta.normalize();
                        if let Some(ib_mut) = self.rigid_body_set.get_mut(item_body) {
                            let mass = ib_mut.mass().max(0.1);
                            ib_mut.apply_impulse(dir * (15.0 * mass), true);
                        }
                    }
                    if let Some(item) = self.ground_items.get_mut(&item_id) {
                        item.state = "fetched".into();
                    }
                }
            }
            "bong" => {
                let grab_range = 4.0;
                let pull_force = 12.0;
                let mut closest: Option<(Uuid, RigHandles, Vector3<f32>, f32)> = None;
                let mut closest_dist = grab_range;
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < closest_dist {
                        closest_dist = *dist;
                        closest = Some((*pid, rig.clone(), *tpos, *dist));
                    }
                }
                if let Some((target_id, rig, target_pos, _dist)) = closest {
                    let delta = player_pos - target_pos;
                    if delta.magnitude() > 1e-4 {
                        let dir = delta.normalize();
                        apply_rig_impulse(
                            &rig,
                            &mut self.rigid_body_set,
                            dir * pull_force * 0.55,
                            0.45,
                        );
                    }
                    dizzy_hits.push((target_id, 18.0));
                }
            }
            "hatde" => {
                if let Some(p) = self.players.get_mut(&player_id) {
                    p.dizzy = (p.dizzy - 30.0).max(0.0);
                }
                for i in 0..3 {
                    let angle = i as f32 * 2.0 * std::f32::consts::PI / 3.0;
                    let x = player_pos.x + angle.cos() * 1.5;
                    let z = player_pos.z + angle.sin() * 1.5;
                    let feather_id = self.next_deterministic_uuid();
                    self.spawn_ground_item(
                        feather_id,
                        "small_candy".into(),
                        Vector3::new(x, player_pos.y + 1.0, z),
                    );
                }
                let radius = 3.0;
                let force = 10.0;
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        apply_rig_impulse(rig, &mut self.rigid_body_set, dir * force * 0.55, 0.45);
                        dizzy_hits.push((*pid, 14.0));
                    }
                }
            }
            "bu" => {
                let radius = 3.5;
                let force = 25.0;
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < radius {
                        let delta = *tpos - player_pos;
                        let dir = if delta.magnitude() > 1e-4 {
                            delta.normalize()
                        } else {
                            Vector3::new(0.0, 0.0, 1.0)
                        };
                        let impulse = dir * force + Vector3::new(0.0, 10.0, 0.0);
                        apply_rig_impulse(rig, &mut self.rigid_body_set, impulse * 0.55, 0.45);
                        if let Some(t) = self.players.get_mut(pid) {
                            t.state = BMPlayerState::Ragdoll;
                            t.stun_timer = 1.0;
                            t.muscle_strength = 0.0;
                        }
                        dizzy_hits.push((*pid, 45.0));
                    }
                }
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let mut vel = *body_mut.linvel();
                    vel.y = -5.0;
                    body_mut.set_linvel(vel, true);
                }
            }
            "bang" => {
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let vel = *body_mut.linvel();
                    body_mut.set_linvel(
                        Vector3::new(look_dir.x * 9.0, vel.y, look_dir.z * 9.0),
                        true,
                    );
                }
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 3.5 && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) >= 0.35 {
                            apply_rig_impulse(
                                rig,
                                &mut self.rigid_body_set,
                                (dir * 12.0 + Vector3::new(0.0, 2.0, 0.0)) * 0.45,
                                0.35,
                            );
                            if let Some(target) = self.players.get_mut(pid) {
                                target.state = BMPlayerState::Stunned;
                                target.stun_timer = 0.5;
                                target.muscle_strength = 0.3;
                            }
                            dizzy_hits.push((*pid, 12.0));
                        }
                    }
                }
            }
            "suong" => {
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 3.2 && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        apply_rig_impulse(
                            rig,
                            &mut self.rigid_body_set,
                            (dir * 10.0 + Vector3::new(0.0, 3.0, 0.0)) * 0.45,
                            0.35,
                        );
                        if let Some(target) = self.players.get_mut(pid) {
                            target.state = BMPlayerState::Stunned;
                            target.stun_timer = 0.45;
                            target.muscle_strength = 0.3;
                        }
                        dizzy_hits.push((*pid, 15.0));
                    }
                }
            }
            "gai" => {
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 2.4 && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        apply_rig_impulse(
                            rig,
                            &mut self.rigid_body_set,
                            (dir * 15.0 + Vector3::new(0.0, 2.0, 0.0)) * 0.45,
                            0.4,
                        );
                        dizzy_hits.push((*pid, 16.0));
                    }
                }
            }
            "bot" => {
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 3.0 && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        apply_rig_impulse(
                            rig,
                            &mut self.rigid_body_set,
                            (dir * 9.0 + Vector3::new(0.0, 7.0, 0.0)) * 0.45,
                            0.35,
                        );
                        dizzy_hits.push((*pid, 10.0));
                    }
                }
            }
            "li" => {
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let vel = *body_mut.linvel();
                    body_mut.set_linvel(
                        Vector3::new(look_dir.x * 10.0, vel.y, look_dir.z * 10.0),
                        true,
                    );
                }
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 3.0 && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) >= 0.25 {
                            apply_rig_impulse(
                                rig,
                                &mut self.rigid_body_set,
                                (dir * 11.0 + Vector3::new(0.0, 3.0, 0.0)) * 0.45,
                                0.35,
                            );
                            dizzy_hits.push((*pid, 14.0));
                        }
                    }
                }
            }
            "mai" => {
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < 2.8 && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) >= 0.1 {
                            apply_rig_impulse(
                                rig,
                                &mut self.rigid_body_set,
                                (dir * 14.0 + Vector3::new(0.0, 4.0, 0.0)) * 0.5,
                                0.45,
                            );
                            if let Some(target) = self.players.get_mut(pid) {
                                target.state = BMPlayerState::Stunned;
                                target.stun_timer = 0.8;
                                target.muscle_strength = 0.3;
                            }
                            dizzy_hits.push((*pid, 22.0));
                        }
                    }
                }
            }
            _ => {}
        }

        for (pid, amt) in dizzy_hits {
            self.add_player_dizzy_from(pid, amt.min(40.0), Some(player_id));
        }

        Ok(())
    }

    pub fn spawn_ground_item(&mut self, item_id: Uuid, item_type: String, position: Vector3<f32>) {
        self.spawn_ground_item_with_state(item_id, item_type, position, "spawned".into(), None);
    }

    fn spawn_ground_item_with_state(
        &mut self,
        item_id: Uuid,
        item_type: String,
        position: Vector3<f32>,
        state: String,
        fuse_override: Option<f32>,
    ) {
        let body = RigidBodyBuilder::dynamic()
            .translation(position)
            .ccd_enabled(true)
            .build();
        let body_handle = self.rigid_body_set.insert(body);

        let collider = collider_for_item(&item_type);
        let collider_handle =
            self.collider_set
                .insert_with_parent(collider, body_handle, &mut self.rigid_body_set);

        let fuse_timer = if item_type == "bomb" {
            Some(fuse_override.unwrap_or(DEFAULT_BOMB_FUSE_SECS))
        } else {
            fuse_override
        };
        let max_durability = default_durability_for_item(&item_type);

        self.ground_items.insert(
            item_id,
            GroundItemPhysics {
                id: item_id,
                item_type: item_type.clone(),
                body_handle,
                collider_handle,
                held_by: None,
                hold_joint: None,
                state,
                fuse_timer,
                durability: max_durability,
                max_durability,
                ammo_cooldown: 0.0,
                owner_id: None,
                is_projectile: false,
                projectile_vel: None,
                lifetime: None,
            },
        );
        self.pending_events.push(SimEvent::ItemSpawned {
            item_id,
            item_type,
            position: [position.x, position.y, position.z],
        });
    }

    fn spawn_random_item(&mut self) {
        if self.mutators.no_weapons {
            return;
        }
        let idx = self.rng.gen_range(0..ALL_SPAWNABLE_WEAPONS.len());
        let item_type = ALL_SPAWNABLE_WEAPONS[idx].to_string();
        let half_x = (self.map_config.arena.half_extents[0] * 0.65).max(1.5);
        let half_z = (self.map_config.arena.half_extents[2] * 0.65).max(1.5);
        let x = self.rng.gen_range(-half_x..half_x);
        let z = self.rng.gen_range(-half_z..half_z);
        let item_id = self.next_deterministic_uuid();
        self.spawn_ground_item(
            item_id,
            item_type,
            Vector3::new(x, self.map_config.arena.floor_y + 8.0, z),
        );
    }

    pub fn step(&mut self, inputs: Vec<ClientInput>) -> SimResult<()> {
        let mut supplied_ids: Vec<Uuid> = Vec::with_capacity(inputs.len());
        for input in inputs {
            supplied_ids.push(input.player_id);
            let _ = self.process_input(input.player_id, &input);
        }

        if self.phase == BMPhase::Scramble && !self.bot_difficulties.is_empty() {
            let bot_inputs: Vec<ClientInput> = {
                let ctx = BotEvalContext {
                    tick: self.tick,
                    mode: self.active_mode,
                    team_mode: self.team_mode,
                    arena: &self.map_config.arena,
                    knockout_zone: self.knockout_zone.as_ref(),
                    color_rush: &self.color_rush,
                    candy_rush: &self.candy_rush,
                    players: &self.players,
                    ground_items: &self.ground_items,
                    ghosts: &self.ghosts,
                    rigid_body_set: &self.rigid_body_set,
                };
                self.bot_difficulties
                    .iter()
                    .filter(|(bot_id, _)| !supplied_ids.contains(bot_id))
                    .enumerate()
                    .filter_map(|(idx, (bot_id, diff))| {
                        compute_bot_input(*bot_id, *diff, &ctx, idx as u32)
                    })
                    .collect()
            };
            for bot_input in bot_inputs {
                supplied_ids.push(bot_input.player_id);
                let _ = self.process_input(bot_input.player_id, &bot_input);
            }
        }

        // Apply passive conveyor surface drift to idle grounded players that did not send input this tick.
        let collider_friction = self
            .arena_floor_collider
            .and_then(|ch| self.collider_set.get(ch))
            .map(|c| c.friction())
            .unwrap_or(0.6);
        let idle_conveyor_targets: Vec<(RigidBodyHandle, SurfacePhysicsProfile)> = self
            .players
            .iter()
            .filter_map(|(pid, player)| {
                if supplied_ids.contains(pid)
                    || !player.is_grounded
                    || player.ko_remaining > 0.0
                    || player.stun_timer > 0.0
                    || player.state == BMPlayerState::Eliminated
                    || player.state == BMPlayerState::Ghost
                {
                    return None;
                }
                let pos = *self.rigid_body_set.get(player.body_handle)?.translation();
                let mut profile = surface_profile_for_map_at(self.map_id, pos);
                profile.friction = profile.friction.min(collider_friction);
                if profile.conveyor_vel.magnitude_squared() > 1e-6 {
                    Some((player.body_handle, profile))
                } else {
                    None
                }
            })
            .collect();
        for (body_handle, profile) in idle_conveyor_targets {
            if let Some(body) = self.rigid_body_set.get_mut(body_handle) {
                let linvel = *body.linvel();
                let next = compute_inertial_velocity_with_surface(
                    linvel,
                    Vector3::zeros(),
                    true,
                    profile,
                    FIXED_TIMESTEP,
                );
                body.set_linvel(next, true);
            }
        }

        let mash_players: Vec<Uuid> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.ko_remaining <= 0.0 && p.stun_timer > 0.0 && p.mash_accumulator > 3.0
            })
            .map(|(id, _)| *id)
            .collect();

        let mut exhausted_grabbers: Vec<Uuid> = Vec::new();
        for (pid, player) in self.players.iter_mut() {
            player.anim_time += FIXED_TIMESTEP;
            if player.last_slap_time > 0.0 {
                player.last_slap_time -= FIXED_TIMESTEP;
            }
            if player.jump_cooldown > 0.0 {
                player.jump_cooldown -= FIXED_TIMESTEP;
            }
            if player.dash_cooldown > 0.0 {
                player.dash_cooldown -= FIXED_TIMESTEP;
            }
            if player.roll_cooldown > 0.0 {
                player.roll_cooldown = (player.roll_cooldown - FIXED_TIMESTEP).max(0.0);
            }
            if player.roll_timer > 0.0 {
                player.roll_timer = (player.roll_timer - FIXED_TIMESTEP).max(0.0);
            }
            if player.invuln_timer > 0.0 {
                player.invuln_timer = (player.invuln_timer - FIXED_TIMESTEP).max(0.0);
            }
            if player.skill_cooldown > 0.0 {
                player.skill_cooldown -= FIXED_TIMESTEP;
            }
            if let Some(mv) = player.active_move {
                if mv != CombatMove::ChargeWindup {
                    player.active_move_timer += FIXED_TIMESTEP;
                    if player.active_move_timer >= 0.45 {
                        player.active_move = None;
                        player.active_move_timer = 0.0;
                    }
                }
            }
            if let Some((clip, t)) = player.active_clip_override {
                let next_t = t + FIXED_TIMESTEP;
                if !clip.is_looping() && next_t >= get_clip(clip).duration_sec() {
                    player.active_clip_override = None;
                } else {
                    player.active_clip_override = Some((clip, next_t));
                }
            }
            if player.freeze_timer > 0.0 {
                player.freeze_timer = (player.freeze_timer - FIXED_TIMESTEP).max(0.0);
            }
            if player.taser_timer > 0.0 {
                player.taser_timer = (player.taser_timer - FIXED_TIMESTEP).max(0.0);
            }

            // Update enhanced movement timers
            if player.coyote_timer > 0.0 {
                player.coyote_timer = (player.coyote_timer - FIXED_TIMESTEP).max(0.0);
            }
            if player.jump_buffer_timer > 0.0 {
                player.jump_buffer_timer = (player.jump_buffer_timer - FIXED_TIMESTEP).max(0.0);
            }
            // Update jump hold timer when jump is held
            // Note: This is set in process_input when JUMP is pressed
            if player.crouch_cooldown > 0.0 {
                player.crouch_cooldown = (player.crouch_cooldown - FIXED_TIMESTEP).max(0.0);
            }

            let was_ko = player.ko_remaining > 0.0;
            if was_ko {
                player.ko_remaining = (player.ko_remaining - FIXED_TIMESTEP).max(0.0);
                player.stun_timer = player.ko_remaining;
                player.muscle_strength = 0.0;
                if player.ko_remaining <= 0.0 {
                    player.dizzy = KO_WAKEUP_DIZZY;
                    player.invuln_timer = KO_WAKEUP_INVULN_SECS;
                    player.recovery_start_muscle = 0.0;
                    player.state = BMPlayerState::Recovering;
                    player.recovery_timer = RECOVERY_DURATION_SECS;
                }
            } else {
                if player.dizzy_decay_delay > 0.0 {
                    player.dizzy_decay_delay -= FIXED_TIMESTEP;
                } else if player.dizzy > 0.0 {
                    player.dizzy = (player.dizzy - DIZZY_DECAY_PER_SEC * FIXED_TIMESTEP).max(0.0);
                }

                if player.stun_timer > 0.0 {
                    player.stun_timer -= FIXED_TIMESTEP;
                    if player.stun_timer <= 0.0
                        && matches!(
                            player.state,
                            BMPlayerState::Stunned
                                | BMPlayerState::Tumbling
                                | BMPlayerState::Ragdoll
                        )
                    {
                        player.recovery_start_muscle = player.muscle_strength;
                        player.state = BMPlayerState::Recovering;
                        player.recovery_timer = RECOVERY_DURATION_SECS;
                    }
                }
            }

            if player.recovery_timer > 0.0 {
                player.recovery_timer -= FIXED_TIMESTEP;
                if player.recovery_timer <= 0.0 {
                    player.state = BMPlayerState::Idle;
                    player.muscle_strength = 1.0;
                }
            }
            if player.mash_accumulator > 0.0 {
                player.mash_accumulator = (player.mash_accumulator - 2.0 * FIXED_TIMESTEP).max(0.0);
            }
            if player.is_blocking {
                player.stamina =
                    (player.stamina - STAMINA_BLOCK_DRAIN_PER_SEC * FIXED_TIMESTEP).max(0.0);
                if player.stamina <= 0.0 {
                    player.is_blocking = false;
                    player.stun_timer = player.stun_timer.max(0.6);
                    player.state = BMPlayerState::Stunned;
                }
            } else if player.ledge_grab_state == LedgeGrabState::Hang {
                player.stamina =
                    (player.stamina - STAMINA_LEDGE_DRAIN_PER_SEC * FIXED_TIMESTEP).max(0.0);
                if player.stamina <= 0.0 {
                    player.ledge_grab_state = LedgeGrabState::Fall;
                }
            } else if player.left_grab.is_some()
                || player.right_grab.is_some()
                || player.grab_target.is_some()
            {
                player.stamina =
                    (player.stamina - STAMINA_GRAB_DRAIN_PER_SEC * FIXED_TIMESTEP).max(0.0);
                if player.stamina <= 0.0 {
                    exhausted_grabbers.push(*pid);
                }
            } else if player.stamina < player.max_stamina {
                player.stamina =
                    (player.stamina + STAMINA_REGEN_RATE * FIXED_TIMESTEP).min(player.max_stamina);
            }
        }

        for pid in exhausted_grabbers {
            self.release_hand_grab(pid, true);
            self.release_hand_grab(pid, false);
            if let Some(grabber) = self.players.get_mut(&pid) {
                if let Some(grab_joint) = grabber.grab_joint.take() {
                    self.impulse_joint_set.remove(grab_joint, true);
                }
                grabber.grab_target = None;
                if grabber.state == BMPlayerState::Grabbing {
                    grabber.state = BMPlayerState::Idle;
                }
            }
        }

        for item in self.ground_items.values_mut() {
            if item.ammo_cooldown > 0.0 {
                item.ammo_cooldown = (item.ammo_cooldown - FIXED_TIMESTEP).max(0.0);
            }
        }

        for mash_id in mash_players {
            let grabber_ids: Vec<Uuid> = self
                .players
                .iter()
                .filter(|(_, p)| {
                    p.grab_target == Some(mash_id)
                        || p.left_grab.as_ref().is_some_and(|g| {
                            matches!(g.target, HandGrabTarget::PlayerLimb { player_id, .. } if player_id == mash_id)
                        })
                        || p.right_grab.as_ref().is_some_and(|g| {
                            matches!(g.target, HandGrabTarget::PlayerLimb { player_id, .. } if player_id == mash_id)
                        })
                })
                .map(|(id, _)| *id)
                .collect();
            for grabber_id in &grabber_ids {
                self.release_hand_grab(*grabber_id, true);
                self.release_hand_grab(*grabber_id, false);
                if let Some(grabber) = self.players.get_mut(grabber_id) {
                    if let Some(grab_joint) = grabber.grab_joint.take() {
                        self.impulse_joint_set.remove(grab_joint, true);
                    }
                    grabber.grab_target = None;
                }
            }
            if let Some(player) = self.players.get_mut(&mash_id) {
                player.recovery_start_muscle = player.muscle_strength;
                player.stun_timer = 0.0;
                player.state = BMPlayerState::Recovering;
                player.recovery_timer = RECOVERY_DURATION_SECS;
                player.mash_accumulator = 0.0;
            }
        }

        for ghost in self.ghosts.values_mut() {
            if ghost.haunt_cooldown > 0.0 {
                ghost.haunt_cooldown = (ghost.haunt_cooldown - FIXED_TIMESTEP).max(0.0);
            }
            ghost.position += ghost.velocity * FIXED_TIMESTEP;
            let floor_y = self.map_config.arena.floor_y;
            ghost.position.x = ghost.position.x.clamp(-20.0, 20.0);
            ghost.position.y = ghost.position.y.clamp(floor_y + 0.8, floor_y + 12.0);
            ghost.position.z = ghost.position.z.clamp(-20.0, 20.0);
            ghost.velocity *= 0.90;
        }

        if self.chaos_card_timer > 0.0 {
            self.chaos_card_timer -= FIXED_TIMESTEP;
            if self.chaos_card_timer <= 0.0 {
                self.restore_after_chaos_card();
            }
        }

        if self.phase == BMPhase::Scramble
            && self.active_mode != BMGameMode::PlushieKnockout
            && self.active_chaos_card.is_none()
        {
            self.next_chaos_card_timer -= FIXED_TIMESTEP;
            if self.next_chaos_card_timer <= 0.0 {
                self.next_chaos_card_timer = 25.0 + self.rng.gen_range(0.0..10.0);
                if !self.chaos_cards.is_empty() {
                    let idx = self.rng.gen_range(0..self.chaos_cards.len());
                    let card = self.chaos_cards[idx].clone();
                    self.apply_chaos_card(card);
                }
            }
        }

        if self.phase == BMPhase::Scramble {
            self.item_spawn_timer -= FIXED_TIMESTEP;
            if self.item_spawn_timer <= 0.0 {
                self.item_spawn_timer = 8.0;
                self.spawn_random_item();
            }
        }

        for (pid, player) in self.players.iter_mut() {
            update_player_muscle_strength(player, FIXED_TIMESTEP);

            // Auto-toggle limb self-collision: ON during Stunned / Ragdoll / Tumbling / KO
            // to prevent limb-torso interpenetration, OFF during active movement/idle so limbs
            // don't snag against PD motors.
            let should_enable_self_collision = player.state != BMPlayerState::Eliminated
                && player.state != BMPlayerState::Ghost
                && (player.ko_remaining > 0.0
                    || matches!(
                        player.state,
                        BMPlayerState::Stunned
                            | BMPlayerState::Ragdoll
                            | BMPlayerState::Recovering
                            | BMPlayerState::KoFront
                            | BMPlayerState::KoBack
                            | BMPlayerState::KoSide
                    ));
            if player.self_collision_active != should_enable_self_collision {
                player.self_collision_active = should_enable_self_collision;
                player.rig.set_self_collision_enabled(
                    &mut self.collider_set,
                    should_enable_self_collision,
                );
            }

            if player.taser_timer > 0.0 {
                let sign = if ((self.tick as u128 ^ pid.as_u128()) & 1) == 0 {
                    1.0
                } else {
                    -1.0
                };
                if let Some(pelvis) = self.rigid_body_set.get_mut(player.rig.pelvis) {
                    pelvis.apply_torque_impulse(Vector3::new(sign * 0.21, 0.0, -sign * 0.16), true);
                }
            }

            if player.ko_remaining > 0.0
                || player.freeze_timer > 0.0
                || player.taser_timer > 0.0
                || player.stun_timer > 0.0
                || player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
            {
                player.upright_correction = 0.0;
                continue;
            }

            let target_correction = match player.state {
                BMPlayerState::Idle | BMPlayerState::Running | BMPlayerState::Jumping => 1.0,
                BMPlayerState::Dashing
                | BMPlayerState::Slapping
                | BMPlayerState::Grabbing
                | BMPlayerState::Throwing => 0.85,
                BMPlayerState::Recovering => {
                    (1.0_f32 - player.recovery_timer / RECOVERY_DURATION_SECS).clamp(0.0, 1.0)
                }
                BMPlayerState::Tumbling | BMPlayerState::Stunned | BMPlayerState::Ragdoll => 0.0,
                BMPlayerState::LedgeHanging | BMPlayerState::LedgeClimbing => 0.4,
                _ => 0.0,
            };

            let lerp_speed = if target_correction < player.upright_correction {
                0.35
            } else {
                0.2
            };
            player.upright_correction = (player.upright_correction
                + (target_correction - player.upright_correction) * lerp_speed)
                .clamp(0.0, 1.0);

            if player.state == BMPlayerState::Ragdoll && player.upright_correction > 0.5 {
                player.recovery_start_muscle = player.muscle_strength;
                player.state = BMPlayerState::Recovering;
                player.recovery_timer = RECOVERY_DURATION_SECS;
            }
        }

        // Drive 12-bone Active Ragdoll PD motors using clip pose library + Pelvis/Chest upright stabilization.
        for player in self.players.values() {
            if player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost {
                continue;
            }
            let horiz_speed = self
                .rigid_body_set
                .get(player.body_handle)
                .map(|b| Vector3::new(b.linvel().x, 0.0, b.linvel().z).magnitude())
                .unwrap_or(0.0);

            RigBuilder::drive_active_ragdoll_with_context(
                &player.rig,
                &mut self.rigid_body_set,
                &mut self.impulse_joint_set,
                player.state,
                player.muscle_strength,
                player.upright_correction,
                player.is_grounded,
                horiz_speed,
                player.anim_time,
                player.last_look_yaw,
                FIXED_TIMESTEP,
                player.active_move,
                player.active_move_timer,
                player.active_clip_override,
                player.ko_remaining,
                player.left_grab.is_some(),
                player.right_grab.is_some(),
            );

            // Chibi leg suspension spring: keeps pelvis cleanly supported at ~0.34m above floor
            // while standing/running/fighting so small leg colliders don't buckle and drag pelvis,
            // and drops completely to zero whenever stunned, tumbling, ragdolled, or KO'd.
            let support = (player.upright_correction * player.muscle_strength).clamp(0.0, 1.0);
            let is_jumping_up = player.state == BMPlayerState::Jumping
                && self
                    .rigid_body_set
                    .get(player.rig.pelvis)
                    .is_some_and(|b| b.linvel().y > 0.2);
            if player.is_grounded && support > 0.25 && !is_jumping_up {
                let target_offset = if player.is_crouching { 0.22 } else { 0.34 };
                let target_y =
                    self.map_config.arena.floor_y + target_offset * player.current_scale.max(0.5);
                if let Some(pelvis) = self.rigid_body_set.get_mut(player.rig.pelvis) {
                    let cur_y = pelvis.translation().y;
                    let vy = pelvis.linvel().y;
                    let err_y = (target_y - cur_y).clamp(-0.25, 0.25);
                    if err_y > -0.05 {
                        // Scale by ~3.1x pelvis mass to support the full ~1.0kg 12-bone rig + 9.81 gravity feedforward.
                        let effective_mass = pelvis.mass().max(0.1) * 3.1;
                        let accel_y = (err_y * 280.0 - vy * 28.0 + 9.81).clamp(-15.0, 90.0);
                        pelvis.apply_impulse(
                            Vector3::new(0.0, accel_y * effective_mass * FIXED_TIMESTEP, 0.0),
                            true,
                        );
                    }
                }
            }
        }

        self.check_overstretched_hand_grabs();

        // Hit pause time dilation: if active (timer > one frame), use reduced timestep (10% speed)
        let mut integration_params = self.integration_parameters;
        if self.hit_pause_timer > FIXED_TIMESTEP {
            // 10% speed = 10x slowdown
            integration_params.dt = FIXED_TIMESTEP * 0.1;
            self.hit_pause_timer = (self.hit_pause_timer - FIXED_TIMESTEP).max(0.0);
        } else {
            integration_params.dt = FIXED_TIMESTEP;
            if self.hit_pause_timer > 0.0 {
                self.hit_pause_timer = (self.hit_pause_timer - FIXED_TIMESTEP).max(0.0);
            }
        }

        self.physics_pipeline.step(
            &self.gravity,
            &integration_params,
            &mut self.island_manager,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            &mut self.multibody_joint_set,
            &mut self.ccd_solver,
            Some(&mut self.query_pipeline),
            &self.physics_hooks,
            &self.contact_collector,
        );

        // Guard against Rapier impulse-joint / self-collision solver spikes launching ragdolls to infinity.
        const MAX_RAGDOLL_LINVEL: f32 = 28.0;
        for player in self.players.values() {
            for &bh in &player.rig.bones {
                if let Some(body) = self.rigid_body_set.get_mut(bh) {
                    let lv = *body.linvel();
                    let lv_mag = lv.magnitude();
                    if lv_mag > MAX_RAGDOLL_LINVEL && lv_mag.is_finite() {
                        body.set_linvel(lv * (MAX_RAGDOLL_LINVEL / lv_mag), false);
                    }
                }
            }
        }

        self.process_contact_force_events();
        self.update_hand_grabs_and_tethers();
        self.update_player_grounded_state();
        self.update_ledge_grab_state();
        self.update_mode_logic();
        if self.phase == BMPhase::Countdown {
            for player in self.players.values() {
                if let Some(pelvis) = self.rigid_body_set.get_mut(player.rig.pelvis) {
                    let lv = *pelvis.linvel();
                    let av = *pelvis.angvel();
                    pelvis.set_linvel(Vector3::new(lv.x * 0.80, lv.y.min(0.5), lv.z * 0.80), true);
                    pelvis.set_angvel(av * 0.75, true);
                }
            }
        }
        self.update_hazards();
        self.check_eliminations();
        self.update_phase();

        self.tick += 1;
        self.record_position_history();
        if self.round_timer > 0.0 {
            self.round_timer = (self.round_timer - FIXED_TIMESTEP).max(0.0);
        }

        Ok(())
    }

    fn process_contact_force_events(&mut self) {
        let contacts = self.contact_collector.drain_sorted();
        if contacts.is_empty() {
            return;
        }

        let mut collider_owner: BTreeMap<(u32, u32), (Uuid, usize)> = BTreeMap::new();
        for (pid, player) in &self.players {
            if player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost {
                continue;
            }
            for (idx, &ch) in player.rig.colliders.iter().enumerate() {
                collider_owner.insert(ch.into_raw_parts(), (*pid, idx));
            }
        }

        let mut dizzy_adds: BTreeMap<Uuid, f32> = BTreeMap::new();
        for (c1, c2, impulse) in contacts {
            if impulse < 2.4 {
                continue;
            }
            let owner1 = collider_owner.get(&c1.into_raw_parts()).copied();
            let owner2 = collider_owner.get(&c2.into_raw_parts()).copied();

            let pairs = [(owner1, owner2), (owner2, owner1)];
            for (victim, other) in pairs {
                let Some((vid, bone_i)) = victim else {
                    continue;
                };
                if other.is_some_and(|(oid, _)| oid == vid) {
                    continue;
                }
                let mult = match bone_i {
                    x if x == bone_idx::HEAD => 1.0,
                    x if x == bone_idx::CHEST => 0.5,
                    _ => continue,
                };
                let threshold = if other.is_some() { 2.4 } else { 4.8 };
                if impulse <= threshold {
                    continue;
                }
                let gain = ((impulse - threshold) * 6.0 * mult).clamp(1.5, 32.0);
                let entry = dizzy_adds.entry(vid).or_insert(0.0);
                *entry = (*entry + gain).min(55.0);
            }
        }

        for (vid, amt) in dizzy_adds {
            self.add_player_dizzy(vid, amt);
        }
    }

    fn check_overstretched_hand_grabs(&mut self) {
        let mut to_release: Vec<(Uuid, bool)> = Vec::new();
        for (pid, player) in &self.players {
            if player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
                || player.ko_remaining > 0.0
            {
                if player.left_grab.is_some() {
                    to_release.push((*pid, true));
                }
                if player.right_grab.is_some() {
                    to_release.push((*pid, false));
                }
                continue;
            }
            for (is_left, hand_opt) in [
                (true, player.left_grab.as_ref()),
                (false, player.right_grab.as_ref()),
            ] {
                let Some(hand) = hand_opt else {
                    continue;
                };
                if self.impulse_joint_set.get(hand.joint_handle).is_none() {
                    to_release.push((*pid, is_left));
                    continue;
                }
                let hand_body = if is_left {
                    player.rig.forearm_l
                } else {
                    player.rig.forearm_r
                };
                let target_body = match hand.target {
                    HandGrabTarget::PlayerLimb { body_handle, .. }
                    | HandGrabTarget::GroundItem { body_handle, .. }
                    | HandGrabTarget::WallLedge { body_handle, .. } => body_handle,
                };
                if let (Some(hb), Some(tb)) = (
                    self.rigid_body_set.get(hand_body),
                    self.rigid_body_set.get(target_body),
                ) {
                    let dist = (*hb.translation() - *tb.translation()).magnitude();
                    let stretch_force = (dist - 1.1).max(0.0) * 140.0;
                    if dist > 2.8 || stretch_force > hand.break_force {
                        to_release.push((*pid, is_left));
                    }
                }
            }
        }
        for (pid, is_left) in to_release {
            self.release_hand_grab(pid, is_left);
        }
    }

    fn update_hand_grabs_and_tethers(&mut self) {
        self.check_overstretched_hand_grabs();
        let mut to_release: Vec<(Uuid, bool)> = Vec::new();
        let mut carry_lifts: Vec<(RigidBodyHandle, f32)> = Vec::new();

        for (pid, player) in &self.players {
            if player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
                || player.ko_remaining > 0.0
            {
                if player.left_grab.is_some() {
                    to_release.push((*pid, true));
                }
                if player.right_grab.is_some() {
                    to_release.push((*pid, false));
                }
                continue;
            }

            let two_handed = player.left_grab.is_some() && player.right_grab.is_some();
            for (is_left, hand_opt) in [
                (true, player.left_grab.as_ref()),
                (false, player.right_grab.as_ref()),
            ] {
                let Some(hand) = hand_opt else {
                    continue;
                };
                if self.impulse_joint_set.get(hand.joint_handle).is_none() {
                    to_release.push((*pid, is_left));
                    continue;
                }
                let hand_body = if is_left {
                    player.rig.forearm_l
                } else {
                    player.rig.forearm_r
                };
                let target_body = match hand.target {
                    HandGrabTarget::PlayerLimb {
                        player_id: tid,
                        body_handle,
                    } => {
                        let invalid_target = self.players.get(&tid).is_none_or(|t| {
                            t.state == BMPlayerState::Eliminated || t.state == BMPlayerState::Ghost
                        });
                        if invalid_target {
                            to_release.push((*pid, is_left));
                            continue;
                        }
                        if two_handed && is_left {
                            carry_lifts.push((body_handle, 18.0));
                        }
                        body_handle
                    }
                    HandGrabTarget::GroundItem {
                        item_id,
                        body_handle,
                    } => {
                        if !self.ground_items.contains_key(&item_id) {
                            to_release.push((*pid, is_left));
                            continue;
                        }
                        if two_handed && is_left {
                            carry_lifts.push((body_handle, 15.0));
                        }
                        body_handle
                    }
                    HandGrabTarget::WallLedge { body_handle, .. } => body_handle,
                };

                if let (Some(hb), Some(tb)) = (
                    self.rigid_body_set.get(hand_body),
                    self.rigid_body_set.get(target_body),
                ) {
                    let dist = (*hb.translation() - *tb.translation()).magnitude();
                    let stretch_force = (dist - 1.1).max(0.0) * 140.0;
                    if dist > 2.8 || stretch_force > hand.break_force {
                        to_release.push((*pid, is_left));
                    }
                }
            }
        }

        for (pid, is_left) in to_release {
            self.release_hand_grab(pid, is_left);
        }

        for (bh, strength) in carry_lifts {
            if let Some(b) = self.rigid_body_set.get_mut(bh) {
                let mass = b.mass().max(0.2);
                b.apply_impulse(
                    Vector3::new(0.0, strength * mass * FIXED_TIMESTEP, 0.0),
                    true,
                );
            }
        }

        // Update Plunger Crossbow tethers pulling victims toward shooters.
        let mut active_pulls = std::mem::take(&mut self.tether_pulls);
        let mut impulses: Vec<(RigidBodyHandle, Vector3<f32>)> = Vec::new();
        active_pulls.retain_mut(|t| {
            t.remaining -= FIXED_TIMESTEP;
            if t.remaining <= 0.0 {
                if let Some(jh) = t.joint_handle.take() {
                    self.impulse_joint_set.remove(jh, true);
                }
                return false;
            }
            if let (Some(shooter), Some(target)) = (
                self.players.get(&t.shooter_id),
                self.players.get(&t.target_id),
            ) {
                if shooter.state == BMPlayerState::Eliminated
                    || target.state == BMPlayerState::Eliminated
                {
                    return false;
                }
                if let (Some(sb), Some(tb)) = (
                    self.rigid_body_set.get(shooter.body_handle),
                    self.rigid_body_set.get(target.body_handle),
                ) {
                    let delta = *sb.translation() - *tb.translation();
                    let dist = delta.magnitude();
                    if dist > 1.0 && dist < 12.0 {
                        let dir = delta / dist;
                        impulses.push((target.rig.chest, dir * (22.0 * FIXED_TIMESTEP)));
                        impulses.push((target.rig.pelvis, dir * (22.0 * FIXED_TIMESTEP)));
                    }
                }
            }
            true
        });
        for (bh, imp) in impulses {
            if let Some(b) = self.rigid_body_set.get_mut(bh) {
                b.apply_impulse(imp, true);
            }
        }
        self.tether_pulls = active_pulls;
    }

    fn ensure_giant_candy_spawned(&mut self) {
        if self.active_mode != BMGameMode::GummyCandyRush {
            return;
        }
        let exists = self
            .candy_rush
            .giant_candy_id
            .is_some_and(|id| self.ground_items.contains_key(&id));
        if !exists {
            let candy_id = self.next_deterministic_uuid();
            self.candy_rush.giant_candy_id = Some(candy_id);
            let pos = Vector3::new(0.0, self.map_config.arena.floor_y + 1.2, 0.0);
            self.spawn_ground_item(candy_id, "giant_candy".into(), pos);
        }
    }

    fn update_mode_logic(&mut self) {
        if self.phase != BMPhase::Scramble {
            return;
        }

        match self.active_mode {
            BMGameMode::ColorRush => {
                self.color_rush.cycle_timer += FIXED_TIMESTEP;
                if !self.color_rush.is_dropped
                    && self.color_rush.cycle_timer >= COLOR_RUSH_DROP_AT_SECS
                {
                    self.color_rush.is_dropped = true;
                    let safe = self.color_rush.safe_color.clone().unwrap_or_default();
                    for tile in self.color_rush.tiles.values_mut() {
                        if tile.color != safe {
                            tile.dropped = true;
                            let dropped_pos = tile.origin + Vector3::new(0.0, -12.0, 0.0);
                            if let Some(b) = self.rigid_body_set.get_mut(tile.body_handle) {
                                b.set_next_kinematic_translation(dropped_pos);
                                b.set_translation(dropped_pos, true);
                            }
                            if let Some(col) = self.collider_set.get_mut(tile.collider_handle) {
                                col.set_collision_groups(InteractionGroups::none());
                            }
                        }
                    }
                }
                if self.color_rush.cycle_timer >= COLOR_RUSH_CYCLE_SECS {
                    self.assign_new_color_rush_round();
                }
            }
            BMGameMode::GummyCandyRush => {
                self.ensure_giant_candy_spawned();

                let small_count = self
                    .ground_items
                    .values()
                    .filter(|g| g.item_type == "small_candy")
                    .count();
                self.candy_rush.small_candy_timer -= FIXED_TIMESTEP;
                if self.candy_rush.small_candy_timer <= 0.0 {
                    self.candy_rush.small_candy_timer = 4.0;
                    if small_count < 6 {
                        let cid = self.next_deterministic_uuid();
                        let hx = (self.map_config.arena.half_extents[0] * 0.45).max(1.0);
                        let hz = (self.map_config.arena.half_extents[2] * 0.45).max(1.0);
                        let x = self.rng.gen_range(-hx..hx);
                        let z = self.rng.gen_range(-hz..hz);
                        self.spawn_ground_item(
                            cid,
                            "small_candy".into(),
                            Vector3::new(x, self.map_config.arena.floor_y + 1.5, z),
                        );
                    }
                }

                // Giant Candy cooperative haul & snapshot tracking
                if let Some(giant_id) = self.candy_rush.giant_candy_id {
                    let mut carriers: Vec<Uuid> = Vec::new();
                    let mut haul_dir = Vector3::zeros();
                    for (pid, p) in &self.players {
                        if p.state == BMPlayerState::Eliminated || p.state == BMPlayerState::Ghost {
                            continue;
                        }
                        let holds_giant = p.held_item.is_some_and(|(id, _)| id == giant_id)
                            || p.left_grab.as_ref().is_some_and(|g| {
                                matches!(g.target, HandGrabTarget::GroundItem { item_id, .. } if item_id == giant_id)
                            })
                            || p.right_grab.as_ref().is_some_and(|g| {
                                matches!(g.target, HandGrabTarget::GroundItem { item_id, .. } if item_id == giant_id)
                            });
                        if holds_giant {
                            carriers.push(*pid);
                            haul_dir += forward_vec_from_yaw(p.last_look_yaw);
                        }
                    }

                    let holder_count = carriers.len().min(u8::MAX as usize) as u8;
                    if !carriers.is_empty() && haul_dir.magnitude_squared() > 1e-4 {
                        let dir = haul_dir.normalize();
                        // Single carrier moves heavy candy slowly; 2+ teammates haul at full speed!
                        let haul_speed = if carriers.len() >= 2 { 8.5 } else { 3.5 };
                        if let Some(g) = self.ground_items.get(&giant_id) {
                            if let Some(gb) = self.rigid_body_set.get_mut(g.body_handle) {
                                let mass = gb.mass().max(0.5);
                                gb.apply_impulse(
                                    dir * (haul_speed * mass * FIXED_TIMESTEP * 2.5),
                                    true,
                                );
                            }
                        }
                    }

                    let giant_pos = self
                        .ground_items
                        .get(&giant_id)
                        .and_then(|g| self.rigid_body_set.get(g.body_handle))
                        .map(|b| {
                            let t = b.translation();
                            [t.x, t.y, t.z]
                        })
                        .unwrap_or([0.0, self.map_config.arena.floor_y + 1.0, 0.0]);
                    self.candy_rush.last_giant_candy_snapshot = Some(GiantCandySnapshot {
                        position: giant_pos,
                        carrier_ids: carriers.iter().map(|id| id.to_string()).collect(),
                        holder_count,
                    });
                }

                // Check candy delivery into Red (0) or Blue (1) baskets
                let red_b = self.candy_rush.red_basket;
                let blue_b = self.candy_rush.blue_basket;
                let mut scored_candies: Vec<(Uuid, String, usize)> = Vec::new();
                for (cid, item) in &self.ground_items {
                    if item.item_type != "small_candy" && item.item_type != "giant_candy" {
                        continue;
                    }
                    if let Some(cb) = self.rigid_body_set.get(item.body_handle) {
                        let p = *cb.translation();
                        let thresh = if item.item_type == "giant_candy" {
                            1.9
                        } else {
                            1.5
                        };
                        let d_red = Vector3::new(p.x - red_b.x, 0.0, p.z - red_b.z).magnitude();
                        let d_blue = Vector3::new(p.x - blue_b.x, 0.0, p.z - blue_b.z).magnitude();
                        if d_red <= thresh {
                            scored_candies.push((*cid, item.item_type.clone(), 0));
                        } else if d_blue <= thresh {
                            scored_candies.push((*cid, item.item_type.clone(), 1));
                        }
                    }
                }

                for (cid, kind, team_idx) in scored_candies {
                    let pts = if kind == "giant_candy" { 3 } else { 1 };
                    self.candy_rush.team_scores[team_idx] += pts;

                    let holder_ids: Vec<Uuid> = self
                        .players
                        .iter()
                        .filter(|(_, p)| {
                            p.held_item.is_some_and(|(id, _)| id == cid)
                                || p.left_grab.as_ref().is_some_and(|g| {
                                    matches!(g.target, HandGrabTarget::GroundItem { item_id, .. } if item_id == cid)
                                })
                                || p.right_grab.as_ref().is_some_and(|g| {
                                    matches!(g.target, HandGrabTarget::GroundItem { item_id, .. } if item_id == cid)
                                })
                        })
                        .map(|(pid, _)| *pid)
                        .collect();

                    for pid in &holder_ids {
                        self.release_hand_grab(*pid, true);
                        self.release_hand_grab(*pid, false);
                        if let Some(p) = self.players.get_mut(pid) {
                            if let Some((held_id, jh)) = p.held_item {
                                if held_id == cid {
                                    p.held_item = None;
                                    self.impulse_joint_set.remove(jh, true);
                                }
                            }
                            if p.team_id == Some(team_idx as u8) {
                                p.score += pts * 50;
                            }
                        }
                    }

                    if kind == "giant_candy" {
                        if let Some(g) = self.ground_items.get(&cid) {
                            if let Some(gb) = self.rigid_body_set.get_mut(g.body_handle) {
                                gb.set_translation(
                                    Vector3::new(0.0, self.map_config.arena.floor_y + 1.5, 0.0),
                                    true,
                                );
                                gb.set_linvel(Vector3::zeros(), true);
                                gb.set_angvel(Vector3::zeros(), true);
                            }
                        }
                    } else if let Some(item) = self.ground_items.remove(&cid) {
                        if let Some(jh) = item.hold_joint {
                            self.impulse_joint_set.remove(jh, true);
                        }
                        self.rigid_body_set.remove(
                            item.body_handle,
                            &mut self.island_manager,
                            &mut self.collider_set,
                            &mut self.impulse_joint_set,
                            &mut self.multibody_joint_set,
                            true,
                        );
                    }
                }
            }
            BMGameMode::PlushieKnockout | BMGameMode::PartyCup => {
                if self.active_mode == BMGameMode::PlushieKnockout {
                    let zone = compute_knockout_zone(
                        self.map_id,
                        self.map_config.arena.half_extents,
                        self.map_config.arena.floor_y,
                        self.round_duration,
                        self.round_timer,
                    );
                    if is_cylindrical_knockout_map(self.map_id) {
                        let cur_r = zone.max_x.max(0.5);
                        let half_y = self.map_config.arena.half_extents[1];
                        if let Some(ch) = self.arena_floor_collider {
                            if let Some(col) = self.collider_set.get_mut(ch) {
                                let needs_update = col
                                    .shape()
                                    .as_cylinder()
                                    .is_some_and(|cyl| (cyl.radius - cur_r).abs() > 0.01);
                                if needs_update {
                                    col.set_shape(SharedShape::cylinder(half_y, cur_r));
                                }
                            }
                        }
                    }
                    self.knockout_zone = Some(zone);
                }
            }
        }
    }

    fn update_player_grounded_state(&mut self) {
        let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
        for player_id in player_ids {
            let Some(player) = self.players.get_mut(&player_id) else {
                continue;
            };
            if player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost {
                player.is_grounded = false;
                continue;
            }

            let rig = player.rig.clone();
            let scale = player.current_scale.max(0.5);
            let filter_fn = |handle: ColliderHandle, _: &Collider| !rig.owns_collider(handle);
            let filter = QueryFilter::default()
                .exclude_sensors()
                .predicate(&filter_fn);

            let pelvis_vy = self
                .rigid_body_set
                .get(rig.pelvis)
                .map(|b| b.linvel().y)
                .unwrap_or(0.0);
            let ascending_jump = player.state == BMPlayerState::Jumping && pelvis_vy > 0.25;

            let mut grounded = false;
            if !ascending_jump {
                if let Some(pelvis_body) = self.rigid_body_set.get(rig.pelvis) {
                    let ray = Ray::new(
                        Point::from(*pelvis_body.translation()),
                        Vector3::new(0.0, -1.0, 0.0),
                    );
                    grounded = self
                        .query_pipeline
                        .cast_ray(
                            &self.rigid_body_set,
                            &self.collider_set,
                            &ray,
                            0.65 * scale,
                            true,
                            filter,
                        )
                        .is_some();
                }

                if !grounded {
                    for shin_handle in [rig.shin_l, rig.shin_r] {
                        if let Some(shin_body) = self.rigid_body_set.get(shin_handle) {
                            let ray = Ray::new(
                                Point::from(*shin_body.translation()),
                                Vector3::new(0.0, -1.0, 0.0),
                            );
                            if self
                                .query_pipeline
                                .cast_ray(
                                    &self.rigid_body_set,
                                    &self.collider_set,
                                    &ray,
                                    0.36 * scale,
                                    true,
                                    filter,
                                )
                                .is_some()
                            {
                                grounded = true;
                                break;
                            }
                        }
                    }
                }
            }

            player.is_grounded = grounded;
            if grounded && !player.was_grounded {
                // Just landed - consume jump buffer if active
                if player.jump_buffer_timer > 0.0 {
                    // Auto-jump on landing (buffer consumed)
                    let body_handle = player.rig.pelvis;
                    let surface_jump = self
                        .rigid_body_set
                        .get(body_handle)
                        .map(|b| {
                            surface_profile_for_map_at(self.map_id, *b.translation()).jump_mult
                        })
                        .unwrap_or(1.0);
                    if let Some(body) = self.rigid_body_set.get_mut(body_handle) {
                        let mut vel = *body.linvel();
                        vel.y = JUMP_IMPULSE
                            * WEIGHT_JUMP_MULT[player.weight_class as usize]
                            * surface_jump;
                        body.set_linvel(vel, true);
                        player.is_grounded = false;
                        player.jump_cooldown = 0.3;
                        player.state = BMPlayerState::Jumping;
                        player.jump_buffer_timer = 0.0;
                        player.jump_hold_timer = 0.0;
                    }
                }
                player.coyote_timer = 0.0;
            } else if !grounded && player.was_grounded {
                // Just left ground - start coyote timer
                player.coyote_timer = COYOTE_TIME;
            }
            player.was_grounded = grounded;

            if grounded && player.state == BMPlayerState::Jumping && player.jump_cooldown <= 0.0 {
                player.state = BMPlayerState::Idle;
            }
        }
    }

    fn update_ledge_grab_state(&mut self) {
        let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
        for player_id in player_ids {
            let Some(player) = self.players.get_mut(&player_id) else {
                continue;
            };
            let scale = player.current_scale;
            match player.ledge_grab_state {
                LedgeGrabState::Reach => {
                    if let (Some(contact_point), Some(wall_normal)) =
                        (player.ledge_contact_point, player.ledge_contact_normal)
                    {
                        let hang_pos =
                            contact_point + wall_normal * 0.55 - Vector3::new(0.0, 0.65, 0.0);
                        player.rig.translate_cohesively(
                            &mut self.rigid_body_set,
                            hang_pos,
                            false,
                            scale,
                        );
                        player.ledge_grab_state = LedgeGrabState::Hang;
                        player.ledge_hang_timer = 0.0;
                        player.state = BMPlayerState::LedgeHanging;
                    }
                }
                LedgeGrabState::Hang => {
                    player.ledge_hang_timer += FIXED_TIMESTEP;
                    for &bh in &player.rig.bones {
                        if let Some(b) = self.rigid_body_set.get_mut(bh) {
                            b.set_linvel(Vector3::zeros(), true);
                            b.set_angvel(Vector3::zeros(), true);
                        }
                    }
                    if player.mash_accumulator > 4.5 || player.stun_timer > 0.0 {
                        player.ledge_grab_state = LedgeGrabState::Fall;
                    } else if player.wants_climb || player.ledge_hang_timer >= 0.20 {
                        player.wants_climb = false;
                        player.ledge_grab_state = LedgeGrabState::Climb;
                        player.state = BMPlayerState::LedgeClimbing;
                    }
                }
                LedgeGrabState::Climb => {
                    if let (Some(contact_point), Some(wall_normal)) =
                        (player.ledge_contact_point, player.ledge_contact_normal)
                    {
                        let into_wall = Vector3::new(-wall_normal.x, 0.0, -wall_normal.z);
                        let into_wall = if into_wall.magnitude_squared() > 1e-4 {
                            into_wall.normalize()
                        } else {
                            Vector3::new(0.0, 0.0, 1.0)
                        };

                        let pelvis_pos = self
                            .rigid_body_set
                            .get(player.body_handle)
                            .map(|b| *b.translation())
                            .unwrap_or(contact_point);

                        let climb_vel = if pelvis_pos.y < contact_point.y + 0.92 {
                            into_wall * 1.6 + Vector3::new(0.0, 5.5, 0.0)
                        } else {
                            into_wall * 5.0 + Vector3::new(0.0, 0.6, 0.0)
                        };

                        player.rig.set_all_velocities(
                            &mut self.rigid_body_set,
                            climb_vel,
                            Vector3::zeros(),
                        );

                        let inward_dist = into_wall.dot(&(pelvis_pos - contact_point));
                        if pelvis_pos.y >= contact_point.y + 0.85 && inward_dist >= 0.45 {
                            player.rig.set_all_velocities(
                                &mut self.rigid_body_set,
                                Vector3::zeros(),
                                Vector3::zeros(),
                            );
                            player.ledge_grab_state = LedgeGrabState::None;
                            player.ledge_contact_normal = None;
                            player.ledge_contact_point = None;
                            player.state = BMPlayerState::Idle;
                            player.is_grounded = true;
                        }
                    } else {
                        player.ledge_grab_state = LedgeGrabState::None;
                        player.state = BMPlayerState::Idle;
                    }
                }
                LedgeGrabState::Fall => {
                    player.ledge_grab_state = LedgeGrabState::None;
                    player.ledge_contact_normal = None;
                    player.ledge_contact_point = None;
                    player.state = BMPlayerState::Ragdoll;
                    player.stun_timer = 0.4;
                    player.muscle_strength = 0.0;
                }
                LedgeGrabState::None => {}
            }
        }
    }

    fn update_hazards(&mut self) {
        hazards::step_hazards(
            &mut self.hazards,
            &mut self.players,
            &self.map_config.arena,
            self.arena_floor_body,
            &mut self.rigid_body_set,
            &mut self.collider_set,
        );
        if self.phase != BMPhase::Countdown {
            if let Some(zone) = &mut self.knockout_zone {
                if let Some(wave) = self
                    .hazards
                    .values()
                    .find(|h| h.hazard_type == "wave_surge")
                {
                    zone.water_level = zone.water_level.max(wave.position.y);
                }
            }
        }
        self.update_ground_item_hazards();
    }

    fn update_ground_item_hazards(&mut self) {
        let mut to_consume: Vec<(Uuid, String, Vector3<f32>)> = Vec::new();
        let mut expired_projectiles: Vec<Uuid> = Vec::new();
        let mut bolt_hits: Vec<(Uuid, Option<Uuid>, Uuid, Vector3<f32>)> = Vec::new();
        let mut thrown_weapon_hits = Vec::new();
        let floor_y = self.map_config.arena.floor_y;

        let item_ids: Vec<Uuid> = self.ground_items.keys().copied().collect();
        for item_id in item_ids {
            let Some(item) = self.ground_items.get_mut(&item_id) else {
                continue;
            };
            if let Some(fuse) = item.fuse_timer.as_mut() {
                *fuse -= FIXED_TIMESTEP;
                if *fuse <= 0.0 {
                    let pos = self
                        .rigid_body_set
                        .get(item.body_handle)
                        .map(|b| *b.translation())
                        .unwrap_or_else(Vector3::zeros);
                    to_consume.push((item_id, item.item_type.clone(), pos));
                    continue;
                }
            }
            if let Some(life) = item.lifetime.as_mut() {
                *life -= FIXED_TIMESTEP;
                if *life <= 0.0 {
                    expired_projectiles.push(item_id);
                    continue;
                }
            }

            if item.held_by.is_some() {
                continue;
            }
            let Some(item_body) = self.rigid_body_set.get(item.body_handle) else {
                continue;
            };
            let item_pos = *item_body.translation();
            let is_thrown = item.state == "thrown";

            if item.is_projectile && item.item_type == "plunger_bolt" {
                let owner_team = item
                    .owner_id
                    .and_then(|oid| self.players.get(&oid))
                    .and_then(|p| p.team_id);
                for (pid, player) in &self.players {
                    if Some(*pid) == item.owner_id
                        || player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                        || (!self.mutators.friendly_fire
                            && self.team_mode
                            && owner_team.is_some()
                            && player.team_id == owner_team)
                    {
                        continue;
                    }
                    if let Some(pb) = self.rigid_body_set.get(player.body_handle) {
                        if (*pb.translation() - item_pos).magnitude() < 0.95 {
                            bolt_hits.push((item_id, item.owner_id, *pid, item_pos));
                            break;
                        }
                    }
                }
                continue;
            }

            if item.is_projectile && item.state == "thrown" {
                let owner_team = item
                    .owner_id
                    .and_then(|oid| self.players.get(&oid))
                    .and_then(|p| p.team_id);
                let vel = *item_body.linvel();
                if vel.magnitude() > 2.5 {
                    for (pid, player) in &self.players {
                        if Some(*pid) == item.owner_id
                            || player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                            || (!self.mutators.friendly_fire
                                && self.team_mode
                                && owner_team.is_some()
                                && player.team_id == owner_team)
                        {
                            continue;
                        }
                        if let Some(pb) = self.rigid_body_set.get(player.body_handle) {
                            if (*pb.translation() - item_pos).magnitude() < 1.05 {
                                thrown_weapon_hits.push((
                                    item_id,
                                    item.owner_id,
                                    *pid,
                                    item.item_type.clone(),
                                    vel.normalize(),
                                    item_pos,
                                ));
                                break;
                            }
                        }
                    }
                }
            }

            if item.item_type == "banana" {
                for player in self.players.values() {
                    if player.state == BMPlayerState::Eliminated
                        || player.state == BMPlayerState::Ghost
                        || !player.is_grounded
                    {
                        continue;
                    }
                    if let Some(pb) = self.rigid_body_set.get(player.body_handle) {
                        let horiz = Vector3::new(
                            pb.translation().x - item_pos.x,
                            0.0,
                            pb.translation().z - item_pos.z,
                        );
                        let speed_xz = Vector3::new(pb.linvel().x, 0.0, pb.linvel().z).magnitude();
                        if horiz.magnitude() < 0.65 && speed_xz > 0.4 {
                            to_consume.push((item_id, "banana".into(), item_pos));
                            break;
                        }
                    }
                }
            } else if is_thrown && (item.item_type == "bomb" || item.item_type == "water_balloon") {
                let mut hit = item_pos.y <= floor_y + 0.45;
                if !hit {
                    for player in self.players.values() {
                        if player.state == BMPlayerState::Eliminated
                            || player.state == BMPlayerState::Ghost
                        {
                            continue;
                        }
                        if let Some(pb) = self.rigid_body_set.get(player.body_handle) {
                            if (*pb.translation() - item_pos).magnitude() < 0.85 {
                                hit = true;
                                break;
                            }
                        }
                    }
                }
                if hit {
                    to_consume.push((item_id, item.item_type.clone(), item_pos));
                }
            }
        }

        for proj_id in expired_projectiles {
            if let Some(item) = self.ground_items.remove(&proj_id) {
                self.rigid_body_set.remove(
                    item.body_handle,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
        }

        for (item_id, owner_opt, target_id, item_type, hit_dir, hit_pos) in thrown_weapon_hits {
            let spec = projectile_arc_for_item(&item_type);
            if let Some(item) = self.ground_items.get_mut(&item_id) {
                item.is_projectile = false;
                item.state = "idle".into();
                if let Some(ib) = self.rigid_body_set.get_mut(item.body_handle) {
                    ib.set_linvel(-hit_dir * 2.0 + Vector3::new(0.0, 2.0, 0.0), true);
                }
            }
            if let Some(rig) = self.players.get(&target_id).map(|p| p.rig.clone()) {
                let impulse = hit_dir * spec.impact_impulse + Vector3::new(0.0, 2.2, 0.0);
                apply_rig_impulse(&rig, &mut self.rigid_body_set, impulse * 0.45, 0.8);
            }
            let scaled_dizzy = spec.impact_dizzy * self.mutators.dizzy_multiplier();
            self.add_player_dizzy_from(target_id, scaled_dizzy, owner_opt);
            self.pending_events.push(SimEvent::ScreenShake {
                intensity: 0.45,
                duration_ms: 140.0,
                falloff: 1.2,
                epicenter: [hit_pos.x, hit_pos.y, hit_pos.z],
            });
        }

        for (bolt_id, shooter_opt, target_id, hit_pos) in bolt_hits {
            if let Some(item) = self.ground_items.remove(&bolt_id) {
                self.rigid_body_set.remove(
                    item.body_handle,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
            self.pending_events.push(SimEvent::ItemUsed {
                item_id: bolt_id,
                item_type: "plunger_bolt".into(),
                player_id: shooter_opt,
                position: [hit_pos.x, hit_pos.y, hit_pos.z],
            });
            self.add_player_dizzy(target_id, 20.0);
            if let Some(shooter_id) = shooter_opt {
                if self.players.contains_key(&shooter_id) {
                    self.tether_pulls.push(TetherPull {
                        shooter_id,
                        target_id,
                        remaining: 1.2,
                        joint_handle: None,
                    });
                }
            }
        }

        for (item_id, kind, origin) in to_consume {
            if let Some(item) = self.ground_items.remove(&item_id) {
                if let Some(holder_id) = item.held_by {
                    if let Some(holder) = self.players.get_mut(&holder_id) {
                        if let Some((_, jh)) = holder.held_item.take() {
                            self.impulse_joint_set.remove(jh, true);
                        }
                    }
                }
                if let Some(jh) = item.hold_joint {
                    self.impulse_joint_set.remove(jh, true);
                }
                self.rigid_body_set.remove(
                    item.body_handle,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
            self.pending_events.push(SimEvent::ItemUsed {
                item_id,
                item_type: kind.clone(),
                player_id: None,
                position: [origin.x, origin.y, origin.z],
            });
            let (radius, force, stun, dizzy) = match kind.as_str() {
                "bomb" => (3.2, 18.0, 0.9, 48.0),
                "water_balloon" => (2.4, 12.0, 0.55, 26.0),
                _ => (0.9, 6.5, 0.75, 25.0),
            };
            let mut affected = Vec::new();
            for (pid, player) in &self.players {
                if player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost
                {
                    continue;
                }
                if let Some(pb) = self.rigid_body_set.get(player.body_handle) {
                    let delta = *pb.translation() - origin;
                    let horiz = Vector3::new(delta.x, 0.0, delta.z);
                    let dist = horiz.magnitude();
                    if dist < radius {
                        let dir = if dist > 0.05 {
                            horiz / dist
                        } else {
                            Vector3::new(0.0, 1.0, 0.0)
                        };
                        affected.push((*pid, player.rig.clone(), dir));
                    }
                }
            }
            for (pid, rig, dir) in affected {
                let impulse = dir * force + Vector3::new(0.0, 3.5, 0.0);
                apply_rig_impulse(&rig, &mut self.rigid_body_set, impulse * 0.45, 0.8);
                if let Some(p_mut) = self.players.get_mut(&pid) {
                    p_mut.state = BMPlayerState::Ragdoll;
                    p_mut.stun_timer = p_mut.stun_timer.max(stun);
                    p_mut.upright_correction = 0.0;
                    p_mut.muscle_strength = 0.0;
                }
                self.add_player_dizzy(pid, dizzy);
            }
        }
    }

    fn check_eliminations(&mut self) {
        let mut eliminated = Vec::new();
        let floor_y = self.map_config.arena.floor_y;
        let in_countdown = self.phase == BMPhase::Countdown;

        for (player_id, target_player) in &self.players {
            if target_player.state == BMPlayerState::Eliminated
                || target_player.state == BMPlayerState::Ghost
            {
                continue;
            }
            if let Some(body) = self.rigid_body_set.get(target_player.body_handle) {
                let pos = body.translation();
                let out_of_bounds = pos.y < -10.0 || pos.magnitude() > 30.0;
                let water_knockout = !in_countdown
                    && !target_player.is_grounded
                    && self.knockout_zone.as_ref().is_some_and(|zone| {
                        zone.water_level > floor_y - 2.5
                            && pos.y < (zone.water_level - 0.15).min(floor_y - 1.5)
                    });
                let ring_shrunk = !in_countdown
                    && self.knockout_zone.as_ref().is_some_and(|zone| {
                        zone.max_x < self.map_config.arena.half_extents[0] - 0.35
                            || zone.max_z < self.map_config.arena.half_extents[2] - 0.35
                    });
                let ring_knockout = self.active_mode == BMGameMode::PlushieKnockout
                    && ring_shrunk
                    && self.knockout_zone.as_ref().is_some_and(|zone| {
                        let outside = if is_cylindrical_knockout_map(self.map_id) {
                            let cur_r = zone.max_x + 0.85;
                            pos.x * pos.x + pos.z * pos.z > cur_r * cur_r
                        } else {
                            pos.x < zone.min_x - 1.0
                                || pos.x > zone.max_x + 1.0
                                || pos.z < zone.min_z - 1.0
                                || pos.z > zone.max_z + 1.0
                        };
                        pos.y < floor_y - 1.5 && outside
                    });
                if out_of_bounds || water_knockout || ring_knockout {
                    eliminated.push(*player_id);
                }
            }
        }

        let mut joints_to_remove: Vec<ImpulseJointHandle> = Vec::new();
        for player_id in &eliminated {
            self.release_hand_grab(*player_id, true);
            self.release_hand_grab(*player_id, false);
            for other in self.players.values_mut() {
                if other.grab_target == Some(*player_id) {
                    other.grab_target = None;
                    if let Some(jh) = other.grab_joint.take() {
                        joints_to_remove.push(jh);
                    }
                }
                if other.left_grab.as_ref().is_some_and(
                    |g| matches!(g.target, HandGrabTarget::PlayerLimb { player_id: tid, .. } if tid == *player_id),
                ) {
                    if let Some(g) = other.left_grab.take() {
                        joints_to_remove.push(g.joint_handle);
                    }
                }
                if other.right_grab.as_ref().is_some_and(
                    |g| matches!(g.target, HandGrabTarget::PlayerLimb { player_id: tid, .. } if tid == *player_id),
                ) {
                    if let Some(g) = other.right_grab.take() {
                        joints_to_remove.push(g.joint_handle);
                    }
                }
            }

            let ghost_id = self.next_deterministic_uuid();
            if let Some(player) = self.players.get_mut(player_id) {
                if let Some((item_id, joint_handle)) = player.held_item.take() {
                    joints_to_remove.push(joint_handle);
                    if let Some(item) = self.ground_items.get_mut(&item_id) {
                        item.held_by = None;
                        item.hold_joint = None;
                        item.state = "dropped".into();
                    }
                }
                if let Some(joint_handle) = player.grab_joint.take() {
                    joints_to_remove.push(joint_handle);
                }
                player.grab_target = None;
                player.ko_remaining = 0.0;
                player.state = BMPlayerState::Eliminated;
                player.muscle_strength = 0.0;
                player
                    .rig
                    .set_collision_enabled(&mut self.collider_set, false);

                let ghost = GhostPhysics {
                    id: ghost_id,
                    player_id: *player_id,
                    position: Vector3::new(0.0, floor_y + 5.0, 0.0),
                    velocity: Vector3::zeros(),
                    haunt_cooldown: 0.0,
                };
                self.ghosts.insert(ghost.id, ghost);
            }
        }

        for joint_handle in joints_to_remove {
            self.impulse_joint_set.remove(joint_handle, true);
        }
    }

    fn update_phase(&mut self) {
        match self.phase {
            BMPhase::Lobby => {}
            BMPhase::Countdown => {
                if self.round_timer <= 0.0 {
                    let prev = self.phase;
                    self.phase = BMPhase::Scramble;
                    self.round_timer = self.round_duration;
                    if self.active_mode == BMGameMode::ColorRush {
                        self.assign_new_color_rush_round();
                    } else if self.active_mode == BMGameMode::GummyCandyRush {
                        self.ensure_giant_candy_spawned();
                    }
                    self.pending_events.push(SimEvent::PhaseChange {
                        from: prev,
                        to: BMPhase::Scramble,
                        round_number: self.round_number,
                    });
                }
            }
            BMPhase::Scramble => {
                let alive_players: Vec<(Uuid, Option<u8>, u32)> = self
                    .players
                    .iter()
                    .filter(|(_, p)| {
                        p.state != BMPlayerState::Eliminated && p.state != BMPlayerState::Ghost
                    })
                    .map(|(id, p)| (*id, p.team_id, p.score))
                    .collect();
                let alive_count = alive_players.len();

                let distinct_total_teams: std::collections::BTreeSet<u8> =
                    self.players.values().filter_map(|p| p.team_id).collect();
                let use_team_rules = self.team_mode && distinct_total_teams.len() >= 2;
                let alive_teams: std::collections::BTreeSet<u8> =
                    alive_players.iter().filter_map(|(_, t, _)| *t).collect();

                let min_alive = if self.solo_practice { 0 } else { 1 };
                let round_ended = if self.active_mode == BMGameMode::GummyCandyRush {
                    self.round_timer <= 0.0
                        || self.candy_rush.team_scores[0] >= 15
                        || self.candy_rush.team_scores[1] >= 15
                } else if use_team_rules {
                    alive_count <= min_alive
                        || alive_teams.len() <= min_alive
                        || self.round_timer <= 0.0
                } else {
                    alive_count <= min_alive || self.round_timer <= 0.0
                };

                if round_ended {
                    let winner_ids: Vec<Uuid> = if self.active_mode == BMGameMode::GummyCandyRush {
                        let ts = self.candy_rush.team_scores;
                        let win_team = if ts[0] > ts[1] {
                            Some(0u8)
                        } else if ts[1] > ts[0] {
                            Some(1u8)
                        } else {
                            None
                        };
                        if let Some(wt) = win_team {
                            self.players
                                .iter()
                                .filter(|(_, p)| p.team_id == Some(wt))
                                .map(|(id, _)| *id)
                                .collect()
                        } else {
                            self.players
                                .iter()
                                .max_by(|(id_a, a), (id_b, b)| {
                                    a.score.cmp(&b.score).then(id_b.cmp(id_a))
                                })
                                .map(|(id, _)| vec![*id])
                                .unwrap_or_default()
                        }
                    } else if use_team_rules && alive_teams.len() == 1 {
                        let win_team = *alive_teams.iter().next().unwrap();
                        self.players
                            .iter()
                            .filter(|(_, p)| p.team_id == Some(win_team))
                            .map(|(id, _)| *id)
                            .collect()
                    } else if alive_count == 1 {
                        vec![alive_players[0].0]
                    } else {
                        alive_players
                            .iter()
                            .max_by(|(id_a, _, sa), (id_b, _, sb)| sa.cmp(sb).then(id_b.cmp(id_a)))
                            .map(|(id, _, _)| vec![*id])
                            .unwrap_or_default()
                    };

                    for &wid in &winner_ids {
                        if let Some(winner) = self.players.get_mut(&wid) {
                            winner.round_wins += 1;
                            winner.score += 100;
                        }
                    }
                    let winner_id = winner_ids.first().copied();
                    self.party_cup
                        .record_round_result(&winner_ids, &self.players);

                    let prev = self.phase;
                    self.phase = BMPhase::RoundEnd;
                    self.round_timer = 3.0;
                    let podium = self.compute_podium();
                    self.pending_events.push(SimEvent::RoundEnd {
                        round_number: self.round_number,
                        winner_id,
                        podium,
                    });
                    self.pending_events.push(SimEvent::PhaseChange {
                        from: prev,
                        to: BMPhase::RoundEnd,
                        round_number: self.round_number,
                    });
                }
            }
            BMPhase::RoundEnd => {
                if self.round_timer <= 0.0 {
                    self.round_number += 1;
                    let best_wins = self
                        .players
                        .values()
                        .map(|p| p.round_wins)
                        .max()
                        .unwrap_or(0);
                    let reached_target = best_wins >= self.win_target;
                    let exhausted_rounds = self.round_number > self.max_rounds;
                    if reached_target || exhausted_rounds {
                        let prev = self.phase;
                        self.phase = BMPhase::MatchEnd;
                        self.round_timer = 0.0;
                        let podium = self.compute_podium();
                        let winner_id = podium.first().map(|p| p.player_id);
                        self.pending_events
                            .push(SimEvent::MatchEnd { winner_id, podium });
                        self.pending_events.push(SimEvent::PhaseChange {
                            from: prev,
                            to: BMPhase::MatchEnd,
                            round_number: self.round_number,
                        });
                    } else {
                        if self.mode == BMGameMode::PartyCup {
                            self.party_cup.stage_index += 1;
                            let (next_mode, next_map) =
                                PartyCupState::stage_mode_and_map(self.party_cup.stage_index);
                            self.active_mode = next_mode;
                            self.map_id = next_map;
                            self.map_config = load_map_config(&next_map);
                            self.base_floor_friction = self.map_config.arena.friction;
                            self.rebuild_arena_for_active_mode();
                        }
                        self.reset_round();
                        let prev = self.phase;
                        self.phase = BMPhase::Countdown;
                        self.round_timer = 3.0;
                        self.pending_events.push(SimEvent::PhaseChange {
                            from: prev,
                            to: BMPhase::Countdown,
                            round_number: self.round_number,
                        });
                    }
                }
            }
            BMPhase::MatchEnd => {}
        }
    }

    pub fn reset_round(&mut self) {
        self.restore_after_chaos_card();

        let mut joints_to_remove: Vec<ImpulseJointHandle> = Vec::new();
        let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
        for (idx, player_id) in player_ids.iter().enumerate() {
            let spawn_pos = self.spawn_point_for_slot(idx);
            if let Some(player) = self.players.get_mut(player_id) {
                if let Some((_, joint_handle)) = player.held_item.take() {
                    joints_to_remove.push(joint_handle);
                }
                if let Some(joint_handle) = player.grab_joint.take() {
                    joints_to_remove.push(joint_handle);
                }
                if let Some(g) = player.left_grab.take() {
                    joints_to_remove.push(g.joint_handle);
                }
                if let Some(g) = player.right_grab.take() {
                    joints_to_remove.push(g.joint_handle);
                }
                player.grab_target = None;
                player.prev_grab_left_held = false;
                player.prev_grab_right_held = false;
                player.prev_legacy_grab_held = false;
                player.state = BMPlayerState::Idle;
                player.stamina = player.max_stamina;
                player.stun_timer = 0.0;
                player.recovery_timer = 0.0;
                player.recovery_start_muscle = 1.0;
                player.muscle_strength = 1.0;
                player.dizzy = 0.0;
                player.ko_remaining = 0.0;
                player.dizzy_decay_delay = 0.0;
                player.slap_charge_time = 0.0;
                player.slap_was_held = false;
                player.active_move = None;
                player.active_move_timer = 0.0;
                player.active_clip_override = None;
                player.freeze_timer = 0.0;
                player.taser_timer = 0.0;
                player.upright_correction = 1.0;
                player.ledge_grab_state = LedgeGrabState::None;
                player.ledge_contact_normal = None;
                player.ledge_contact_point = None;
                player.ledge_hang_timer = 0.0;
                player.wants_climb = false;

                player.self_collision_active = false;
                player
                    .rig
                    .set_collision_enabled(&mut self.collider_set, true);
                player.rig.translate_cohesively(
                    &mut self.rigid_body_set,
                    spawn_pos,
                    true,
                    player.current_scale,
                );
                RigBuilder::reset_joint_motors(&player.rig, &mut self.impulse_joint_set);
            }
        }

        let item_ids: Vec<Uuid> = self.ground_items.keys().copied().collect();
        let mut items_to_remove: Vec<(RigidBodyHandle, Option<ImpulseJointHandle>)> = Vec::new();
        for item_id in item_ids {
            if let Some(item) = self.ground_items.remove(&item_id) {
                if let Some(joint_handle) = item.hold_joint {
                    joints_to_remove.push(joint_handle);
                }
                items_to_remove.push((item.body_handle, item.hold_joint));
            }
        }

        for tether in self.tether_pulls.drain(..) {
            if let Some(jh) = tether.joint_handle {
                joints_to_remove.push(jh);
            }
        }

        for joint_handle in joints_to_remove {
            self.impulse_joint_set.remove(joint_handle, true);
        }

        for (body_handle, _) in items_to_remove {
            self.rigid_body_set.remove(
                body_handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
        }

        self.ghosts.clear();
        self.item_spawn_timer = 5.0;
        self.candy_rush.giant_candy_id = None;
        self.candy_rush.last_giant_candy_snapshot = None;
        self.candy_rush.team_scores = [0, 0];
        if is_cylindrical_knockout_map(self.map_id) && self.active_mode != BMGameMode::ColorRush {
            let initial_r =
                self.map_config.arena.half_extents[0].max(self.map_config.arena.half_extents[2]);
            let half_y = self.map_config.arena.half_extents[1];
            if let Some(ch) = self.arena_floor_collider {
                if let Some(col) = self.collider_set.get_mut(ch) {
                    col.set_shape(SharedShape::cylinder(half_y, initial_r));
                }
            }
        }
        self.setup_mode_objects();
        self.query_pipeline.update(&self.collider_set);
    }

    pub fn teleport_player(&mut self, player_id: Uuid, pos: Vector3<f32>) -> SimResult<()> {
        let player = self
            .players
            .get(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;
        let scale = player.current_scale;
        player
            .rig
            .translate_cohesively(&mut self.rigid_body_set, pos, false, scale);
        Ok(())
    }

    /// Reconcile a player's full kinematic & gameplay state from an authoritative snapshot
    /// without zeroing linear or angular velocity (used by client WASM prediction).
    #[allow(clippy::too_many_arguments)]
    pub fn reconcile_player_state(
        &mut self,
        player_id: Uuid,
        position: [f32; 3],
        rotation: [f32; 4],
        linear_velocity: [f32; 3],
        angular_velocity: [f32; 3],
        state: BMPlayerState,
        stamina: f32,
        max_stamina: f32,
        muscle_strength: f32,
        look_yaw: f32,
        last_processed_input_seq: u32,
    ) -> SimResult<()> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;

        let target_pos = Vector3::new(position[0], position[1], position[2]);
        let linvel = Vector3::new(linear_velocity[0], linear_velocity[1], linear_velocity[2]);
        let angvel = Vector3::new(
            angular_velocity[0],
            angular_velocity[1],
            angular_velocity[2],
        );

        player.rig.translate_cohesively(
            &mut self.rigid_body_set,
            target_pos,
            false,
            player.current_scale,
        );
        if let Some(pelvis) = self.rigid_body_set.get_mut(player.rig.pelvis) {
            let q = nalgebra::Quaternion::new(rotation[3], rotation[0], rotation[1], rotation[2]);
            let norm_q = UnitQuaternion::from_quaternion(q);
            pelvis.set_rotation(norm_q, true);
        }
        player
            .rig
            .set_all_velocities(&mut self.rigid_body_set, linvel, angvel);

        player.state = state;
        player.stamina = stamina;
        player.max_stamina = max_stamina;
        player.muscle_strength = muscle_strength;
        player.last_look_yaw = look_yaw;
        player.last_processed_input_seq = last_processed_input_seq;
        Ok(())
    }

    pub fn reconcile_from_player_snapshot(&mut self, snap: &PlayerSnapshot) -> SimResult<()> {
        self.reconcile_player_state(
            snap.id,
            snap.position,
            snap.rotation,
            snap.linear_velocity,
            snap.angular_velocity,
            snap.state,
            snap.stamina,
            snap.max_stamina,
            snap.muscle_strength,
            snap.look_yaw,
            snap.last_processed_input_seq,
        )?;
        if let Some(player) = self.players.get_mut(&snap.id) {
            player.dizzy = snap.dizzy;
            player.ko_remaining = snap.ko_remaining;
            player.team_id = snap.team_id;
            player.color = snap.color.clone();
            if !snap.accessory.is_empty() {
                player.accessory = snap.accessory.clone();
            }
            player.is_bot = snap.is_bot;
        }
        Ok(())
    }

    pub fn grab_part_label(&self, player_id: Uuid) -> Option<&'static str> {
        let player = self.players.get(&player_id)?;
        let (target_id, grabbed_body) = if let Some((tid, bh)) = player
            .left_grab
            .as_ref()
            .or(player.right_grab.as_ref())
            .and_then(|g| match g.target {
                HandGrabTarget::PlayerLimb {
                    player_id: tid,
                    body_handle,
                } => Some((tid, body_handle)),
                _ => None,
            }) {
            (tid, bh)
        } else {
            let joint = self.impulse_joint_set.get(player.grab_joint?)?;
            (player.grab_target?, joint.body2)
        };
        let target = self.players.get(&target_id)?;
        let rig = &target.rig;
        if grabbed_body == rig.head {
            Some("head")
        } else if grabbed_body == rig.upper_arm_l || grabbed_body == rig.forearm_l {
            Some("left_arm")
        } else if grabbed_body == rig.upper_arm_r || grabbed_body == rig.forearm_r {
            Some("right_arm")
        } else if grabbed_body == rig.pelvis
            || grabbed_body == rig.spine
            || grabbed_body == rig.chest
        {
            Some("torso")
        } else {
            None
        }
    }

    pub fn snapshot(&self) -> SimSnapshot {
        let mut players = BTreeMap::new();

        for (player_id, player) in &self.players {
            if let Some(body) = self.rigid_body_set.get(player.body_handle) {
                let pos = body.translation();
                let rot = body.rotation();
                let rig_poses = Some(RigBuilder::get_rig_poses(&player.rig, &self.rigid_body_set));
                let held_item = player
                    .held_item
                    .as_ref()
                    .and_then(|(id, _)| self.ground_items.get(id).map(|g| g.item_type.clone()));
                let snapshot = PlayerSnapshot {
                    id: *player_id,
                    name: player.name.clone(),
                    plushie_type: player.plushie_type.clone(),
                    position: [pos.x, pos.y, pos.z],
                    rotation: [rot.i, rot.j, rot.k, rot.w],
                    linear_velocity: [body.linvel().x, body.linvel().y, body.linvel().z],
                    angular_velocity: [body.angvel().x, body.angvel().y, body.angvel().z],
                    state: player.state,
                    stamina: player.stamina,
                    max_stamina: player.max_stamina,
                    score: player.score,
                    round_wins: player.round_wins,
                    is_host: player.is_host,
                    is_eliminated: player.state == BMPlayerState::Eliminated,
                    rig_poses,
                    look_yaw: player.last_look_yaw,
                    last_processed_input_seq: player.last_processed_input_seq,
                    muscle_strength: player.muscle_strength,
                    dizzy: player.dizzy,
                    ko_remaining: player.ko_remaining,
                    grab_left_active: player.left_grab.is_some(),
                    grab_right_active: player.right_grab.is_some(),
                    held_item,
                    team_id: player.team_id,
                    color: player.color.clone(),
                    accessory: player.accessory.clone(),
                    is_bot: player.is_bot,
                };
                players.insert(*player_id, snapshot);
            }
        }

        let hazards = self
            .hazards
            .values()
            .map(|h| HazardSnapshot {
                id: h.id,
                hazard_type: h.hazard_type.clone(),
                position: [h.position.x, h.position.y, h.position.z],
                rotation: [h.rotation.i, h.rotation.j, h.rotation.k, h.rotation.w],
                scale: [h.scale.x, h.scale.y, h.scale.z],
                active: h.active,
                params: h.params.clone(),
            })
            .collect();

        let ground_items = self
            .ground_items
            .values()
            .map(|g| GroundItemSnapshot {
                id: g.id,
                item_type: g.item_type.clone(),
                position: self
                    .rigid_body_set
                    .get(g.body_handle)
                    .map(|b| {
                        let p = b.translation();
                        [p.x, p.y, p.z]
                    })
                    .unwrap_or([0.0, 0.0, 0.0]),
                rotation: self
                    .rigid_body_set
                    .get(g.body_handle)
                    .map(|b| {
                        let r = b.rotation();
                        [r.i, r.j, r.k, r.w]
                    })
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]),
                held_by: g.held_by,
                state: g.state.clone(),
            })
            .collect();

        let ghosts = self
            .ghosts
            .values()
            .map(|g| GhostSnapshot {
                id: g.id,
                player_id: g.player_id,
                position: [g.position.x, g.position.y, g.position.z],
                haunt_cooldown: g.haunt_cooldown,
            })
            .collect();

        let podium = self.compute_podium();
        let winner_id = if self.phase == BMPhase::MatchEnd {
            podium.first().map(|p| p.player_id)
        } else {
            None
        };

        let giant_candy = if self.active_mode == BMGameMode::GummyCandyRush {
            self.candy_rush
                .last_giant_candy_snapshot
                .clone()
                .or_else(|| {
                    self.candy_rush.giant_candy_id.and_then(|gid| {
                        self.ground_items.get(&gid).and_then(|g| {
                            self.rigid_body_set.get(g.body_handle).map(|b| {
                                let p = b.translation();
                                GiantCandySnapshot {
                                    position: [p.x, p.y, p.z],
                                    carrier_ids: Vec::new(),
                                    holder_count: 0,
                                }
                            })
                        })
                    })
                })
        } else {
            None
        };

        SimSnapshot {
            tick: self.tick,
            phase: self.phase,
            mode: self.mode,
            map_id: self.map_id,
            round_number: self.round_number,
            round_time_remaining: self.round_timer.max(0.0),
            players,
            hazards,
            ground_items,
            ghosts,
            podium,
            winner_id,
            team_mode: self.team_mode,
            safe_color: self.color_rush.safe_color.clone(),
            safe_icon: self.color_rush.safe_icon.clone(),
            tile_grid: self.color_rush.to_grid(),
            giant_candy,
            team_scores: self.candy_rush.team_scores,
            knockout_zone: self.knockout_zone.clone(),
            active_chaos_card: self.active_chaos_card.as_ref().map(|c| c.id.clone()),
            party_cup_standings: if self.mode == BMGameMode::PartyCup {
                self.party_cup.standings(&self.players)
            } else {
                Vec::new()
            },
        }
    }

    pub fn serialize(&self) -> SimResult<Vec<u8>> {
        bincode::serialize(&self.snapshot()).map_err(SimError::Serialization)
    }

    pub fn deserialize(data: &[u8]) -> SimResult<SimSnapshot> {
        bincode::deserialize(data).map_err(SimError::Serialization)
    }

    pub fn serialize_world(&self) -> SimResult<Vec<u8>> {
        let snap = WorldSnapshot {
            rigid_body_set: self.rigid_body_set.clone(),
            collider_set: self.collider_set.clone(),
            impulse_joint_set: self.impulse_joint_set.clone(),
            multibody_joint_set: self.multibody_joint_set.clone(),
            island_manager: self.island_manager.clone(),
            broad_phase: self.broad_phase.clone(),
            narrow_phase: self.narrow_phase.clone(),
            players: self.players.clone(),
            ground_items: self.ground_items.clone(),
            hazards: self.hazards.clone(),
            ghosts: self.ghosts.clone(),
            arena_floor_collider: self.arena_floor_collider,
            arena_floor_body: self.arena_floor_body,
            tick: self.tick,
            phase: self.phase,
            mode: self.mode,
            active_mode: self.active_mode,
            team_mode: self.team_mode,
            round_number: self.round_number,
            max_rounds: self.max_rounds,
            win_target: self.win_target,
            round_timer: self.round_timer,
            round_duration: self.round_duration,
            map_id: self.map_id,
            map_config: self.map_config.clone(),
            rng_seed: self.rng.get_seed(),
            rng_word_pos: self.rng.get_word_pos(),
            chaos_cards: self.chaos_cards.clone(),
            active_chaos_card: self.active_chaos_card.clone(),
            chaos_card_timer: self.chaos_card_timer,
            next_chaos_card_timer: self.next_chaos_card_timer,
            item_spawn_timer: self.item_spawn_timer,
            gravity: self.gravity,
            hit_pause_timer: self.hit_pause_timer,
            mutators: self.mutators,
            base_floor_friction: self.base_floor_friction,
            saved_floor_friction: self.saved_floor_friction,
            next_player_slot: self.next_player_slot,
            color_rush: self.color_rush.clone(),
            candy_rush: self.candy_rush.clone(),
            knockout_zone: self.knockout_zone.clone(),
            party_cup: self.party_cup.clone(),
            bot_difficulties: self.bot_difficulties.clone(),
            tether_pulls: self.tether_pulls.clone(),
        };
        bincode::serialize(&snap).map_err(SimError::Serialization)
    }

    pub fn restore_world(world_data: &[u8]) -> SimResult<Self> {
        let snap: WorldSnapshot =
            bincode::deserialize(world_data).map_err(SimError::Serialization)?;
        let mut rng = ChaCha8Rng::from_seed(snap.rng_seed);
        rng.set_word_pos(snap.rng_word_pos);
        let mut query_pipeline = QueryPipeline::new();
        query_pipeline.update(&snap.collider_set);

        Ok(Self {
            physics_pipeline: PhysicsPipeline::new(),
            gravity: snap.gravity,
            integration_parameters: Self::default_integration_parameters(),
            island_manager: snap.island_manager,
            broad_phase: snap.broad_phase,
            narrow_phase: snap.narrow_phase,
            impulse_joint_set: snap.impulse_joint_set,
            multibody_joint_set: snap.multibody_joint_set,
            ccd_solver: CCDSolver::new(),
            query_pipeline,
            physics_hooks: (),
            contact_collector: DeterministicContactCollector::default(),
            rigid_body_set: snap.rigid_body_set,
            collider_set: snap.collider_set,
            players: snap.players,
            ground_items: snap.ground_items,
            hazards: snap.hazards,
            ghosts: snap.ghosts,
            arena_floor_collider: snap.arena_floor_collider,
            arena_floor_body: snap.arena_floor_body,
            tick: snap.tick,
            phase: snap.phase,
            mode: snap.mode,
            active_mode: snap.active_mode,
            team_mode: snap.team_mode,
            solo_practice: false,
            round_number: snap.round_number,
            max_rounds: snap.max_rounds,
            win_target: snap.win_target,
            round_timer: snap.round_timer,
            round_duration: snap.round_duration,
            map_id: snap.map_id,
            map_config: snap.map_config,
            rng,
            chaos_cards: snap.chaos_cards,
            active_chaos_card: snap.active_chaos_card,
            chaos_card_timer: snap.chaos_card_timer,
            next_chaos_card_timer: snap.next_chaos_card_timer,
            item_spawn_timer: snap.item_spawn_timer,
            base_floor_friction: snap.base_floor_friction,
            saved_floor_friction: snap.saved_floor_friction,
            next_player_slot: snap.next_player_slot,
            color_rush: snap.color_rush,
            candy_rush: snap.candy_rush,
            knockout_zone: snap.knockout_zone,
            party_cup: snap.party_cup,
            bot_difficulties: snap.bot_difficulties,
            tether_pulls: snap.tether_pulls,
            pending_events: Vec::new(),
            hit_pause_timer: snap.hit_pause_timer,
            mutators: snap.mutators,
            position_history: std::collections::VecDeque::with_capacity(64),
            spectator_targets: BTreeMap::new(),
        })
    }

    pub fn apply_chaos_card(&mut self, card: ChaosCardEffect) {
        self.active_chaos_card = Some(card.clone());
        self.chaos_card_timer = card.duration;
        self.pending_events.push(SimEvent::ChaosCard {
            id: card.id.clone(),
            name: card.name.clone(),
            duration: card.duration,
        });

        match card.effect_type {
            ChaosEffectType::LowGravity => {
                self.gravity.y = -2.0;
            }
            ChaosEffectType::GiantPlushies => {
                let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
                for pid in player_ids {
                    if let Some(player) = self.players.get_mut(&pid) {
                        if player.original_scale.is_none() {
                            player.original_scale = Some(player.current_scale);
                        }
                        let old_scale = player.current_scale;
                        let new_scale = 1.5;
                        player.current_scale = new_scale;
                        player.rig.scale_rig(
                            &mut self.rigid_body_set,
                            &mut self.collider_set,
                            &mut self.impulse_joint_set,
                            old_scale,
                            new_scale,
                        );
                    }
                }
            }
            ChaosEffectType::IceFloor => {
                if let Some(floor_handle) = self.arena_floor_collider {
                    if let Some(collider) = self.collider_set.get_mut(floor_handle) {
                        if self.saved_floor_friction.is_none() {
                            self.saved_floor_friction = Some(collider.friction());
                        }
                        collider.set_friction(0.01);
                    }
                }
            }
            ChaosEffectType::BombRain => {
                for _ in 0..5 {
                    let x = self.rng.gen_range(-5.0..5.0);
                    let z = self.rng.gen_range(-3.0..3.0);
                    let bomb_id = self.next_deterministic_uuid();
                    self.spawn_ground_item_with_state(
                        bomb_id,
                        "bomb".into(),
                        Vector3::new(x, self.map_config.arena.floor_y + 10.0, z),
                        "falling".into(),
                        Some(BOMB_RAIN_FUSE_SECS),
                    );
                }
            }
            ChaosEffectType::TurboStamina => {
                for player in self.players.values_mut() {
                    player.max_stamina = 200.0;
                    player.stamina = 200.0;
                }
            }
        }
    }

    fn restore_after_chaos_card(&mut self) {
        if let Some(card) = self.active_chaos_card.take() {
            match card.effect_type {
                ChaosEffectType::LowGravity => {
                    self.gravity.y = -9.81;
                }
                ChaosEffectType::IceFloor => {
                    let restore_friction = self
                        .saved_floor_friction
                        .take()
                        .unwrap_or(self.base_floor_friction);
                    if let Some(floor_handle) = self.arena_floor_collider {
                        if let Some(collider) = self.collider_set.get_mut(floor_handle) {
                            collider.set_friction(restore_friction);
                        }
                    }
                }
                ChaosEffectType::TurboStamina => {
                    for player in self.players.values_mut() {
                        player.max_stamina = MAX_STAMINA;
                        player.stamina = player.stamina.min(MAX_STAMINA);
                    }
                }
                ChaosEffectType::GiantPlushies => {
                    let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
                    for pid in player_ids {
                        if let Some(player) = self.players.get_mut(&pid) {
                            if let Some(orig) = player.original_scale.take() {
                                let old_scale = player.current_scale;
                                player.current_scale = orig;
                                player.rig.scale_rig(
                                    &mut self.rigid_body_set,
                                    &mut self.collider_set,
                                    &mut self.impulse_joint_set,
                                    old_scale,
                                    orig,
                                );
                            }
                        }
                    }
                }
                ChaosEffectType::BombRain => {}
            }
        }
        self.chaos_card_timer = 0.0;
    }
}

#[cfg(any(feature = "wasm", test))]
fn map_id_from_wasm_index(map_id: u8) -> BMMapId {
    match map_id {
        0 => BMMapId::SteamingDimsumTable,
        1 => BMMapId::FloatingDuckyTub,
        2 => BMMapId::GummySpringBox,
        3 => BMMapId::TetCandyTray,
        4 => BMMapId::BobaMilkTeaFactory,
        5 => BMMapId::ToyTrainStation,
        6 => BMMapId::VelvetValley,
        7 => BMMapId::SweetCanyon,
        8 => BMMapId::MarshmallowMaze,
        9 => BMMapId::GummyPlains,
        10 => BMMapId::CottonPeaks,
        11 => BMMapId::BouncyArena,
        _ => BMMapId::SteamingDimsumTable,
    }
}

pub fn game_mode_from_wasm_index(mode: u8) -> BMGameMode {
    match mode {
        0 => BMGameMode::PlushieKnockout,
        1 => BMGameMode::ColorRush,
        2 => BMGameMode::GummyCandyRush,
        3 => BMGameMode::PartyCup,
        _ => BMGameMode::PlushieKnockout,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WasmStepResult {
    pub snapshot: SimSnapshot,
    pub events: Vec<SimEvent>,
}

#[cfg(test)]
mod map_id_tests {
    use super::{map_id_from_wasm_index, BMMapId};

    #[test]
    fn wasm_map_indices_cover_every_protocol_map() {
        let expected = [
            BMMapId::SteamingDimsumTable,
            BMMapId::FloatingDuckyTub,
            BMMapId::GummySpringBox,
            BMMapId::TetCandyTray,
            BMMapId::BobaMilkTeaFactory,
            BMMapId::ToyTrainStation,
            BMMapId::VelvetValley,
            BMMapId::SweetCanyon,
            BMMapId::MarshmallowMaze,
            BMMapId::GummyPlains,
            BMMapId::CottonPeaks,
            BMMapId::BouncyArena,
        ];

        for (index, map_id) in (0u8..).zip(expected) {
            assert_eq!(map_id_from_wasm_index(index), map_id);
        }
        assert_eq!(
            map_id_from_wasm_index(u8::MAX),
            BMMapId::SteamingDimsumTable
        );
    }
}

#[cfg(feature = "wasm")]
mod wasm_bindings {
    use super::*;
    use std::sync::Mutex;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub struct WasmWorld {
        inner: Mutex<BMWorld>,
    }

    #[wasm_bindgen]
    impl WasmWorld {
        #[wasm_bindgen(constructor)]
        pub fn new(map_id: u8, max_rounds: u32, round_duration: f32, seed: u64) -> WasmWorld {
            console_error_panic_hook::set_once();
            let map = map_id_from_wasm_index(map_id);
            WasmWorld {
                inner: Mutex::new(BMWorld::new(map, max_rounds, round_duration, seed)),
            }
        }

        #[wasm_bindgen]
        pub fn new_with_mode(
            mode: u8,
            map_id: u8,
            max_rounds: u32,
            round_duration: f32,
            seed: u64,
            team_mode: bool,
        ) -> WasmWorld {
            console_error_panic_hook::set_once();
            let game_mode = game_mode_from_wasm_index(mode);
            let map = map_id_from_wasm_index(map_id);
            WasmWorld {
                inner: Mutex::new(BMWorld::new_with_mode(
                    game_mode,
                    map,
                    max_rounds,
                    round_duration,
                    seed,
                    team_mode,
                )),
            }
        }

        #[wasm_bindgen]
        pub fn set_player_customization(
            &mut self,
            player_id: String,
            color: Option<String>,
            accessory: Option<String>,
            team_id: Option<u8>,
        ) -> std::result::Result<(), JsValue> {
            let id = Uuid::parse_str(&player_id).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let mut inner = self.inner.lock().unwrap();
            inner
                .set_player_customization(id, None, color, accessory)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            if team_id.is_some() {
                inner
                    .set_player_team(id, team_id)
                    .map_err(|e| JsValue::from_str(&e.to_string()))?;
            }
            Ok(())
        }

        #[wasm_bindgen]
        pub fn add_player(
            &mut self,
            player_id: String,
            name: String,
            plushie_type: String,
            is_host: bool,
            x: f32,
            y: f32,
            z: f32,
        ) -> std::result::Result<(), JsValue> {
            let id = Uuid::parse_str(&player_id).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let mut inner = self.inner.lock().unwrap();
            inner
                .add_player(id, name, plushie_type, is_host, Vector3::new(x, y, z))
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[wasm_bindgen]
        #[allow(clippy::too_many_arguments)]
        pub fn add_bot(
            &mut self,
            bot_id: String,
            name: String,
            plushie_type: String,
            difficulty: String,
            x: f32,
            y: f32,
            z: f32,
        ) -> std::result::Result<(), JsValue> {
            let id = Uuid::parse_str(&bot_id).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let diff = BotDifficulty::parse(&difficulty);
            let mut inner = self.inner.lock().unwrap();
            inner
                .add_bot(id, name, plushie_type, diff, Vector3::new(x, y, z))
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[wasm_bindgen]
        pub fn start_match(&mut self) -> std::result::Result<(), JsValue> {
            let mut inner = self.inner.lock().unwrap();
            inner
                .start_match()
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[wasm_bindgen]
        pub fn reset_match(&mut self) -> std::result::Result<(), JsValue> {
            let mut inner = self.inner.lock().unwrap();
            inner
                .restart_match()
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[wasm_bindgen]
        pub fn set_win_target(&mut self, win_target: u32) {
            let mut inner = self.inner.lock().unwrap();
            inner.set_win_target(win_target);
        }

        #[wasm_bindgen]
        pub fn set_solo_practice(&mut self, enabled: bool) {
            let mut inner = self.inner.lock().unwrap();
            inner.set_solo_practice(enabled);
        }

        #[wasm_bindgen]
        pub fn step(&mut self, inputs_json: String) -> std::result::Result<String, JsValue> {
            let mut inner = self.inner.lock().unwrap();
            let inputs: Vec<ClientInput> = serde_json::from_str(&inputs_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            inner
                .step(inputs)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let snapshot = inner.snapshot();
            let json =
                serde_json::to_string(&snapshot).map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(json)
        }

        #[wasm_bindgen]
        pub fn step_with_events(
            &mut self,
            inputs_json: String,
        ) -> std::result::Result<String, JsValue> {
            let mut inner = self.inner.lock().unwrap();
            let inputs: Vec<ClientInput> = serde_json::from_str(&inputs_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            inner
                .step(inputs)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let result = WasmStepResult {
                snapshot: inner.snapshot(),
                events: inner.drain_events(),
            };
            let json =
                serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(json)
        }

        #[wasm_bindgen]
        pub fn get_snapshot(&self) -> std::result::Result<String, JsValue> {
            let inner = self.inner.lock().unwrap();
            let snapshot = inner.snapshot();
            let json =
                serde_json::to_string(&snapshot).map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(json)
        }

        #[wasm_bindgen]
        pub fn serialize_world(&self) -> std::result::Result<Vec<u8>, JsValue> {
            let inner = self.inner.lock().unwrap();
            inner
                .serialize_world()
                .map_err(|e| JsValue::from_str(&e.to_string()))
        }

        #[wasm_bindgen]
        pub fn restore_world(world_data: &[u8]) -> std::result::Result<WasmWorld, JsValue> {
            let restored = BMWorld::restore_world(world_data)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(WasmWorld {
                inner: Mutex::new(restored),
            })
        }

        #[wasm_bindgen]
        pub fn restore_world_in_place(
            &mut self,
            world_data: &[u8],
        ) -> std::result::Result<(), JsValue> {
            let restored = BMWorld::restore_world(world_data)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let mut inner = self.inner.lock().unwrap();
            *inner = restored;
            Ok(())
        }

        #[wasm_bindgen]
        pub fn reconcile_player(
            &mut self,
            player_snapshot_json: String,
        ) -> std::result::Result<(), JsValue> {
            let snap: PlayerSnapshot = serde_json::from_str(&player_snapshot_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let mut inner = self.inner.lock().unwrap();
            inner
                .reconcile_from_player_snapshot(&snap)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[allow(clippy::too_many_arguments)]
        #[wasm_bindgen]
        pub fn set_player_kinematics(
            &mut self,
            player_id: String,
            px: f32,
            py: f32,
            pz: f32,
            vx: f32,
            vy: f32,
            vz: f32,
            ax: f32,
            ay: f32,
            az: f32,
        ) -> std::result::Result<(), JsValue> {
            let id = Uuid::parse_str(&player_id).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let mut inner = self.inner.lock().unwrap();
            let existing = inner
                .snapshot()
                .players
                .get(&id)
                .cloned()
                .ok_or_else(|| JsValue::from_str("Player not found"))?;
            inner
                .reconcile_player_state(
                    id,
                    [px, py, pz],
                    existing.rotation,
                    [vx, vy, vz],
                    [ax, ay, az],
                    existing.state,
                    existing.stamina,
                    existing.max_stamina,
                    existing.muscle_strength,
                    existing.look_yaw,
                    existing.last_processed_input_seq,
                )
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[wasm_bindgen]
        pub fn sim_version(&self) -> String {
            env!("CARGO_PKG_VERSION").to_string()
        }
    }
}
