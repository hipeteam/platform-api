use rapier3d::prelude::*;
pub use nalgebra::{Vector3, UnitQuaternion, Point};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use bincode;
use serde::{Deserialize, Serialize};
use bm_protocol::*;
use std::collections::HashMap;
use thiserror::Error;
use uuid::Uuid;

pub const FIXED_TIMESTEP: f32 = 1.0 / 60.0;
pub const ARENA_HALF_EXTENTS: Vector3<f32> = Vector3::new(6.0, 0.5, 4.0);
pub const PLAYER_CAPSULE_RADIUS: f32 = 0.5;
pub const PLAYER_CAPSULE_HALF_HEIGHT: f32 = 1.0;
pub const MAX_STAMINA: f32 = 100.0;
pub const STAMINA_REGEN_RATE: f32 = 15.0;
pub const STAMINA_DASH_COST: f32 = 30.0;
pub const MOVE_SPEED: f32 = 6.0;
pub const DASH_SPEED: f32 = 18.0;
pub const JUMP_IMPULSE: f32 = 8.0;
pub const SLAP_IMPULSE: f32 = 12.0;
pub const SLAP_COOLDOWN: f32 = 0.5;
pub const GRAB_RANGE: f32 = 1.5;
pub const THROW_IMPULSE: f32 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgeGrabState {
    None,
    Reach,
    Hang,
    Climb,
    Fall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerPhysics {
    pub body_handle: RigidBodyHandle,
    pub collider_handle: ColliderHandle,
    pub state: BMPlayerState,
    pub stamina: f32,
    pub max_stamina: f32,
    pub score: u32,
    pub last_slap_time: f32,
    pub grab_target: Option<Uuid>,
    pub grab_joint: Option<ImpulseJointHandle>,
    pub is_grounded: bool,
    pub jump_cooldown: f32,
    pub dash_cooldown: f32,
    pub mash_accumulator: f32,
    pub stun_timer: f32,
    pub recovery_timer: f32,
    pub ledge_grab_state: LedgeGrabState,
    pub ledge_contact_normal: Option<Vector3<f32>>,
    pub ledge_contact_point: Option<Vector3<f32>>,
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HazardPhysics {
    pub id: Uuid,
    pub hazard_type: String,
    pub body_handle: Option<RigidBodyHandle>,
    pub collider_handle: Option<ColliderHandle>,
    pub position: Vector3<f32>,
    pub rotation: UnitQuaternion<f32>,
    pub scale: Vector3<f32>,
    pub active: bool,
    pub timer: f32,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhostPhysics {
    pub id: Uuid,
    pub player_id: Uuid,
    pub position: Vector3<f32>,
    pub haunt_cooldown: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub tick: u32,
    pub phase: BMPhase,
    pub round_number: u32,
    pub round_time_remaining: f32,
    pub players: HashMap<Uuid, PlayerSnapshot>,
    pub hazards: Vec<HazardSnapshot>,
    pub ground_items: Vec<GroundItemSnapshot>,
    pub ghosts: Vec<GhostSnapshot>,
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

    players: HashMap<Uuid, PlayerPhysics>,
    ground_items: HashMap<Uuid, GroundItemPhysics>,
    hazards: HashMap<Uuid, HazardPhysics>,
    ghosts: HashMap<Uuid, GhostPhysics>,

    arena_floor_collider: Option<ColliderHandle>,
    arena_walls: Vec<ColliderHandle>,

    tick: u32,
    phase: BMPhase,
    round_number: u32,
    max_rounds: u32,
    round_timer: f32,
    round_duration: f32,
    map_id: BMMapId,
    rng: ChaCha8Rng,
    chaos_cards: Vec<ChaosCardEffect>,
    active_chaos_card: Option<ChaosCardEffect>,
    chaos_card_timer: f32,
}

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

impl BMWorld {
    pub fn new(map_id: BMMapId, max_rounds: u32, round_duration: f32, seed: u64) -> Self {
        let gravity = Vector3::new(0.0, -9.81, 0.0);
        let mut integration_parameters = IntegrationParameters::default();
        integration_parameters.dt = FIXED_TIMESTEP;
        integration_parameters.contact_damping_ratio = 0.2;
        integration_parameters.max_ccd_substeps = 4;

        let mut world = Self {
            physics_pipeline: PhysicsPipeline::new(),
            gravity,
            integration_parameters,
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
            players: HashMap::new(),
            ground_items: HashMap::new(),
            hazards: HashMap::new(),
            ghosts: HashMap::new(),
            arena_floor_collider: None,
            arena_walls: Vec::new(),
            tick: 0,
            phase: BMPhase::Lobby,
            round_number: 0,
            max_rounds,
            round_timer: 0.0,
            round_duration,
            map_id,
            rng: ChaCha8Rng::seed_from_u64(seed),
            chaos_cards: Self::default_chaos_cards(),
            active_chaos_card: None,
            chaos_card_timer: 0.0,
        };

        world.setup_arena();
        world
    }

    fn default_chaos_cards() -> Vec<ChaosCardEffect> {
        vec![
            ChaosCardEffect { id: "low_gravity".into(), name: "Low Gravity".into(), duration: 15.0, effect_type: ChaosEffectType::LowGravity },
            ChaosCardEffect { id: "giant_plushies".into(), name: "Giant Plushies".into(), duration: 20.0, effect_type: ChaosEffectType::GiantPlushies },
            ChaosCardEffect { id: "ice_floor".into(), name: "Ice Floor".into(), duration: 15.0, effect_type: ChaosEffectType::IceFloor },
            ChaosCardEffect { id: "bomb_rain".into(), name: "Bomb Rain".into(), duration: 20.0, effect_type: ChaosEffectType::BombRain },
            ChaosCardEffect { id: "turbo_stamina".into(), name: "Turbo Stamina".into(), duration: 15.0, effect_type: ChaosEffectType::TurboStamina },
        ]
    }

    fn setup_arena(&mut self) {
        let floor_body = RigidBodyBuilder::fixed()
            .translation(Vector3::new(0.0, -0.5, 0.0))
            .build();
        let floor_handle = self.rigid_body_set.insert(floor_body);

        let floor_collider = ColliderBuilder::cuboid(ARENA_HALF_EXTENTS.x, 0.5, ARENA_HALF_EXTENTS.z)
            .friction(0.6)
            .restitution(0.1)
            .build();
        self.arena_floor_collider = Some(self.collider_set.insert_with_parent(floor_collider, floor_handle, &mut self.rigid_body_set));

        let wall_thickness = 0.5;
        let wall_height = 3.0;

        let walls = vec![
            (Vector3::new(0.0, wall_height / 2.0, -ARENA_HALF_EXTENTS.z - wall_thickness / 2.0), Vector3::new(ARENA_HALF_EXTENTS.x, wall_height / 2.0, wall_thickness / 2.0)),
            (Vector3::new(0.0, wall_height / 2.0, ARENA_HALF_EXTENTS.z + wall_thickness / 2.0), Vector3::new(ARENA_HALF_EXTENTS.x, wall_height / 2.0, wall_thickness / 2.0)),
            (Vector3::new(-ARENA_HALF_EXTENTS.x - wall_thickness / 2.0, wall_height / 2.0, 0.0), Vector3::new(wall_thickness / 2.0, wall_height / 2.0, ARENA_HALF_EXTENTS.z)),
            (Vector3::new(ARENA_HALF_EXTENTS.x + wall_thickness / 2.0, wall_height / 2.0, 0.0), Vector3::new(wall_thickness / 2.0, wall_height / 2.0, ARENA_HALF_EXTENTS.z)),
        ];

        for (pos, half_extents) in walls {
            let wall_body = RigidBodyBuilder::fixed()
                .translation(pos)
                .build();
            let wall_handle = self.rigid_body_set.insert(wall_body);
            let wall_collider = ColliderBuilder::cuboid(half_extents.x, half_extents.y, half_extents.z)
                .friction(0.4)
                .restitution(0.3)
                .build();
            self.arena_walls.push(self.collider_set.insert_with_parent(wall_collider, wall_handle, &mut self.rigid_body_set));
        }

        self.setup_map_hazards();
    }

    fn setup_map_hazards(&mut self) {
        match self.map_id {
            BMMapId::SteamingDimsumTable => {
                self.add_steamer_hazard();
                self.add_moving_lid_hazard();
            }
            BMMapId::FloatingDuckyTub => {
                self.add_tilt_hazard();
            }
            _ => {}
        }
    }

    fn add_steamer_hazard(&mut self) {
        let hazard_id = Uuid::new_v4();
        let pos = Vector3::new(0.0, 0.5, 0.0);
        let body = RigidBodyBuilder::fixed()
            .translation(pos)
            .build();
        let handle = self.rigid_body_set.insert(body);
        let collider = ColliderBuilder::cylinder(0.5, 1.5)
            .translation(Vector3::new(0.0, 1.0, 0.0))
            .sensor(true)
            .build();
        let collider_handle = self.collider_set.insert_with_parent(collider, handle, &mut self.rigid_body_set);

        self.hazards.insert(hazard_id, HazardPhysics {
            id: hazard_id,
            hazard_type: "steamer".into(),
            body_handle: Some(handle),
            collider_handle: Some(collider_handle),
            position: pos,
            rotation: UnitQuaternion::identity(),
            scale: Vector3::new(1.5, 2.0, 1.5),
            active: true,
            timer: 0.0,
            params: serde_json::json!({"steam_interval": 3.0, "steam_force": 15.0, "radius": 2.0}),
        });
    }

    fn add_moving_lid_hazard(&mut self) {
        let hazard_id = Uuid::new_v4();
        let pos = Vector3::new(0.0, 3.0, 0.0);
        let body = RigidBodyBuilder::kinematic_position_based()
            .translation(pos)
            .build();
        let handle = self.rigid_body_set.insert(body);
        let collider = ColliderBuilder::cylinder(0.1, 1.8)
            .translation(Vector3::new(0.0, 0.0, 0.0))
            .build();
        let collider_handle = self.collider_set.insert_with_parent(collider, handle, &mut self.rigid_body_set);

        self.hazards.insert(hazard_id, HazardPhysics {
            id: hazard_id,
            hazard_type: "moving_lid".into(),
            body_handle: Some(handle),
            collider_handle: Some(collider_handle),
            position: pos,
            rotation: UnitQuaternion::identity(),
            scale: Vector3::new(1.8, 0.2, 1.8),
            active: true,
            timer: 0.0,
            params: serde_json::json!({"move_range": 2.0, "move_speed": 1.0}),
        });
    }

    fn add_tilt_hazard(&mut self) {
        let hazard_id = Uuid::new_v4();
        self.hazards.insert(hazard_id, HazardPhysics {
            id: hazard_id,
            hazard_type: "tilt_platform".into(),
            body_handle: None,
            collider_handle: None,
            position: Vector3::zeros(),
            rotation: UnitQuaternion::identity(),
            scale: Vector3::new(ARENA_HALF_EXTENTS.x * 2.0, 0.1, ARENA_HALF_EXTENTS.z * 2.0),
            active: true,
            timer: 0.0,
            params: serde_json::json!({"tilt_angle": 0.26, "tilt_period": 3.0}),
        });
    }

    pub fn add_player(&mut self, player_id: Uuid, _name: String, _plushie_type: String, _is_host: bool, position: Vector3<f32>) -> SimResult<()> {
        if self.players.contains_key(&player_id) {
            return Err(SimError::Physics("Player already exists".into()));
        }

        let body = RigidBodyBuilder::dynamic()
            .translation(position)
            .lock_rotations()
            .can_sleep(false)
            .ccd_enabled(true)
            .build();
        let body_handle = self.rigid_body_set.insert(body);

        let collider = ColliderBuilder::capsule_y(PLAYER_CAPSULE_HALF_HEIGHT, PLAYER_CAPSULE_RADIUS)
            .friction(0.5)
            .restitution(0.3)
            .density(1.0)
            .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
            .build();
        let collider_handle = self.collider_set.insert_with_parent(collider, body_handle, &mut self.rigid_body_set);

        let player_physics = PlayerPhysics {
            body_handle,
            collider_handle,
            state: BMPlayerState::Idle,
            stamina: MAX_STAMINA,
            max_stamina: MAX_STAMINA,
            score: 0,
            last_slap_time: -SLAP_COOLDOWN,
            grab_target: None,
            grab_joint: None,
            is_grounded: false,
            jump_cooldown: 0.0,
            dash_cooldown: 0.0,
            mash_accumulator: 0.0,
            stun_timer: 0.0,
            recovery_timer: 0.0,
            ledge_grab_state: LedgeGrabState::None,
            ledge_contact_normal: None,
            ledge_contact_point: None,
        };

        self.players.insert(player_id, player_physics);
        Ok(())
    }

    pub fn remove_player(&mut self, player_id: Uuid) -> SimResult<()> {
        if let Some(player) = self.players.remove(&player_id) {
            self.rigid_body_set.remove(
                player.body_handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
            self.collider_set.remove(
                player.collider_handle,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                true,
            );
        }
        Ok(())
    }

    pub fn process_input(&mut self, player_id: Uuid, input: &ClientInput) -> SimResult<()> {
        let body_handle = {
            let player = self.players.get(&player_id).ok_or(SimError::PlayerNotFound(player_id))?;
            if player.stun_timer > 0.0 || player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost {
                return Ok(());
            }
            player.body_handle
        };

        let body_opt = self.rigid_body_set.get_mut(body_handle);
        let body = body_opt.ok_or(SimError::Physics("Body not found".into()))?;

        let move_dir = Vector3::new(input.move_x, 0.0, input.move_z);
        let move_dir = if move_dir.magnitude_squared() > 1.0 {
            let mut d = move_dir;
            d.normalize_mut();
            d
        } else {
            move_dir
        };

        let current_speed = if input.flags.contains(BMInputFlags::DASH) {
            let mut player_opt = self.players.get_mut(&player_id);
            if let Some(player) = player_opt.as_mut() {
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

        let target_vel = move_dir * current_speed;
        let linvel = body.linvel();
        let new_linvel = Vector3::new(target_vel.x, linvel.y, target_vel.z);
        body.set_linvel(new_linvel, true);

        if input.flags.contains(BMInputFlags::JUMP) {
            let mut player_opt = self.players.get_mut(&player_id);
            if let Some(player) = player_opt.as_mut() {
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

        let do_slap = {
            let mut player_opt = self.players.get_mut(&player_id);
            if let Some(player) = player_opt.as_mut() {
                if input.flags.contains(BMInputFlags::SLAP) && player.last_slap_time <= 0.0 {
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };

        if do_slap {
            self.do_slap(player_id, body_handle)?;
            if let Some(player) = self.players.get_mut(&player_id) {
                player.last_slap_time = SLAP_COOLDOWN;
            }
        }

        if input.flags.contains(BMInputFlags::GRAB) {
            self.try_grab(player_id, body_handle)?;
        }

        if input.flags.contains(BMInputFlags::THROW) {
            let player_opt = self.players.get(&player_id);
            if let Some(player) = player_opt {
                if player.grab_target.is_some() {
                    self.do_throw(player_id, body_handle)?;
                }
            }
        }

        if input.flags.contains(BMInputFlags::MASH) {
            if let Some(player) = self.players.get_mut(&player_id) {
                player.mash_accumulator += 1.0;
            }
        }

        if input.flags.contains(BMInputFlags::LEDGE_GRAB) {
            self.try_ledge_grab(player_id, body_handle)?;
        }

        if input.flags.contains(BMInputFlags::HAUNT) {
            self.do_haunt(player_id)?;
        }

        Ok(())
    }

    fn do_slap(&mut self, attacker_id: Uuid, attacker_body: RigidBodyHandle) -> SimResult<()> {
        let attacker_pos = self.rigid_body_set.get(attacker_body).unwrap().translation();
        let slap_range = 1.8;
        let slap_force = SLAP_IMPULSE;

        let mut targets = Vec::new();
        for (target_id, target_player) in &self.players {
            if *target_id == attacker_id {
                continue;
            }
            let target_body_handle = target_player.body_handle;
            if let Some(target_body) = self.rigid_body_set.get(target_body_handle) {
                let target_pos = target_body.translation();
                let dir = target_pos - attacker_pos;
                let dist = dir.magnitude();
                if dist < slap_range && dist > 0.1 {
                    targets.push((*target_id, target_body_handle, dir / dist));
                }
            }
        }

        for (target_id, target_body_handle, force_dir) in targets {
            let impulse = force_dir * slap_force;
            if let Some(target_mut) = self.rigid_body_set.get_mut(target_body_handle) {
                target_mut.apply_impulse(impulse, true);
            }
            if let Some(target_player_mut) = self.players.get_mut(&target_id) {
                target_player_mut.state = BMPlayerState::Tumbling;
                target_player_mut.stun_timer = 0.5;
            }
        }
        Ok(())
    }

    fn try_grab(&mut self, grabber_id: Uuid, grabber_body: RigidBodyHandle) -> SimResult<()> {
        let grabber_pos = self.rigid_body_set.get(grabber_body).unwrap().translation();
        let mut closest_target: Option<Uuid> = None;
        let mut closest_dist = GRAB_RANGE;

        for (target_id, target_player) in &self.players {
            if *target_id == grabber_id {
                continue;
            }
            let target_body_handle = target_player.body_handle;
            if let Some(target_body) = self.rigid_body_set.get(target_body_handle) {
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
                let target_body_handle = target_player.body_handle;
                let grabber_pos = self.rigid_body_set.get(grabber_body).unwrap().translation();
                let target_pos = self.rigid_body_set.get(target_body_handle).unwrap().translation();
                let anchor1 = Point::from(grabber_pos + Vector3::new(0.0, 1.0, 0.0));
                let anchor2 = Point::from(target_pos + Vector3::new(0.0, 1.0, 0.0));
                let joint = FixedJointBuilder::new()
                    .local_anchor1(anchor1)
                    .local_anchor2(anchor2)
                    .build();
                let joint_handle = self.impulse_joint_set.insert(grabber_body, target_body_handle, joint, true);

                if let Some(grabber) = self.players.get_mut(&grabber_id) {
                    grabber.grab_target = Some(target_id);
                    grabber.grab_joint = Some(joint_handle);
                    grabber.state = BMPlayerState::Grabbing;
                }
                if let Some(target) = self.players.get_mut(&target_id) {
                    target.state = BMPlayerState::Tumbling;
                    target.stun_timer = 1.0;
                }
            }
        }
        Ok(())
    }

    fn do_throw(&mut self, thrower_id: Uuid, thrower_body: RigidBodyHandle) -> SimResult<()> {
        let target_id = {
            let thrower = self.players.get_mut(&thrower_id);
            if let Some(thrower) = thrower {
                thrower.grab_target.take()
            } else {
                None
            }
        };

        if let Some(target_id) = target_id {
            let joint_handle = {
                let thrower = self.players.get_mut(&thrower_id);
                if let Some(thrower) = thrower {
                    thrower.grab_joint.take()
                } else {
                    None
                }
            };

            if let Some(joint_handle) = joint_handle {
                self.impulse_joint_set.remove(joint_handle, true);
            }

            if let Some(target_player) = self.players.get(&target_id) {
                let target_body_handle = target_player.body_handle;
                let thrower_pos = self.rigid_body_set.get(thrower_body).unwrap().translation();
                let target_pos = self.rigid_body_set.get(target_body_handle).unwrap().translation();
                let dir = (target_pos - thrower_pos).normalize();
                let impulse = dir * THROW_IMPULSE + Vector3::new(0.0, 5.0, 0.0);

                if let Some(target_body_mut) = self.rigid_body_set.get_mut(target_body_handle) {
                    target_body_mut.apply_impulse(impulse, true);
                    target_body_mut.apply_torque_impulse(Vector3::new(
                        self.rng.gen_range(-5.0..5.0),
                        self.rng.gen_range(-5.0..5.0),
                        self.rng.gen_range(-5.0..5.0),
                    ), true);
                }

                if let Some(target_mut) = self.players.get_mut(&target_id) {
                    target_mut.state = BMPlayerState::Ragdoll;
                    target_mut.stun_timer = 1.5;
                }
            }

            if let Some(thrower) = self.players.get_mut(&thrower_id) {
                thrower.state = BMPlayerState::Idle;
            }
        }
        Ok(())
    }

    fn try_ledge_grab(&mut self, player_id: Uuid, body_handle: RigidBodyHandle) -> SimResult<()> {
        let body = self.rigid_body_set.get(body_handle).unwrap();
        let pos = body.translation();
        let vel = body.linvel();

        if vel.y < -1.0 {
            let ray_pos = Point::from(pos + Vector3::new(0.0, 0.5, 0.0));
            let ray_dir = Vector3::new(0.0, -1.0, 0.0);
            let ray = Ray::new(ray_pos, ray_dir);
            let max_toi = 2.0;

            if let Some((_handle, toi)) = self.query_pipeline.cast_ray(
                &self.rigid_body_set,
                &self.collider_set,
                &ray,
                max_toi,
                true,
                QueryFilter::default().exclude_rigid_body(body_handle),
            ) {
                let contact_point = ray_pos + ray_dir * toi;
                let normal = ray_dir * -1.0;

                if normal.y < 0.5 && normal.magnitude() > 0.1 {
                    if let Some(player) = self.players.get_mut(&player_id) {
                        player.ledge_grab_state = LedgeGrabState::Reach;
                        player.ledge_contact_normal = Some(normal);
                        player.ledge_contact_point = Some(contact_point.coords);
                        player.state = BMPlayerState::LedgeHanging;
                    }
                }
            }
        }
        Ok(())
    }

    fn do_haunt(&mut self, ghost_id: Uuid) -> SimResult<()> {
        if let Some(ghost) = self.ghosts.get_mut(&ghost_id) {
            if ghost.haunt_cooldown <= 0.0 {
                ghost.haunt_cooldown = 5.0;
                let banana_id = Uuid::new_v4();
                let pos = ghost.position + Vector3::new(0.0, 1.0, 0.0);
                self.spawn_ground_item(banana_id, "banana".into(), pos);
            }
        }
        Ok(())
    }

    pub fn spawn_ground_item(&mut self, item_id: Uuid, item_type: String, position: Vector3<f32>) {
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
            .build();
        let collider_handle = self.collider_set.insert_with_parent(collider, body_handle, &mut self.rigid_body_set);

        self.ground_items.insert(item_id, GroundItemPhysics {
            id: item_id,
            item_type,
            body_handle,
            collider_handle,
            held_by: None,
            hold_joint: None,
            state: "spawned".into(),
        });
    }

    pub fn step(&mut self, inputs: Vec<ClientInput>) -> SimResult<()> {
        for input in inputs {
            let _ = self.process_input(input.player_id, &input);
        }

        for player in self.players.values_mut() {
            if player.last_slap_time > 0.0 {
                player.last_slap_time -= FIXED_TIMESTEP;
            }
            if player.jump_cooldown > 0.0 {
                player.jump_cooldown -= FIXED_TIMESTEP;
            }
            if player.dash_cooldown > 0.0 {
                player.dash_cooldown -= FIXED_TIMESTEP;
            }
            if player.stun_timer > 0.0 {
                player.stun_timer -= FIXED_TIMESTEP;
                if player.stun_timer <= 0.0 && player.state == BMPlayerState::Stunned {
                    player.state = BMPlayerState::Recovering;
                    player.recovery_timer = 0.5;
                }
            }
            if player.recovery_timer > 0.0 {
                player.recovery_timer -= FIXED_TIMESTEP;
                if player.recovery_timer <= 0.0 {
                    player.state = BMPlayerState::Idle;
                }
            }
            if player.mash_accumulator > 0.0 {
                player.mash_accumulator -= 2.0 * FIXED_TIMESTEP;
                if player.mash_accumulator < 0.0 {
                    player.mash_accumulator = 0.0;
                }
            }
            if player.stamina < player.max_stamina {
                player.stamina = (player.stamina + STAMINA_REGEN_RATE * FIXED_TIMESTEP).min(player.max_stamina);
            }
        }

        for ghost in self.ghosts.values_mut() {
            if ghost.haunt_cooldown > 0.0 {
                ghost.haunt_cooldown -= FIXED_TIMESTEP;
            }
        }

        if self.chaos_card_timer > 0.0 {
            self.chaos_card_timer -= FIXED_TIMESTEP;
            if self.chaos_card_timer <= 0.0 {
                self.active_chaos_card = None;
            }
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
            &(),
            &(),
        );

        self.update_player_grounded_state();
        self.update_ledge_grab_state();
        self.update_hazards();
        self.check_eliminations();
        self.update_phase();

        self.tick += 1;
        if self.round_timer > 0.0 {
            self.round_timer -= FIXED_TIMESTEP;
        }

        Ok(())
    }

    fn update_player_grounded_state(&mut self) {
        let player_ids: Vec<Uuid> = self.players.keys().cloned().collect();
        for player_id in player_ids {
            if let Some(player) = self.players.get_mut(&player_id) {
                let body_handle = player.body_handle;
                if let Some(body) = self.rigid_body_set.get(body_handle) {
                    let pos = body.translation();
                    let ray_pos = Point::from(pos + Vector3::new(0.0, PLAYER_CAPSULE_HALF_HEIGHT + 0.05, 0.0));
                    let ray_dir = Vector3::new(0.0, -1.0, 0.0);
                    let ray = Ray::new(ray_pos, ray_dir);

                    player.is_grounded = self.query_pipeline.cast_ray(
                        &self.rigid_body_set,
                        &self.collider_set,
                        &ray,
                        0.15,
                        true,
                        QueryFilter::default().exclude_rigid_body(body_handle),
                    ).is_some();

                    if player.is_grounded && player.state == BMPlayerState::Jumping {
                        player.state = BMPlayerState::Idle;
                    }
                }
            }
        }
    }

    fn update_ledge_grab_state(&mut self) {
        let player_ids: Vec<Uuid> = self.players.keys().cloned().collect();
        for player_id in player_ids {
            if let Some(player) = self.players.get_mut(&player_id) {
                match player.ledge_grab_state {
                    LedgeGrabState::Reach => {
                        if let Some(contact_point) = player.ledge_contact_point {
                            let body_handle = player.body_handle;
                            let new_pos = contact_point + Vector3::new(0.0, 1.5, 0.0);
                            if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                                body_mut.set_translation(new_pos, true);
                                body_mut.set_linvel(Vector3::zeros(), true);
                            }
                            player.ledge_grab_state = LedgeGrabState::Hang;
                        }
                    }
                    LedgeGrabState::Hang => {
                        let body_handle = player.body_handle;
                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            body_mut.set_linvel(Vector3::zeros(), true);
                        }
                    }
                    LedgeGrabState::Climb => {
                        let body_handle = player.body_handle;
                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            let pos = body_mut.translation();
                            let pos_y = pos.y;
                            let new_pos = pos + Vector3::new(0.0, 2.0, 1.0) * FIXED_TIMESTEP;
                            body_mut.set_translation(new_pos, true);
                            if let Some(contact_point) = player.ledge_contact_point {
                                if pos_y > contact_point.y + 1.5 {
                                    player.ledge_grab_state = LedgeGrabState::None;
                                    player.state = BMPlayerState::Idle;
                                }
                            }
                        }
                    }
                    LedgeGrabState::Fall => {
                        player.ledge_grab_state = LedgeGrabState::None;
                        player.state = BMPlayerState::Ragdoll;
                    }
                    _ => {}
                }
            }
        }
    }

    fn update_hazards(&mut self) {
        let hazard_ids: Vec<Uuid> = self.hazards.keys().cloned().collect();
        for hazard_id in hazard_ids {
            if let Some(hazard) = self.hazards.get_mut(&hazard_id) {
                hazard.timer += FIXED_TIMESTEP;

                match hazard.hazard_type.as_str() {
                    "steamer" => {
                        if hazard.timer >= hazard.params["steam_interval"].as_f64().unwrap_or(3.0) as f32 {
                            hazard.timer = 0.0;
                            let force = hazard.params["steam_force"].as_f64().unwrap_or(15.0) as f32;
                            let radius = hazard.params["radius"].as_f64().unwrap_or(2.0) as f32;

                            let player_ids: Vec<Uuid> = self.players.keys().cloned().collect();
                            for player_id in player_ids {
                                if let Some(target_player) = self.players.get(&player_id) {
                                    let target_body_handle = target_player.body_handle;
                                    if let Some(target_body) = self.rigid_body_set.get(target_body_handle) {
                                        let dist = (target_body.translation() - hazard.position).magnitude();
                                        if dist < radius && dist > 0.1 {
                                            let dir = (target_body.translation() - hazard.position).normalize();
                                            let impulse = dir * force + Vector3::new(0.0, force * 0.5, 0.0);
                                            if let Some(target_body_mut) = self.rigid_body_set.get_mut(target_body_handle) {
                                                target_body_mut.apply_impulse(impulse, true);
                                            }
                                            if let Some(player_mut) = self.players.get_mut(&player_id) {
                                                player_mut.state = BMPlayerState::Tumbling;
                                                player_mut.stun_timer = 0.3;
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
                            let x = (hazard.timer * speed).sin() * range;
                            let z = (hazard.timer * speed * 0.7).cos() * range;

                            if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                                body_mut.set_translation(
                                    Vector3::new(x, hazard.position.y, z),
                                    true,
                                );
                            }
                            hazard.position.x = x;
                            hazard.position.z = z;
                        }
                    }
                    "tilt_platform" => {
                        let angle = hazard.params["tilt_angle"].as_f64().unwrap_or(0.26) as f32;
                        let period = hazard.params["tilt_period"].as_f64().unwrap_or(3.0) as f32;
                        let tilt_x = (hazard.timer * 2.0 * std::f32::consts::PI / period).sin() * angle;
                        let tilt_z = (hazard.timer * 2.0 * std::f32::consts::PI / period * 0.7).cos() * angle;

                        if let Some(floor_handle) = self.arena_floor_collider {
                            if let Some(collider) = self.collider_set.get_mut(floor_handle) {
                                let rotation = UnitQuaternion::from_euler_angles(tilt_x, 0.0, tilt_z);
                                collider.set_rotation(rotation);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn check_eliminations(&mut self) {
        let mut eliminated = Vec::new();

        for (player_id, target_player) in &self.players {
            let body_handle = target_player.body_handle;
            if let Some(body) = self.rigid_body_set.get(body_handle) {
                let pos = body.translation();
                if pos.y < -10.0 || pos.magnitude() > 50.0 {
                    eliminated.push(*player_id);
                }
            }
        }

        for player_id in eliminated {
            if let Some(player) = self.players.get_mut(&player_id) {
                player.state = BMPlayerState::Eliminated;

                let ghost = GhostPhysics {
                    id: Uuid::new_v4(),
                    player_id,
                    position: Vector3::new(0.0, 5.0, 0.0),
                    haunt_cooldown: 0.0,
                };
                self.ghosts.insert(ghost.id, ghost);
            }
        }
    }

    fn update_phase(&mut self) {
        match self.phase {
            BMPhase::Lobby => {}
            BMPhase::Countdown => {
                if self.round_timer <= 0.0 {
                    self.phase = BMPhase::Scramble;
                    self.round_timer = self.round_duration;
                }
            }
            BMPhase::Scramble => {
                let alive_count = self.players.values().filter(|p| p.state != BMPlayerState::Eliminated).count();
                if alive_count <= 1 || self.round_timer <= 0.0 {
                    self.phase = BMPhase::RoundEnd;
                    self.round_timer = 3.0;
                }
            }
            BMPhase::RoundEnd => {
                if self.round_timer <= 0.0 {
                    self.round_number += 1;
                    if self.round_number >= self.max_rounds {
                        self.phase = BMPhase::MatchEnd;
                    } else {
                        self.reset_round();
                        self.phase = BMPhase::Countdown;
                        self.round_timer = 3.0;
                    }
                }
            }
            BMPhase::MatchEnd => {}
        }
    }

    fn reset_round(&mut self) {
        let spawn_pos = self.get_spawn_position();
        let player_ids: Vec<Uuid> = self.players.keys().cloned().collect();
        for player_id in player_ids {
            if let Some(player) = self.players.get_mut(&player_id) {
                player.state = BMPlayerState::Idle;
                player.stamina = player.max_stamina;

                let body_handle = player.body_handle;
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    body_mut.set_translation(spawn_pos, true);
                    body_mut.set_linvel(Vector3::zeros(), true);
                    body_mut.set_angvel(Vector3::zeros(), true);
                }
            }
        }
        self.ghosts.clear();
        self.ground_items.clear();
        self.setup_map_hazards();
    }

    fn get_spawn_position(&mut self) -> Vector3<f32> {
        let idx = self.rng.gen_range(0..4);
        match idx {
            0 => Vector3::new(-4.0, 1.0, -2.0),
            1 => Vector3::new(4.0, 1.0, -2.0),
            2 => Vector3::new(-4.0, 1.0, 2.0),
            _ => Vector3::new(4.0, 1.0, 2.0),
        }
    }

    pub fn snapshot(&self) -> SimSnapshot {
        let mut players = HashMap::new();

        for (player_id, player) in &self.players {
            let body_handle = player.body_handle;
            if let Some(body) = self.rigid_body_set.get(body_handle) {
                let pos = body.translation();
                let rot = body.rotation();
                let snapshot = PlayerSnapshot {
                    id: *player_id,
                    name: format!("Player_{}", &player_id.to_string()[..8]),
                    plushie_type: "bo".into(),
                    position: [pos.x, pos.y, pos.z],
                    rotation: [rot.i, rot.j, rot.k, rot.w],
                    linear_velocity: [body.linvel().x, body.linvel().y, body.linvel().z],
                    angular_velocity: [body.angvel().x, body.angvel().y, body.angvel().z],
                    state: player.state,
                    stamina: player.stamina,
                    max_stamina: player.max_stamina,
                    score: player.score,
                    round_wins: 0,
                    is_host: false,
                    is_eliminated: player.state == BMPlayerState::Eliminated,
                    rig_poses: None,
                };
                players.insert(*player_id, snapshot);
            }
        }

        let hazards = self.hazards.values().map(|h| HazardSnapshot {
            id: h.id,
            hazard_type: h.hazard_type.clone(),
            position: [h.position.x, h.position.y, h.position.z],
            rotation: [h.rotation.i, h.rotation.j, h.rotation.k, h.rotation.w],
            scale: [h.scale.x, h.scale.y, h.scale.z],
            active: h.active,
            params: h.params.clone(),
        }).collect();

        let ground_items = self.ground_items.values().map(|g| GroundItemSnapshot {
            id: g.id,
            item_type: g.item_type.clone(),
            position: self.rigid_body_set.get(g.body_handle)
                .map(|b| {
                    let p = b.translation();
                    [p.x, p.y, p.z]
                })
                .unwrap_or([0.0, 0.0, 0.0]),
            rotation: self.rigid_body_set.get(g.body_handle)
                .map(|b| {
                    let r = b.rotation();
                    [r.i, r.j, r.k, r.w]
                })
                .unwrap_or([0.0, 0.0, 0.0, 1.0]),
            held_by: g.held_by,
            state: g.state.clone(),
        }).collect();

        let ghosts = self.ghosts.values().map(|g| GhostSnapshot {
            id: g.id,
            player_id: g.player_id,
            position: [g.position.x, g.position.y, g.position.z],
            haunt_cooldown: g.haunt_cooldown,
        }).collect();

        SimSnapshot {
            tick: self.tick,
            phase: self.phase,
            round_number: self.round_number,
            round_time_remaining: self.round_timer.max(0.0),
            players,
            hazards,
            ground_items,
            ghosts,
        }
    }

    pub fn serialize(&self) -> SimResult<Vec<u8>> {
        bincode::serialize(&self.snapshot()).map_err(SimError::Serialization)
    }

    pub fn deserialize(data: &[u8]) -> SimResult<SimSnapshot> {
        bincode::deserialize(data).map_err(SimError::Serialization)
    }

    pub fn apply_chaos_card(&mut self, card: ChaosCardEffect) {
        self.active_chaos_card = Some(card.clone());
        self.chaos_card_timer = card.duration;

        match card.effect_type {
            ChaosEffectType::LowGravity => {
                self.gravity.y = -2.0;
            }
            ChaosEffectType::GiantPlushies => {
                for (_, target_player) in &self.players {
                    let body_handle = target_player.body_handle;
                    if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                        body_mut.set_translation(body_mut.translation() * 1.5, true);
                    }
                }
            }
            ChaosEffectType::IceFloor => {
                if let Some(floor_handle) = self.arena_floor_collider {
                    if let Some(collider) = self.collider_set.get_mut(floor_handle) {
                        collider.set_friction(0.01);
                    }
                }
            }
            ChaosEffectType::BombRain => {
                for _ in 0..5 {
                    let x = self.rng.gen_range(-5.0..5.0);
                    let z = self.rng.gen_range(-3.0..3.0);
                    self.spawn_ground_item(Uuid::new_v4(), "bomb".into(), Vector3::new(x, 10.0, z));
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
}

#[cfg(feature = "wasm")]
mod wasm_bindings {
    use super::*;
    use wasm_bindgen::prelude::*;
    use std::sync::Mutex;

    #[wasm_bindgen]
    pub struct WasmWorld {
        inner: Mutex<BMWorld>,
    }

    #[wasm_bindgen]
    impl WasmWorld {
        #[wasm_bindgen(constructor)]
        pub fn new(map_id: u8, max_rounds: u32, round_duration: f32, seed: u64) -> WasmWorld {
            console_error_panic_hook::set_once();
            let map = match map_id {
                0 => BMMapId::SteamingDimsumTable,
                1 => BMMapId::FloatingDuckyTub,
                _ => BMMapId::SteamingDimsumTable,
            };
            WasmWorld { inner: Mutex::new(BMWorld::new(map, max_rounds, round_duration, seed)) }
        }

        #[wasm_bindgen]
        pub fn add_player(&mut self, player_id: String, name: String, plushie_type: String, is_host: bool, x: f32, y: f32, z: f32) -> std::result::Result<(), JsValue> {
            let id = Uuid::parse_str(&player_id).map_err(|e| JsValue::from_str(&e.to_string()))?;
            let mut inner = self.inner.lock().unwrap();
            inner.add_player(id, name, plushie_type, is_host, Vector3::new(x, y, z))
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(())
        }

        #[wasm_bindgen]
        pub fn step(&mut self, inputs_json: String) -> std::result::Result<String, JsValue> {
            let mut inner = self.inner.lock().unwrap();
            let inputs: Vec<ClientInput> = serde_json::from_str(&inputs_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            inner.step(inputs)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let snapshot = inner.snapshot();
            let json = serde_json::to_string(&snapshot).map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(json)
        }

        #[wasm_bindgen]
        pub fn get_snapshot(&self) -> std::result::Result<String, JsValue> {
            let inner = self.inner.lock().unwrap();
            let snapshot = inner.snapshot();
            let json = serde_json::to_string(&snapshot).map_err(|e| JsValue::from_str(&e.to_string()))?;
            Ok(json)
        }

        #[wasm_bindgen]
        pub fn sim_version(&self) -> String {
            env!("CARGO_PKG_VERSION").to_string()
        }
    }
}