use bm_protocol::*;
pub use nalgebra::{Point, Point3, UnitQuaternion, Vector3};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;
use uuid::Uuid;

pub mod ragdoll;
pub use ragdoll::*;

pub const FIXED_TIMESTEP: f32 = 1.0 / 60.0;
pub const ARENA_HALF_EXTENTS: Vector3<f32> = Vector3::new(6.0, 0.5, 4.0);
pub const JUMP_IMPULSE: f32 = 8.0;
pub const SLAP_IMPULSE: f32 = 13.5;
pub const SLAP_COOLDOWN: f32 = 0.5;
pub const GRAB_RANGE: f32 = 1.5;
pub const THROW_IMPULSE: f32 = 15.0;
pub const GHOST_MOVE_SPEED: f32 = 8.0;
pub const DEFAULT_BOMB_FUSE_SECS: f32 = 2.5;
pub const BOMB_RAIN_FUSE_SECS: f32 = 2.0;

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub tick: u32,
    pub phase: BMPhase,
    pub round_number: u32,
    pub round_time_remaining: f32,
    pub players: BTreeMap<Uuid, PlayerSnapshot>,
    pub hazards: Vec<HazardSnapshot>,
    pub ground_items: Vec<GroundItemSnapshot>,
    pub ghosts: Vec<GhostSnapshot>,
    pub podium: Vec<PodiumEntry>,
    pub winner_id: Option<Uuid>,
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

#[derive(Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub rigid_body_set: RigidBodySet,
    pub collider_set: ColliderSet,
    pub impulse_joint_set: ImpulseJointSet,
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
    pub base_floor_friction: f32,
    pub saved_floor_friction: Option<f32>,
    pub next_player_slot: u32,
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
    event_handler: (),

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
    pending_events: Vec<SimEvent>,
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
        let map_config = load_map_config(&map_id);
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
            event_handler: (),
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
            round_number: 0,
            max_rounds,
            win_target: max_rounds,
            round_timer: 0.0,
            round_duration,
            map_id,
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
            pending_events: Vec::new(),
        };

        world.setup_arena();
        world.query_pipeline.update(&world.collider_set);
        world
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
            .any(|h| h.hazard_type == "tilt_platform");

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

        let floor_collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
            .friction(map_config.arena.friction)
            .restitution(map_config.arena.restitution)
            .collision_groups(arena_collision_groups())
            .build();
        let floor_collider_handle = self.collider_set.insert_with_parent(
            floor_collider,
            floor_handle,
            &mut self.rigid_body_set,
        );
        self.arena_floor_collider = Some(floor_collider_handle);

        for h in &map_config.hazards {
            let pos = Vector3::new(h.position[0], h.position[1], h.position[2]);
            let hazard_id = self.next_deterministic_uuid();

            match h.hazard_type.as_str() {
                "moving_lid" => {
                    let lid_half = Vector3::new(0.9, 0.25, 0.9);
                    let body = RigidBodyBuilder::kinematic_position_based()
                        .translation(pos)
                        .build();
                    let handle = self.rigid_body_set.insert(body);
                    let collider = ColliderBuilder::cuboid(lid_half.x, lid_half.y, lid_half.z)
                        .friction(0.6)
                        .restitution(0.2)
                        .sensor(false)
                        .collision_groups(arena_collision_groups())
                        .build();
                    let collider_handle = self.collider_set.insert_with_parent(
                        collider,
                        handle,
                        &mut self.rigid_body_set,
                    );
                    self.hazards.insert(
                        hazard_id,
                        HazardPhysics {
                            id: hazard_id,
                            hazard_type: h.hazard_type.clone(),
                            body_handle: Some(handle),
                            collider_handle: Some(collider_handle),
                            origin: pos,
                            position: pos,
                            rotation: UnitQuaternion::identity(),
                            scale: lid_half * 2.0,
                            active: true,
                            timer: 0.0,
                            params: h.params.clone(),
                        },
                    );
                }
                "tilt_platform" => {
                    self.hazards.insert(
                        hazard_id,
                        HazardPhysics {
                            id: hazard_id,
                            hazard_type: h.hazard_type.clone(),
                            body_handle: Some(floor_handle),
                            collider_handle: Some(floor_collider_handle),
                            origin: floor_center,
                            position: floor_center,
                            rotation: UnitQuaternion::identity(),
                            scale: half * 2.0,
                            active: true,
                            timer: 0.0,
                            params: h.params.clone(),
                        },
                    );
                }
                _ => {
                    let body = RigidBodyBuilder::fixed().translation(pos).build();
                    let handle = self.rigid_body_set.insert(body);
                    let collider = ColliderBuilder::cuboid(0.5, 0.5, 0.5)
                        .sensor(true)
                        .collision_groups(arena_collision_groups())
                        .build();
                    let collider_handle = self.collider_set.insert_with_parent(
                        collider,
                        handle,
                        &mut self.rigid_body_set,
                    );
                    self.hazards.insert(
                        hazard_id,
                        HazardPhysics {
                            id: hazard_id,
                            hazard_type: h.hazard_type.clone(),
                            body_handle: Some(handle),
                            collider_handle: Some(collider_handle),
                            origin: pos,
                            position: pos,
                            rotation: UnitQuaternion::identity(),
                            scale: Vector3::new(1.0, 1.0, 1.0),
                            active: true,
                            timer: 0.0,
                            params: h.params.clone(),
                        },
                    );
                }
            }
        }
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
            is_grounded: false,
            jump_cooldown: 0.0,
            dash_cooldown: 0.0,
            skill_cooldown: 0.0,
            mash_accumulator: 0.0,
            stun_timer: 0.0,
            recovery_timer: 0.0,
            recovery_start_muscle: 1.0,
            muscle_strength: 1.0,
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
        if self.players.len() < 2 {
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
        // Detach any other player that was grabbing the removed player.
        let mut extra_joints = Vec::new();
        for other in self.players.values_mut() {
            if other.grab_target == Some(player_id) {
                other.grab_target = None;
                if let Some(jh) = other.grab_joint.take() {
                    extra_joints.push(jh);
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
        let (body_handle, is_ghost_mode, stun_timer, state) = {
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
                player.state,
            )
        };

        if is_ghost_mode {
            self.process_ghost_input(player_id, input)?;
            return Ok(());
        }

        if stun_timer > 0.0 || state == BMPlayerState::Ragdoll {
            if input.flags.contains(BMInputFlags::MASH) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    player.mash_accumulator += 1.0;
                }
            }
            return Ok(());
        }

        let move_dir = Vector3::new(input.move_x, 0.0, input.move_z);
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
            let current_speed = if input.flags.contains(BMInputFlags::DASH) {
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

            let body = self
                .rigid_body_set
                .get_mut(body_handle)
                .ok_or(SimError::Physics("Body not found".into()))?;
            let target_vel = move_dir * current_speed;
            let linvel = body.linvel();
            let new_linvel = Vector3::new(target_vel.x, linvel.y, target_vel.z);
            body.set_linvel(new_linvel, true);

            if input.flags.contains(BMInputFlags::JUMP) {
                if let Some(player) = self.players.get_mut(&player_id) {
                    if player.is_grounded && player.jump_cooldown <= 0.0 {
                        let mut vel = *body.linvel();
                        vel.y = JUMP_IMPULSE;
                        body.set_linvel(vel, true);
                        player.is_grounded = false;
                        player.jump_cooldown = 0.3;
                        player.state = BMPlayerState::Jumping;
                    }
                }
            }
        }

        let do_slap = self
            .players
            .get(&player_id)
            .map(|p| input.flags.contains(BMInputFlags::SLAP) && p.last_slap_time <= 0.0)
            .unwrap_or(false);

        if do_slap {
            self.do_slap(player_id, body_handle)?;
            if let Some(player) = self.players.get_mut(&player_id) {
                player.last_slap_time = SLAP_COOLDOWN;
            }
        }

        if input.flags.contains(BMInputFlags::GRAB) {
            let has_target = self
                .players
                .get(&player_id)
                .map(|p| p.grab_target.is_some())
                .unwrap_or(false);
            if !has_target && !self.try_pickup_item(player_id, body_handle)? {
                self.try_grab(player_id, body_handle)?;
            }
        }

        if input.flags.contains(BMInputFlags::THROW) {
            let has_grab_target = self
                .players
                .get(&player_id)
                .map(|p| p.grab_target.is_some())
                .unwrap_or(false);
            let has_held_item = self
                .players
                .get(&player_id)
                .map(|p| p.held_item.is_some())
                .unwrap_or(false);
            if has_grab_target {
                self.do_throw(player_id, body_handle)?;
            } else if has_held_item {
                self.do_throw_item(player_id, body_handle)?;
            }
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

    fn do_slap(&mut self, attacker_id: Uuid, attacker_body: RigidBodyHandle) -> SimResult<()> {
        let attacker_pos = *self
            .rigid_body_set
            .get(attacker_body)
            .ok_or(SimError::Physics("Attacker body missing".into()))?
            .translation();
        let is_flying_attack = self
            .players
            .get(&attacker_id)
            .map(|p| !p.is_grounded || p.state == BMPlayerState::Dashing)
            .unwrap_or(false);
        let has_hammer = self
            .players
            .get(&attacker_id)
            .and_then(|p| p.held_item)
            .and_then(|(item_id, _)| self.ground_items.get(&item_id))
            .map(|it| it.item_type == "toy_hammer")
            .unwrap_or(false);
        let slap_range = if has_hammer {
            2.5
        } else if is_flying_attack {
            2.05
        } else {
            1.8
        };
        let slap_force = if has_hammer {
            SLAP_IMPULSE * 1.65
        } else if is_flying_attack {
            SLAP_IMPULSE * 1.45
        } else {
            SLAP_IMPULSE
        };

        let mut targets = Vec::new();
        for (target_id, target_player) in &self.players {
            if *target_id == attacker_id {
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
                if dist < slap_range && dist > 0.1 {
                    targets.push((*target_id, target_player.rig.clone(), dir / dist));
                }
            }
        }

        for (target_id, rig, force_dir) in targets {
            let mut impulse = force_dir * slap_force;
            if has_hammer {
                impulse.y += 3.4;
            } else if is_flying_attack {
                impulse.y += 2.8;
            } else {
                impulse.y += 1.6;
            }
            apply_rig_impulse(&rig, &mut self.rigid_body_set, impulse * 0.45, 0.8);
            if let Some(target_player_mut) = self.players.get_mut(&target_id) {
                target_player_mut.state = if slap_force > 15.0 {
                    BMPlayerState::Ragdoll
                } else {
                    BMPlayerState::Tumbling
                };
                target_player_mut.stun_timer = 0.6;
                target_player_mut.upright_correction = 0.0;
                target_player_mut.muscle_strength =
                    default_target_muscle_strength(target_player_mut.state);
            }
        }
        Ok(())
    }

    fn try_grab(&mut self, grabber_id: Uuid, grabber_body: RigidBodyHandle) -> SimResult<()> {
        let grabber_pos = *self
            .rigid_body_set
            .get(grabber_body)
            .ok_or(SimError::Physics("Grabber body missing".into()))?
            .translation();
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
                let target_pos = target_body.translation();
                let dist = (target_pos - grabber_pos).magnitude();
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
                let anchor1 = Point::from(Vector3::new(0.0, 0.45, 0.0));
                let anchor2 = Point::from(Vector3::new(0.0, 0.0, 0.0));
                let joint = FixedJointBuilder::new()
                    .local_anchor1(anchor1)
                    .local_anchor2(anchor2)
                    .build();
                let joint_handle =
                    self.impulse_joint_set
                        .insert(grabber_body, target_body_handle, joint, true);

                if let Some(grabber) = self.players.get_mut(&grabber_id) {
                    grabber.grab_target = Some(target_id);
                    grabber.grab_joint = Some(joint_handle);
                    grabber.state = BMPlayerState::Grabbing;
                }
                if let Some(target) = self.players.get_mut(&target_id) {
                    target.state = BMPlayerState::Tumbling;
                    target.stun_timer = 1.0;
                    target.muscle_strength = 0.3;
                }
            }
        }
        Ok(())
    }

    fn do_throw(&mut self, thrower_id: Uuid, thrower_body: RigidBodyHandle) -> SimResult<()> {
        let target_id = self
            .players
            .get_mut(&thrower_id)
            .and_then(|t| t.grab_target.take());

        if let Some(target_id) = target_id {
            let joint_handle = self
                .players
                .get_mut(&thrower_id)
                .and_then(|t| t.grab_joint.take());

            if let Some(joint_handle) = joint_handle {
                self.impulse_joint_set.remove(joint_handle, true);
            }

            let torque_impulse = Vector3::new(
                self.rng.gen_range(-5.0..5.0),
                self.rng.gen_range(-5.0..5.0),
                self.rng.gen_range(-5.0..5.0),
            );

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
                let delta = target_pos - thrower_pos;
                let dir = if delta.magnitude() > 1e-4 {
                    delta.normalize()
                } else {
                    Vector3::new(0.0, 0.0, 1.0)
                };
                let impulse = dir * THROW_IMPULSE + Vector3::new(0.0, 5.0, 0.0);

                apply_rig_impulse(&target_rig, &mut self.rigid_body_set, impulse * 0.55, 0.45);
                if let Some(target_body_mut) = self.rigid_body_set.get_mut(target_rig.pelvis) {
                    target_body_mut.apply_torque_impulse(torque_impulse, true);
                }

                if let Some(target_mut) = self.players.get_mut(&target_id) {
                    target_mut.state = BMPlayerState::Ragdoll;
                    target_mut.stun_timer = 1.5;
                    target_mut.muscle_strength = 0.0;
                }
            }

            if let Some(thrower) = self.players.get_mut(&thrower_id) {
                thrower.state = BMPlayerState::Idle;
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
        let pickup_range = 1.8;

        let mut closest_item: Option<(Uuid, RigidBodyHandle, String)> = None;
        let mut closest_dist = pickup_range;

        for (item_id, item) in &self.ground_items {
            if item.held_by.is_some() {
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
            let anchor1 = Point::from(Vector3::new(0.0, 0.5, 0.0));
            let anchor2 = Point::from(Vector3::new(0.0, 0.0, 0.0));
            let joint = FixedJointBuilder::new()
                .local_anchor1(anchor1)
                .local_anchor2(anchor2)
                .build();
            let joint_handle =
                self.impulse_joint_set
                    .insert(player_body, item_body_handle, joint, true);

            if let Some(player) = self.players.get_mut(&player_id) {
                player.held_item = Some((item_id, joint_handle));
            }
            if let Some(item) = self.ground_items.get_mut(&item_id) {
                item.held_by = Some(player_id);
                item.hold_joint = Some(joint_handle);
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

            if let Some(player) = self.players.get_mut(&player_id) {
                player.state = BMPlayerState::Throwing;
                player.skill_cooldown = 0.3;
            }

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
                    let dir = if (item_pos - player_pos).magnitude() > 0.1 {
                        (item_pos - player_pos).normalize()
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
                || player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
            {
                return Ok(());
            }
            (player.plushie_type.clone(), player.stamina >= 20.0)
        };

        let (ref plushie_type, has_stamina) = skill_info;
        if !has_stamina {
            return Ok(());
        }

        if let Some(player) = self.players.get_mut(&player_id) {
            player.stamina -= 20.0;
            player.skill_cooldown = 10.0;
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
            })
            .filter_map(|(pid, target)| {
                self.rigid_body_set.get(target.body_handle).map(|t| {
                    let pos = *t.translation();
                    let dist = (pos - player_pos).magnitude();
                    (*pid, target.rig.clone(), pos, dist)
                })
            })
            .collect();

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
                    }
                }
            }
            "miu" => {
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let vel = body_mut.linvel();
                    let speed_mult = 2.5;
                    body_mut.set_linvel(
                        Vector3::new(vel.x * speed_mult, vel.y, vel.z * speed_mult),
                        true,
                    );
                }
                if let Some(player) = self.players.get_mut(&player_id) {
                    player.stun_timer = 0.0;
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
                for (_pid, rig, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 1e-4 {
                        let dir = (*tpos - player_pos).normalize();
                        apply_rig_impulse(rig, &mut self.rigid_body_set, dir * force * 0.55, 0.45);
                    }
                }
            }
            "bep" => {
                let cone_range = 4.0;
                let stun_duration = 1.5;
                let look_dir = Vector3::new(look_yaw.sin(), 0.0, look_yaw.cos());
                for (pid, _rig, tpos, dist) in &target_data {
                    if *dist < cone_range && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) > 0.5 {
                            if let Some(t) = self.players.get_mut(pid) {
                                t.state = BMPlayerState::Stunned;
                                t.stun_timer = stun_duration;
                                t.muscle_strength = 0.3;
                            }
                        }
                    }
                }
            }
            "com" => {
                let fetch_range = 5.0;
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
                            ib_mut.apply_impulse(dir * 15.0, true);
                        }
                    }
                    if let Some(item) = self.ground_items.get_mut(&item_id) {
                        item.state = "fetched".into();
                    }
                }
            }
            "bong" => {
                let grab_range = 3.5;
                let pull_force = 12.0;
                let mut closest: Option<(Uuid, RigHandles, Vector3<f32>, f32)> = None;
                let mut closest_dist = grab_range;
                for (pid, rig, tpos, dist) in &target_data {
                    if *dist < closest_dist {
                        closest_dist = *dist;
                        closest = Some((*pid, rig.clone(), *tpos, *dist));
                    }
                }
                if let Some((_target_id, rig, target_pos, _dist)) = closest {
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
                }
            }
            "hatde" => {
                for i in 0..3 {
                    let angle = i as f32 * 2.0 * std::f32::consts::PI / 3.0;
                    let x = player_pos.x + angle.cos() * 1.5;
                    let z = player_pos.z + angle.sin() * 1.5;
                    let feather_id = self.next_deterministic_uuid();
                    self.spawn_ground_item(
                        feather_id,
                        "giant_candy".into(),
                        Vector3::new(x, player_pos.y + 1.0, z),
                    );
                }
                let radius = 3.0;
                let force = 10.0;
                for (_pid, rig, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        apply_rig_impulse(rig, &mut self.rigid_body_set, dir * force * 0.55, 0.45);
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
                    }
                }
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    let mut vel = *body_mut.linvel();
                    vel.y = -5.0;
                    body_mut.set_linvel(vel, true);
                }
            }
            _ => {}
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

        let collider = match item_type.as_str() {
            "toy_hammer" => ColliderBuilder::cuboid(0.2, 0.5, 0.1),
            "bomb" => ColliderBuilder::ball(0.3),
            "banana" => ColliderBuilder::cuboid(0.15, 0.05, 0.4),
            "water_balloon" => ColliderBuilder::ball(0.2),
            "giant_candy" => ColliderBuilder::ball(0.4),
            _ => ColliderBuilder::ball(0.2),
        };

        let collider = collider
            .friction(0.4)
            .restitution(0.6)
            .density(0.5)
            .collision_groups(item_collision_groups())
            .build();
        let collider_handle =
            self.collider_set
                .insert_with_parent(collider, body_handle, &mut self.rigid_body_set);

        let fuse_timer = if item_type == "bomb" {
            Some(fuse_override.unwrap_or(DEFAULT_BOMB_FUSE_SECS))
        } else {
            fuse_override
        };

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
            },
        );
        self.pending_events.push(SimEvent::ItemSpawned {
            item_id,
            item_type,
            position: [position.x, position.y, position.z],
        });
    }

    fn spawn_random_item(&mut self) {
        const ITEM_TYPES: &[&str] = &[
            "toy_hammer",
            "bomb",
            "banana",
            "water_balloon",
            "giant_candy",
        ];
        let idx = self.rng.gen_range(0..ITEM_TYPES.len());
        let item_type = ITEM_TYPES[idx].to_string();
        let x = self.rng.gen_range(-4.0..4.0);
        let z = self.rng.gen_range(-3.0..3.0);
        let item_id = self.next_deterministic_uuid();
        self.spawn_ground_item(
            item_id,
            item_type,
            Vector3::new(x, self.map_config.arena.floor_y + 8.0, z),
        );
    }

    pub fn step(&mut self, inputs: Vec<ClientInput>) -> SimResult<()> {
        for input in inputs {
            let _ = self.process_input(input.player_id, &input);
        }

        let mash_players: Vec<Uuid> = self
            .players
            .iter()
            .filter(|(_, p)| p.stun_timer > 0.0 && p.mash_accumulator > 3.0)
            .map(|(id, _)| *id)
            .collect();

        for player in self.players.values_mut() {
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
            if player.skill_cooldown > 0.0 {
                player.skill_cooldown -= FIXED_TIMESTEP;
            }
            if player.stun_timer > 0.0 {
                player.stun_timer -= FIXED_TIMESTEP;
                if player.stun_timer <= 0.0
                    && matches!(
                        player.state,
                        BMPlayerState::Stunned | BMPlayerState::Tumbling | BMPlayerState::Ragdoll
                    )
                {
                    player.recovery_start_muscle = player.muscle_strength;
                    player.state = BMPlayerState::Recovering;
                    player.recovery_timer = RECOVERY_DURATION_SECS;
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
            if player.stamina < player.max_stamina {
                player.stamina =
                    (player.stamina + STAMINA_REGEN_RATE * FIXED_TIMESTEP).min(player.max_stamina);
            }
        }

        for mash_id in mash_players {
            let grabber_ids: Vec<Uuid> = self
                .players
                .iter()
                .filter(|(_, p)| p.grab_target == Some(mash_id))
                .map(|(id, _)| *id)
                .collect();
            for grabber_id in &grabber_ids {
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

        if self.phase == BMPhase::Scramble && self.active_chaos_card.is_none() {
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

        for player in self.players.values_mut() {
            update_player_muscle_strength(player, FIXED_TIMESTEP);

            if player.stun_timer > 0.0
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

        // Drive 12-bone Active Ragdoll PD motors + Pelvis/Chest upright stabilization.
        for player in self.players.values() {
            if player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost {
                continue;
            }
            let horiz_speed = self
                .rigid_body_set
                .get(player.body_handle)
                .map(|b| Vector3::new(b.linvel().x, 0.0, b.linvel().z).magnitude())
                .unwrap_or(0.0);

            RigBuilder::drive_active_ragdoll(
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
            );
        }

        self.physics_pipeline.step(
            &self.gravity,
            &self.integration_parameters,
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
            &self.event_handler,
        );

        self.update_player_grounded_state();
        self.update_ledge_grab_state();
        self.update_hazards();
        self.check_eliminations();
        self.update_phase();

        self.tick += 1;
        if self.round_timer > 0.0 {
            self.round_timer = (self.round_timer - FIXED_TIMESTEP).max(0.0);
        }

        Ok(())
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

            let mut grounded = false;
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
                        1.08 * scale,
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

            player.is_grounded = grounded;
            if player.is_grounded
                && player.state == BMPlayerState::Jumping
                && player.jump_cooldown <= 0.0
            {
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
        let hazard_ids: Vec<Uuid> = self.hazards.keys().copied().collect();
        for hazard_id in hazard_ids {
            let Some(hazard) = self.hazards.get_mut(&hazard_id) else {
                continue;
            };
            hazard.timer += FIXED_TIMESTEP;

            match hazard.hazard_type.as_str() {
                "steamer" => {
                    let interval = hazard.params["steam_interval"].as_f64().unwrap_or(3.0) as f32;
                    if hazard.timer >= interval {
                        hazard.timer = 0.0;
                        let force = hazard.params["steam_force"].as_f64().unwrap_or(15.0) as f32;
                        let radius = hazard.params["radius"].as_f64().unwrap_or(2.0) as f32;
                        let hazard_pos = hazard.position;

                        let player_ids: Vec<Uuid> = self.players.keys().copied().collect();
                        for player_id in player_ids {
                            if let Some(target_player) = self.players.get(&player_id) {
                                if target_player.state == BMPlayerState::Eliminated
                                    || target_player.state == BMPlayerState::Ghost
                                {
                                    continue;
                                }
                                let rig = target_player.rig.clone();
                                if let Some(target_body) = self.rigid_body_set.get(rig.pelvis) {
                                    let dist = (target_body.translation() - hazard_pos).magnitude();
                                    if dist < radius && dist > 0.1 {
                                        let dir =
                                            (target_body.translation() - hazard_pos).normalize();
                                        let impulse =
                                            dir * force + Vector3::new(0.0, force * 0.5, 0.0);
                                        apply_rig_impulse(
                                            &rig,
                                            &mut self.rigid_body_set,
                                            impulse * 0.55,
                                            0.45,
                                        );
                                        if let Some(player_mut) = self.players.get_mut(&player_id) {
                                            player_mut.state = BMPlayerState::Tumbling;
                                            player_mut.stun_timer = 0.3;
                                            player_mut.muscle_strength = 0.3;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                "moving_lid" => {
                    if let Some(body_handle) = hazard.body_handle {
                        let range = hazard.params["move_range"].as_f64().unwrap_or(2.0) as f32;
                        let speed = hazard.params["move_speed"].as_f64().unwrap_or(1.0) as f32;
                        let x = hazard.origin.x + (hazard.timer * speed).sin() * range;
                        let z = hazard.origin.z + (hazard.timer * speed * 0.7).cos() * range;
                        let next_pos = Vector3::new(x, hazard.origin.y, z);

                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            body_mut.set_next_kinematic_translation(next_pos);
                        }
                        hazard.position = next_pos;
                    }
                }
                "tilt_platform" => {
                    let angle = hazard.params["tilt_angle"].as_f64().unwrap_or(0.26) as f32;
                    let period = hazard.params["tilt_period"].as_f64().unwrap_or(3.0) as f32;
                    let tilt_x = (hazard.timer * 2.0 * std::f32::consts::PI / period).sin() * angle;
                    let tilt_z =
                        (hazard.timer * 2.0 * std::f32::consts::PI / period * 0.7).cos() * angle;
                    let rotation = UnitQuaternion::from_euler_angles(tilt_x, 0.0, tilt_z);

                    if let Some(body_handle) = hazard.body_handle.or(self.arena_floor_body) {
                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            body_mut.set_next_kinematic_rotation(rotation);
                        }
                    }
                    hazard.rotation = rotation;
                }
                _ => {}
            }
        }
        self.update_ground_item_hazards();
    }

    fn update_ground_item_hazards(&mut self) {
        let mut to_consume: Vec<(Uuid, String, Vector3<f32>)> = Vec::new();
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

            if item.held_by.is_some() {
                continue;
            }
            let Some(item_body) = self.rigid_body_set.get(item.body_handle) else {
                continue;
            };
            let item_pos = *item_body.translation();
            let is_thrown = item.state == "thrown";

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
            let (radius, force, stun) = match kind.as_str() {
                "bomb" => (3.2, 18.0, 0.9),
                "water_balloon" => (2.4, 12.0, 0.55),
                _ => (0.9, 6.5, 0.75),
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
                    p_mut.stun_timer = stun;
                    p_mut.upright_correction = 0.0;
                    p_mut.muscle_strength = 0.0;
                }
            }
        }
    }

    fn check_eliminations(&mut self) {
        let mut eliminated = Vec::new();

        for (player_id, target_player) in &self.players {
            if target_player.state == BMPlayerState::Eliminated
                || target_player.state == BMPlayerState::Ghost
            {
                continue;
            }
            if let Some(body) = self.rigid_body_set.get(target_player.body_handle) {
                let pos = body.translation();
                if pos.y < -10.0 || pos.magnitude() > 30.0 {
                    eliminated.push(*player_id);
                }
            }
        }

        let mut joints_to_remove: Vec<ImpulseJointHandle> = Vec::new();
        for player_id in &eliminated {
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
                player.state = BMPlayerState::Eliminated;
                player.muscle_strength = 0.0;
                player
                    .rig
                    .set_collision_enabled(&mut self.collider_set, false);

                let ghost = GhostPhysics {
                    id: ghost_id,
                    player_id: *player_id,
                    position: Vector3::new(0.0, self.map_config.arena.floor_y + 5.0, 0.0),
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
                    self.pending_events.push(SimEvent::PhaseChange {
                        from: prev,
                        to: BMPhase::Scramble,
                        round_number: self.round_number,
                    });
                }
            }
            BMPhase::Scramble => {
                let alive_count = self
                    .players
                    .values()
                    .filter(|p| {
                        p.state != BMPlayerState::Eliminated && p.state != BMPlayerState::Ghost
                    })
                    .count();
                if alive_count <= 1 || self.round_timer <= 0.0 {
                    let winner_id = if alive_count == 1 {
                        self.players
                            .iter()
                            .find(|(_, p)| {
                                p.state != BMPlayerState::Eliminated
                                    && p.state != BMPlayerState::Ghost
                            })
                            .map(|(id, _)| *id)
                    } else {
                        self.players
                            .iter()
                            .filter(|(_, p)| {
                                p.state != BMPlayerState::Eliminated
                                    && p.state != BMPlayerState::Ghost
                            })
                            .max_by(|(id_a, a), (id_b, b)| {
                                a.score.cmp(&b.score).then(id_b.cmp(id_a))
                            })
                            .map(|(id, _)| *id)
                    };
                    if let Some(winner_id) = winner_id {
                        if let Some(winner) = self.players.get_mut(&winner_id) {
                            winner.round_wins += 1;
                            winner.score += 100;
                        }
                    }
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
                player.grab_target = None;
                player.state = BMPlayerState::Idle;
                player.stamina = player.max_stamina;
                player.stun_timer = 0.0;
                player.recovery_timer = 0.0;
                player.recovery_start_muscle = 1.0;
                player.muscle_strength = 1.0;
                player.upright_correction = 1.0;
                player.ledge_grab_state = LedgeGrabState::None;
                player.ledge_contact_normal = None;
                player.ledge_contact_point = None;
                player.ledge_hang_timer = 0.0;
                player.wants_climb = false;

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
        )
    }

    pub fn grab_part_label(&self, player_id: Uuid) -> Option<&'static str> {
        let player = self.players.get(&player_id)?;
        let joint = self.impulse_joint_set.get(player.grab_joint?)?;
        let target_id = player.grab_target?;
        let target = self.players.get(&target_id)?;
        let grabbed_body = joint.body2;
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

        SimSnapshot {
            tick: self.tick,
            phase: self.phase,
            round_number: self.round_number,
            round_time_remaining: self.round_timer.max(0.0),
            players,
            hazards,
            ground_items,
            ghosts,
            podium,
            winner_id,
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
            base_floor_friction: self.base_floor_friction,
            saved_floor_friction: self.saved_floor_friction,
            next_player_slot: self.next_player_slot,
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
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            query_pipeline,
            physics_hooks: (),
            event_handler: (),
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
            pending_events: Vec::new(),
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
        pub fn start_match(&mut self) -> std::result::Result<(), JsValue> {
            let mut inner = self.inner.lock().unwrap();
            inner
                .start_match()
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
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
