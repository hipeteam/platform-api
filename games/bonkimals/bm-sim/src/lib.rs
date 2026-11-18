use bm_protocol::*;
pub use nalgebra::{Point, Point3, UnitQuaternion, Vector3};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;
use uuid::Uuid;

pub mod ragdoll;
pub use ragdoll::*;

pub const FIXED_TIMESTEP: f32 = 1.0 / 60.0;
pub const ARENA_HALF_EXTENTS: Vector3<f32> = Vector3::new(6.0, 0.5, 4.0);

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
            include_str!("../../bm-realtime/maps/steaming_dimsum_table.json")
        }
        BMMapId::FloatingDuckyTub => {
            include_str!("../../bm-realtime/maps/floating_ducky_tub.json")
        }
        BMMapId::GummySpringBox => {
            include_str!("../../bm-realtime/maps/gummy_spring_box.json")
        }
        BMMapId::TetCandyTray => {
            include_str!("../../bm-realtime/maps/tet_candy_tray.json")
        }
        BMMapId::BobaMilkTeaFactory => {
            include_str!("../../bm-realtime/maps/boba_milk_tea_factory.json")
        }
        BMMapId::ToyTrainStation => {
            include_str!("../../bm-realtime/maps/toy_train_station.json")
        }
        BMMapId::VelvetValley => {
            include_str!("../../bm-realtime/maps/velvet_valley.json")
        }
        BMMapId::SweetCanyon => {
            include_str!("../../bm-realtime/maps/sweet_canyon.json")
        }
        BMMapId::MarshmallowMaze => {
            include_str!("../../bm-realtime/maps/marshmallow_maze.json")
        }
        BMMapId::GummyPlains => {
            include_str!("../../bm-realtime/maps/gummy_plains.json")
        }
        BMMapId::CottonPeaks => {
            include_str!("../../bm-realtime/maps/cotton_peaks.json")
        }
        BMMapId::BouncyArena => {
            include_str!("../../bm-realtime/maps/bouncy_arena.json")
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
            [-4.0, 1.0, -2.0],
            [4.0, 1.0, -2.0],
            [-4.0, 1.0, 2.0],
            [4.0, 1.0, 2.0],
        ],
    })
}
pub const JUMP_IMPULSE: f32 = 8.0;
pub const SLAP_IMPULSE: f32 = 13.5;
pub const SLAP_COOLDOWN: f32 = 0.5;
pub const GRAB_RANGE: f32 = 1.5;
pub const THROW_IMPULSE: f32 = 15.0;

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
    #[allow(dead_code)]
    physics_hooks: (),
    #[allow(dead_code)]
    event_handler: (),

    rigid_body_set: RigidBodySet,
    collider_set: ColliderSet,

    players: HashMap<Uuid, PlayerPhysics>,
    ground_items: HashMap<Uuid, GroundItemPhysics>,
    hazards: HashMap<Uuid, HazardPhysics>,
    ghosts: HashMap<Uuid, GhostPhysics>,

    arena_floor_collider: Option<ColliderHandle>,

    tick: u32,
    phase: BMPhase,
    round_number: u32,
    max_rounds: u32,
    win_target: u32,
    round_timer: f32,
    round_duration: f32,
    map_id: BMMapId,
    rng: ChaCha8Rng,
    chaos_cards: Vec<ChaosCardEffect>,
    active_chaos_card: Option<ChaosCardEffect>,
    chaos_card_timer: f32,
    next_chaos_card_timer: f32,
    item_spawn_timer: f32,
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

#[derive(Debug, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub rigid_body_set: RigidBodySet,
    pub collider_set: ColliderSet,
    pub impulse_joint_set: ImpulseJointSet,
    pub tick: u32,
    pub phase: BMPhase,
    pub round_number: u32,
    pub max_rounds: u32,
    pub win_target: u32,
    pub round_timer: f32,
    pub round_duration: f32,
    pub map_id: BMMapId,
    pub rng_seed: [u8; 32],
    pub chaos_card_timer: f32,
    pub next_chaos_card_timer: f32,
    pub item_spawn_timer: f32,
    pub gravity: Vector3<f32>,
}

impl BMWorld {
    #[allow(clippy::field_reassign_with_default)]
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
            tick: 0,
            phase: BMPhase::Lobby,
            round_number: 0,
            max_rounds,
            win_target: max_rounds,
            round_timer: 0.0,
            round_duration,
            map_id,
            rng: ChaCha8Rng::seed_from_u64(seed),
            chaos_cards: Self::default_chaos_cards(),
            active_chaos_card: None,
            chaos_card_timer: 0.0,
            next_chaos_card_timer: 25.0,
            item_spawn_timer: 5.0,
        };

        world.setup_arena();
        world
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
        let map_config = load_map_config(&self.map_id);
        let half = Vector3::new(
            map_config.arena.half_extents[0],
            map_config.arena.half_extents[1],
            map_config.arena.half_extents[2],
        );
        let floor_y = map_config.arena.floor_y;

        let floor_body = RigidBodyBuilder::fixed()
            .translation(Vector3::new(0.0, floor_y - half.y, 0.0))
            .build();
        let floor_handle = self.rigid_body_set.insert(floor_body);

        let floor_collider = ColliderBuilder::cuboid(half.x, half.y, half.z)
            .friction(map_config.arena.friction)
            .restitution(map_config.arena.restitution)
            .build();
        self.arena_floor_collider = Some(self.collider_set.insert_with_parent(
            floor_collider,
            floor_handle,
            &mut self.rigid_body_set,
        ));

        for h in &map_config.hazards {
            let pos = Vector3::new(h.position[0], h.position[1], h.position[2]);
            let body = RigidBodyBuilder::fixed().translation(pos).build();
            let handle = self.rigid_body_set.insert(body);
            let collider = ColliderBuilder::cuboid(0.5, 0.5, 0.5).sensor(true).build();
            let collider_handle =
                self.collider_set
                    .insert_with_parent(collider, handle, &mut self.rigid_body_set);

            let hazard_id = Uuid::new_v4();
            self.hazards.insert(
                hazard_id,
                HazardPhysics {
                    id: hazard_id,
                    hazard_type: h.hazard_type.clone(),
                    body_handle: Some(handle),
                    collider_handle: Some(collider_handle),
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

        let rig = RigBuilder::create(
            &mut self.rigid_body_set,
            &mut self.collider_set,
            &mut self.impulse_joint_set,
            position,
        );
        let body_handle = rig.torso;
        let collider_handle = self
            .collider_set
            .iter()
            .find(|(_, c)| c.parent() == Some(body_handle))
            .map(|(h, _)| h)
            .unwrap_or_default();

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
            ledge_grab_state: LedgeGrabState::None,
            ledge_contact_normal: None,
            ledge_contact_point: None,
            held_item: None,
            upright_correction: 0.0,
            original_scale: None,
            last_look_yaw: 0.0,
        };

        self.players.insert(player_id, player_physics);
        Ok(())
    }

    pub fn start_match(&mut self) -> SimResult<()> {
        if self.phase != BMPhase::Lobby {
            return Err(SimError::Physics("Match already started".into()));
        }
        if self.players.len() < 2 {
            return Err(SimError::Physics("Need at least 2 players to start".into()));
        }
        self.phase = BMPhase::Countdown;
        self.round_timer = 3.0;
        self.round_number = 1;
        Ok(())
    }

    /// Set how many round wins are required to take the match (First-to-N).
    ///
    /// A value of `0` is ignored. The match also ends once `max_rounds` rounds
    /// have been played, so the highest round-win count wins at the cap.
    pub fn set_win_target(&mut self, win_target: u32) {
        if win_target > 0 {
            self.win_target = win_target;
        }
    }

    pub fn win_target(&self) -> u32 {
        self.win_target
    }

    /// Restart the current match in place (Quick Rematch).
    ///
    /// Resets scores, round wins, items and positions, then re-enters the
    /// opening countdown. Players stay in the world.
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
        self.active_chaos_card = None;
        self.chaos_card_timer = 0.0;
        self.next_chaos_card_timer = 25.0;
        self.reset_round();
        self.phase = BMPhase::Countdown;
        self.round_timer = 3.0;
        self.round_number = 1;
        Ok(())
    }

    /// Compute final standings sorted by round wins, then score, then UUID.
    ///
    /// Deterministic: the UUID tiebreak keeps ordering stable across runs.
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
        if let Some(player) = self.players.remove(&player_id) {
            if let Some(joint_handle) = player.grab_joint {
                self.impulse_joint_set.remove(joint_handle, true);
            }
            if let Some((_, joint_handle)) = player.held_item {
                self.impulse_joint_set.remove(joint_handle, true);
            }
            self.rigid_body_set.remove(
                player.body_handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
        }
        Ok(())
    }

    pub fn process_input(&mut self, player_id: Uuid, input: &ClientInput) -> SimResult<()> {
        let body_handle = {
            let player = self
                .players
                .get(&player_id)
                .ok_or(SimError::PlayerNotFound(player_id))?;
            if player.stun_timer > 0.0
                || player.state == BMPlayerState::Eliminated
                || player.state == BMPlayerState::Ghost
            {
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

        if let Some(player) = self.players.get_mut(&player_id) {
            if input.look_yaw.is_finite() && input.look_yaw.abs() > 1e-4 {
                player.last_look_yaw = input.look_yaw;
            } else if move_dir.magnitude_squared() > 0.01 {
                player.last_look_yaw = move_dir.x.atan2(move_dir.z);
            }
        }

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
                input.flags.contains(BMInputFlags::SLAP) && player.last_slap_time <= 0.0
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
            self.do_haunt(player_id)?;
        }

        Ok(())
    }

    fn do_slap(&mut self, attacker_id: Uuid, attacker_body: RigidBodyHandle) -> SimResult<()> {
        let attacker_pos = self
            .rigid_body_set
            .get(attacker_body)
            .unwrap()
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
            let mut impulse = force_dir * slap_force;
            if has_hammer {
                impulse.y += 3.4;
            } else if is_flying_attack {
                impulse.y += 2.8;
            } else {
                impulse.y += 1.6;
            }
            if let Some(target_mut) = self.rigid_body_set.get_mut(target_body_handle) {
                target_mut.apply_impulse(impulse, true);
            }
            if let Some(target_player_mut) = self.players.get_mut(&target_id) {
                target_player_mut.state = if slap_force > 15.0 {
                    BMPlayerState::Ragdoll
                } else {
                    BMPlayerState::Tumbling
                };
                target_player_mut.stun_timer = 0.6;
                target_player_mut.upright_correction = 0.0;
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
                // Pick the closest body part (head, arms, or torso) for Party Animals style limb grab
                let candidates = [
                    target_player.rig.head,
                    target_player.rig.left_arm,
                    target_player.rig.right_arm,
                    target_player.body_handle,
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
                let target_pos = self
                    .rigid_body_set
                    .get(target_body_handle)
                    .unwrap()
                    .translation();
                let dir = (target_pos - thrower_pos).normalize();
                let impulse = dir * THROW_IMPULSE + Vector3::new(0.0, 5.0, 0.0);

                if let Some(target_body_mut) = self.rigid_body_set.get_mut(target_body_handle) {
                    target_body_mut.apply_impulse(impulse, true);
                    target_body_mut.apply_torque_impulse(
                        Vector3::new(
                            self.rng.gen_range(-5.0..5.0),
                            self.rng.gen_range(-5.0..5.0),
                            self.rng.gen_range(-5.0..5.0),
                        ),
                        true,
                    );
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

    fn try_pickup_item(
        &mut self,
        player_id: Uuid,
        player_body: RigidBodyHandle,
    ) -> SimResult<bool> {
        let player_pos = self.rigid_body_set.get(player_body).unwrap().translation();
        let pickup_range = 1.8;

        let mut closest_item: Option<(Uuid, RigidBodyHandle)> = None;
        let mut closest_dist = pickup_range;

        for (item_id, item) in &self.ground_items {
            if item.held_by.is_some() {
                continue;
            }
            if let Some(item_body) = self.rigid_body_set.get(item.body_handle) {
                let dist = (item_body.translation() - player_pos).magnitude();
                if dist < closest_dist {
                    closest_dist = dist;
                    closest_item = Some((*item_id, item.body_handle));
                }
            }
        }

        if let Some((item_id, item_body_handle)) = closest_item {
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

            if let Some(item) = self.ground_items.get_mut(&item_id) {
                item.held_by = None;
                item.hold_joint = None;
                item.state = "thrown".into();
                let item_body_handle = item.body_handle;

                let (player_pos, item_pos) = {
                    let p = self
                        .rigid_body_set
                        .get(player_body)
                        .map(|b| *b.translation());
                    let i = self
                        .rigid_body_set
                        .get(item_body_handle)
                        .map(|b| *b.translation());
                    (p, i)
                };

                if let (Some(player_pos), Some(item_pos)) = (player_pos, item_pos) {
                    let dir = if (item_pos - player_pos).magnitude() > 0.1 {
                        (item_pos - player_pos).normalize()
                    } else {
                        Vector3::new(0.0, 0.0, 1.0)
                    };
                    let impulse = dir * 20.0 + Vector3::new(0.0, 5.0, 0.0);
                    if let Some(item_body_mut) = self.rigid_body_set.get_mut(item_body_handle) {
                        item_body_mut.apply_impulse(impulse, true);
                        item_body_mut.apply_torque_impulse(
                            Vector3::new(
                                self.rng.gen_range(-3.0..3.0),
                                self.rng.gen_range(-3.0..3.0),
                                self.rng.gen_range(-3.0..3.0),
                            ),
                            true,
                        );
                    }
                }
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

    fn do_haunt(&mut self, player_id: Uuid) -> SimResult<()> {
        let ghost_pos = {
            let ghost = self.ghosts.values_mut().find(|g| g.player_id == player_id);
            if let Some(ghost) = ghost {
                if ghost.haunt_cooldown <= 0.0 {
                    ghost.haunt_cooldown = 5.0;
                    Some(ghost.position)
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(pos) = ghost_pos {
            let banana_id = Uuid::new_v4();
            let spawn_pos = pos + Vector3::new(0.0, 1.0, 0.0);
            self.spawn_ground_item(banana_id, "banana".into(), spawn_pos);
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

        let player_pos = *self.rigid_body_set.get(body_handle).unwrap().translation();

        let target_data: Vec<(Uuid, RigidBodyHandle, Vector3<f32>, f32)> = {
            let mut data = Vec::new();
            for (pid, target) in &self.players {
                if *pid == player_id {
                    continue;
                }
                let tb = target.body_handle;
                if let Some(t) = self.rigid_body_set.get(tb) {
                    let pos = *t.translation();
                    let dist = (pos - player_pos).magnitude();
                    data.push((*pid, tb, pos, dist));
                }
            }
            data
        };

        match plushie_type.as_str() {
            "bo" => {
                let radius = 3.0;
                let force = 20.0;
                for (pid, tb, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        let impulse = dir * force + Vector3::new(0.0, 5.0, 0.0);
                        if let Some(tb_mut) = self.rigid_body_set.get_mut(*tb) {
                            tb_mut.apply_impulse(impulse, true);
                        }
                        if let Some(t) = self.players.get_mut(pid) {
                            t.state = BMPlayerState::Tumbling;
                            t.stun_timer = 0.8;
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
                for (_pid, tb, tpos, dist) in &target_data {
                    if *dist < radius {
                        let dir = (*tpos - player_pos).normalize();
                        if let Some(tb_mut) = self.rigid_body_set.get_mut(*tb) {
                            tb_mut.apply_impulse(dir * force, true);
                        }
                    }
                }
            }
            "bep" => {
                let cone_range = 4.0;
                let stun_duration = 1.5;
                // look_yaw from input, set in process_input
                let look_dir = Vector3::new(look_yaw.sin(), 0.0, look_yaw.cos());
                for (pid, _tb, tpos, dist) in &target_data {
                    if *dist < cone_range && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if dir.dot(&look_dir) > 0.5 {
                            if let Some(t) = self.players.get_mut(pid) {
                                t.state = BMPlayerState::Stunned;
                                t.stun_timer = stun_duration;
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
                    let dir = (player_pos - item_pos).normalize();
                    if let Some(ib_mut) = self.rigid_body_set.get_mut(item_body) {
                        ib_mut.apply_impulse(dir * 15.0, true);
                    }
                    if let Some(item) = self.ground_items.get_mut(&item_id) {
                        item.state = "fetched".into();
                    }
                }
            }
            "bong" => {
                let grab_range = 3.5;
                let pull_force = 12.0;
                let mut closest: Option<(Uuid, RigidBodyHandle, Vector3<f32>, f32)> = None;
                let mut closest_dist = grab_range;
                for (pid, tb, tpos, dist) in &target_data {
                    if *dist < closest_dist {
                        closest_dist = *dist;
                        closest = Some((*pid, *tb, *tpos, *dist));
                    }
                }
                if let Some((_target_id, target_body, target_pos, _dist)) = closest {
                    let dir = (player_pos - target_pos).normalize();
                    if let Some(tb_mut) = self.rigid_body_set.get_mut(target_body) {
                        tb_mut.apply_impulse(dir * pull_force, true);
                    }
                }
            }
            "hatde" => {
                for i in 0..3 {
                    let angle = i as f32 * 2.0 * std::f32::consts::PI / 3.0;
                    let x = player_pos.x + angle.cos() * 1.5;
                    let z = player_pos.z + angle.sin() * 1.5;
                    let feather_id = Uuid::new_v4();
                    self.spawn_ground_item(
                        feather_id,
                        "giant_candy".into(),
                        Vector3::new(x, player_pos.y + 1.0, z),
                    );
                }
                let radius = 3.0;
                let force = 10.0;
                for (_pid, tb, tpos, dist) in &target_data {
                    if *dist < radius && *dist > 0.1 {
                        let dir = (*tpos - player_pos) / *dist;
                        if let Some(tb_mut) = self.rigid_body_set.get_mut(*tb) {
                            tb_mut.apply_impulse(dir * force, true);
                        }
                    }
                }
            }
            "bu" => {
                let radius = 3.5;
                let force = 25.0;
                for (pid, tb, tpos, dist) in &target_data {
                    if *dist < radius {
                        let dir = (*tpos - player_pos).normalize();
                        let impulse = dir * force + Vector3::new(0.0, 10.0, 0.0);
                        if let Some(tb_mut) = self.rigid_body_set.get_mut(*tb) {
                            tb_mut.apply_impulse(impulse, true);
                        }
                        if let Some(t) = self.players.get_mut(pid) {
                            t.state = BMPlayerState::Ragdoll;
                            t.stun_timer = 1.0;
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

        let collider = collider.friction(0.4).restitution(0.6).density(0.5).build();
        let collider_handle =
            self.collider_set
                .insert_with_parent(collider, body_handle, &mut self.rigid_body_set);

        self.ground_items.insert(
            item_id,
            GroundItemPhysics {
                id: item_id,
                item_type,
                body_handle,
                collider_handle,
                held_by: None,
                hold_joint: None,
                state: "spawned".into(),
            },
        );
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
        let item_id = Uuid::new_v4();
        self.spawn_ground_item(item_id, item_type, Vector3::new(x, 8.0, z));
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
                if player.stun_timer <= 0.0 && player.state == BMPlayerState::Stunned {
                    player.state = BMPlayerState::Recovering;
                    player.recovery_timer = 0.5;
                }
                if player.stun_timer <= 0.0 && player.state == BMPlayerState::Tumbling {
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
                player.stun_timer = 0.0;
                player.state = BMPlayerState::Recovering;
                player.recovery_timer = 0.3;
                player.mash_accumulator = 0.0;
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
                self.restore_after_chaos_card();
            }
        }

        if self.phase == BMPhase::Scramble && self.active_chaos_card.is_none() {
            self.next_chaos_card_timer -= FIXED_TIMESTEP;
            if self.next_chaos_card_timer <= 0.0 {
                self.next_chaos_card_timer = 25.0 + self.rng.gen_range(0.0..10.0);
                let idx = self.rng.gen_range(0..self.chaos_cards.len());
                let card = self.chaos_cards[idx].clone();
                self.apply_chaos_card(card);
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
                | BMPlayerState::Throwing => 0.8,
                BMPlayerState::Recovering => {
                    (1.0_f32 - player.recovery_timer / 0.5_f32).clamp(0.0, 1.0)
                }
                BMPlayerState::Tumbling | BMPlayerState::Stunned | BMPlayerState::Ragdoll => 0.0,
                BMPlayerState::LedgeHanging | BMPlayerState::LedgeClimbing => 0.3,
                _ => 0.0,
            };

            let lerp_speed = if target_correction < player.upright_correction {
                0.3
            } else {
                0.15
            };
            player.upright_correction = (player.upright_correction
                + (target_correction - player.upright_correction) * lerp_speed)
                .clamp(0.0, 1.0);

            if player.state == BMPlayerState::Ragdoll && player.upright_correction > 0.5 {
                player.state = BMPlayerState::Recovering;
                player.recovery_timer = 0.5;
            }
        }

        let pd_players: Vec<(RigidBodyHandle, f32, bool)> = self
            .players
            .values()
            .filter(|p| p.upright_correction > 0.1)
            .map(|p| (p.body_handle, p.upright_correction, p.is_grounded))
            .collect();
        for (handle, upright, grounded) in pd_players {
            RigBuilder::apply_pd_upright(
                handle,
                &mut self.rigid_body_set,
                upright,
                grounded,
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
                    let ray_pos = Point::from(
                        pos + Vector3::new(0.0, PLAYER_CAPSULE_HALF_HEIGHT + 0.05, 0.0),
                    );
                    let ray_dir = Vector3::new(0.0, -1.0, 0.0);
                    let ray = Ray::new(ray_pos, ray_dir);

                    player.is_grounded = self
                        .query_pipeline
                        .cast_ray(
                            &self.rigid_body_set,
                            &self.collider_set,
                            &ray,
                            0.15,
                            true,
                            QueryFilter::default().exclude_rigid_body(body_handle),
                        )
                        .is_some();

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
                            let target_pos = contact_point + Vector3::new(0.0, 1.5, 0.0);
                            if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                                let current_pos = body_mut.translation();
                                let delta = target_pos - current_pos;
                                let pull = delta * 5.0 - body_mut.linvel() * 2.0;
                                body_mut.apply_impulse(pull * FIXED_TIMESTEP, true);
                                body_mut.set_linvel(Vector3::new(0.0, 0.0, 0.0), true);
                            }
                            player.ledge_grab_state = LedgeGrabState::Hang;
                        }
                    }
                    LedgeGrabState::Hang => {
                        let body_handle = player.body_handle;
                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            body_mut.set_linvel(Vector3::new(0.0, 0.0, 0.0), true);
                        }
                        if let Some(player_mut) = self.players.get_mut(&player_id) {
                            if player_mut.mash_accumulator > 5.0 {
                                player_mut.ledge_grab_state = LedgeGrabState::Fall;
                            } else if player_mut.stun_timer > 0.0 {
                                player_mut.ledge_grab_state = LedgeGrabState::Climb;
                            }
                        }
                    }
                    LedgeGrabState::Climb => {
                        let body_handle = player.body_handle;
                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            let pos = body_mut.translation();
                            let pos_y = pos.y;
                            let climb_dir = Vector3::new(0.0, 2.0, 1.0);
                            let impulse = climb_dir * FIXED_TIMESTEP * 3.0;
                            body_mut.apply_impulse(impulse, true);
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
                        if hazard.timer
                            >= hazard.params["steam_interval"].as_f64().unwrap_or(3.0) as f32
                        {
                            hazard.timer = 0.0;
                            let force =
                                hazard.params["steam_force"].as_f64().unwrap_or(15.0) as f32;
                            let radius = hazard.params["radius"].as_f64().unwrap_or(2.0) as f32;

                            let player_ids: Vec<Uuid> = self.players.keys().cloned().collect();
                            for player_id in player_ids {
                                if let Some(target_player) = self.players.get(&player_id) {
                                    let target_body_handle = target_player.body_handle;
                                    if let Some(target_body) =
                                        self.rigid_body_set.get(target_body_handle)
                                    {
                                        let dist = (target_body.translation() - hazard.position)
                                            .magnitude();
                                        if dist < radius && dist > 0.1 {
                                            let dir = (target_body.translation() - hazard.position)
                                                .normalize();
                                            let impulse =
                                                dir * force + Vector3::new(0.0, force * 0.5, 0.0);
                                            if let Some(target_body_mut) =
                                                self.rigid_body_set.get_mut(target_body_handle)
                                            {
                                                target_body_mut.apply_impulse(impulse, true);
                                            }
                                            if let Some(player_mut) =
                                                self.players.get_mut(&player_id)
                                            {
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
                                body_mut
                                    .set_translation(Vector3::new(x, hazard.position.y, z), true);
                            }
                            hazard.position.x = x;
                            hazard.position.z = z;
                        }
                    }
                    "tilt_platform" => {
                        let angle = hazard.params["tilt_angle"].as_f64().unwrap_or(0.26) as f32;
                        let period = hazard.params["tilt_period"].as_f64().unwrap_or(3.0) as f32;
                        let tilt_x =
                            (hazard.timer * 2.0 * std::f32::consts::PI / period).sin() * angle;
                        let tilt_z = (hazard.timer * 2.0 * std::f32::consts::PI / period * 0.7)
                            .cos()
                            * angle;

                        if let Some(floor_handle) = self.arena_floor_collider {
                            if let Some(collider) = self.collider_set.get_mut(floor_handle) {
                                let rotation =
                                    UnitQuaternion::from_euler_angles(tilt_x, 0.0, tilt_z);
                                collider.set_rotation(rotation);
                                hazard.rotation = rotation;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.update_ground_item_hazards();
    }

    fn update_ground_item_hazards(&mut self) {
        let mut to_consume: Vec<(Uuid, String, Vector3<f32>)> = Vec::new();
        for (item_id, item) in &self.ground_items {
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
                            to_consume.push((*item_id, "banana".into(), item_pos));
                            break;
                        }
                    }
                }
            } else if is_thrown && (item.item_type == "bomb" || item.item_type == "water_balloon") {
                let mut hit = item_pos.y <= 0.45;
                if !hit {
                    for player in self.players.values() {
                        if player.state == BMPlayerState::Eliminated {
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
                    to_consume.push((*item_id, item.item_type.clone(), item_pos));
                }
            }
        }

        for (item_id, kind, origin) in to_consume {
            if let Some(item) = self.ground_items.remove(&item_id) {
                self.rigid_body_set.remove(
                    item.body_handle,
                    &mut self.island_manager,
                    &mut self.collider_set,
                    &mut self.impulse_joint_set,
                    &mut self.multibody_joint_set,
                    true,
                );
            }
            let (radius, force, stun) = match kind.as_str() {
                "bomb" => (3.2, 18.0, 0.9),
                "water_balloon" => (2.4, 12.0, 0.55),
                _ => (0.9, 6.5, 0.75), // banana slip
            };
            let mut affected = Vec::new();
            for (pid, player) in &self.players {
                if player.state == BMPlayerState::Eliminated || player.state == BMPlayerState::Ghost
                {
                    continue;
                }
                if let Some(pb) = self.rigid_body_set.get(player.body_handle) {
                    // These items live on the arena floor while the torso rides
                    // ~1.1 m above it, so the blast radius must be measured on
                    // the horizontal plane (matching the banana slip trigger).
                    let delta = *pb.translation() - origin;
                    let horiz = Vector3::new(delta.x, 0.0, delta.z);
                    let dist = horiz.magnitude();
                    if dist < radius {
                        let dir = if dist > 0.05 {
                            horiz / dist
                        } else {
                            Vector3::new(0.0, 1.0, 0.0)
                        };
                        affected.push((*pid, player.body_handle, dir));
                    }
                }
            }
            for (pid, body_h, dir) in affected {
                if let Some(pb_mut) = self.rigid_body_set.get_mut(body_h) {
                    pb_mut.apply_impulse(dir * force + Vector3::new(0.0, 3.5, 0.0), true);
                }
                if let Some(p_mut) = self.players.get_mut(&pid) {
                    p_mut.state = BMPlayerState::Ragdoll;
                    p_mut.stun_timer = stun;
                    p_mut.upright_correction = 0.0;
                }
            }
        }
    }

    fn check_eliminations(&mut self) {
        let mut eliminated = Vec::new();

        for (player_id, target_player) in &self.players {
            if target_player.state == BMPlayerState::Eliminated {
                continue;
            }
            let body_handle = target_player.body_handle;
            if let Some(body) = self.rigid_body_set.get(body_handle) {
                let pos = body.translation();
                if pos.y < -10.0 || pos.magnitude() > 30.0 {
                    eliminated.push(*player_id);
                }
            }
        }

        let mut joints_to_remove: Vec<ImpulseJointHandle> = Vec::new();
        for player_id in &eliminated {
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

                let ghost = GhostPhysics {
                    id: Uuid::new_v4(),
                    player_id: *player_id,
                    position: Vector3::new(0.0, 5.0, 0.0),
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
                    self.phase = BMPhase::Scramble;
                    self.round_timer = self.round_duration;
                }
            }
            BMPhase::Scramble => {
                let alive_count = self
                    .players
                    .values()
                    .filter(|p| p.state != BMPlayerState::Eliminated)
                    .count();
                if alive_count <= 1 || self.round_timer <= 0.0 {
                    let winner_id = if alive_count == 1 {
                        self.players
                            .iter()
                            .find(|(_, p)| p.state != BMPlayerState::Eliminated)
                            .map(|(id, _)| *id)
                    } else {
                        self.players
                            .iter()
                            .filter(|(_, p)| p.state != BMPlayerState::Eliminated)
                            .max_by_key(|(_, p)| p.score)
                            .map(|(id, _)| *id)
                    };
                    if let Some(winner_id) = winner_id {
                        if let Some(winner) = self.players.get_mut(&winner_id) {
                            winner.round_wins += 1;
                            winner.score += 100;
                        }
                    }
                    self.phase = BMPhase::RoundEnd;
                    self.round_timer = 3.0;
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
                    let exhausted_rounds = self.round_number >= self.max_rounds;
                    if reached_target || exhausted_rounds {
                        self.phase = BMPhase::MatchEnd;
                        self.round_timer = 0.0;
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

        let mut joints_to_remove: Vec<ImpulseJointHandle> = Vec::new();
        let player_ids: Vec<Uuid> = self.players.keys().cloned().collect();
        for player_id in &player_ids {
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
                player.ledge_grab_state = LedgeGrabState::None;

                let body_handle = player.body_handle;
                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                    body_mut.set_translation(spawn_pos, true);
                    body_mut.set_linvel(Vector3::zeros(), true);
                    body_mut.set_angvel(Vector3::zeros(), true);
                }
            }
        }

        let item_ids: Vec<Uuid> = self.ground_items.keys().cloned().collect();
        let mut items_to_remove: Vec<(
            RigidBodyHandle,
            ColliderHandle,
            Option<ImpulseJointHandle>,
        )> = Vec::new();
        for item_id in item_ids {
            if let Some(item) = self.ground_items.remove(&item_id) {
                if let Some(joint_handle) = item.hold_joint {
                    joints_to_remove.push(joint_handle);
                }
                items_to_remove.push((item.body_handle, item.collider_handle, item.hold_joint));
            }
        }

        for joint_handle in joints_to_remove {
            self.impulse_joint_set.remove(joint_handle, true);
        }

        for (body_handle, collider_handle, _) in items_to_remove {
            self.rigid_body_set.remove(
                body_handle,
                &mut self.island_manager,
                &mut self.collider_set,
                &mut self.impulse_joint_set,
                &mut self.multibody_joint_set,
                true,
            );
            self.collider_set.remove(
                collider_handle,
                &mut self.island_manager,
                &mut self.rigid_body_set,
                true,
            );
        }

        self.ghosts.clear();
        self.item_spawn_timer = 5.0;
    }

    fn get_spawn_position(&mut self) -> Vector3<f32> {
        let map_config = load_map_config(&self.map_id);
        if map_config.spawn_points.is_empty() {
            return Vector3::new(0.0, 1.0, 0.0);
        }
        let idx = self.rng.gen_range(0..map_config.spawn_points.len());
        let sp = map_config.spawn_points[idx];
        Vector3::new(sp[0], sp[1], sp[2])
    }

    pub fn teleport_player(&mut self, player_id: Uuid, pos: Vector3<f32>) -> SimResult<()> {
        let player = self
            .players
            .get(&player_id)
            .ok_or(SimError::PlayerNotFound(player_id))?;
        let body_handle = player.body_handle;
        if let Some(body) = self.rigid_body_set.get_mut(body_handle) {
            body.set_translation(pos, true);
            body.set_linvel(Vector3::zeros(), true);
        }
        Ok(())
    }

    /// Read-only introspection (tests & diagnostics): the body-part label the
    /// given player is currently latching onto through a grab joint.
    ///
    /// Returns `Some("head" | "left_arm" | "right_arm" | "torso")` while a grab
    /// is active, or `None` when the player is not grabbing. `try_grab` always
    /// attaches to the nearest of those four parts, so this reports which one
    /// won the nearest-part selection.
    pub fn grab_part_label(&self, player_id: Uuid) -> Option<&'static str> {
        let player = self.players.get(&player_id)?;
        let joint = self.impulse_joint_set.get(player.grab_joint?)?;
        let target_id = player.grab_target?;
        let target = self.players.get(&target_id)?;
        let grabbed_body = joint.body2;
        let rig = &target.rig;
        if grabbed_body == rig.head {
            Some("head")
        } else if grabbed_body == rig.left_arm {
            Some("left_arm")
        } else if grabbed_body == rig.right_arm {
            Some("right_arm")
        } else if grabbed_body == rig.torso {
            Some("torso")
        } else {
            None
        }
    }

    pub fn snapshot(&self) -> SimSnapshot {
        let mut players = HashMap::new();

        for (player_id, player) in &self.players {
            let body_handle = player.body_handle;
            if let Some(body) = self.rigid_body_set.get(body_handle) {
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
            tick: self.tick,
            phase: self.phase,
            round_number: self.round_number,
            max_rounds: self.max_rounds,
            win_target: self.win_target,
            round_timer: self.round_timer,
            round_duration: self.round_duration,
            map_id: self.map_id,
            rng_seed: self.rng.get_seed(),
            chaos_card_timer: self.chaos_card_timer,
            next_chaos_card_timer: self.next_chaos_card_timer,
            item_spawn_timer: self.item_spawn_timer,
            gravity: self.gravity,
        };
        bincode::serialize(&snap).map_err(SimError::Serialization)
    }

    pub fn restore_world(world_data: &[u8]) -> SimResult<Self> {
        let snap: WorldSnapshot =
            bincode::deserialize(world_data).map_err(SimError::Serialization)?;
        let rng = ChaCha8Rng::from_seed(snap.rng_seed);
        Ok(Self {
            physics_pipeline: PhysicsPipeline::new(),
            gravity: snap.gravity,
            integration_parameters: IntegrationParameters::default(),
            island_manager: IslandManager::new(),
            broad_phase: DefaultBroadPhase::new(),
            narrow_phase: NarrowPhase::new(),
            impulse_joint_set: snap.impulse_joint_set,
            multibody_joint_set: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
            query_pipeline: QueryPipeline::new(),
            physics_hooks: (),
            event_handler: (),
            rigid_body_set: snap.rigid_body_set,
            collider_set: snap.collider_set,
            players: HashMap::new(),
            ground_items: HashMap::new(),
            hazards: HashMap::new(),
            ghosts: HashMap::new(),
            arena_floor_collider: None,
            tick: snap.tick,
            phase: snap.phase,
            round_number: snap.round_number,
            max_rounds: snap.max_rounds,
            win_target: snap.win_target,
            round_timer: snap.round_timer,
            round_duration: snap.round_duration,
            map_id: snap.map_id,
            rng,
            chaos_cards: Vec::new(),
            active_chaos_card: None,
            chaos_card_timer: snap.chaos_card_timer,
            next_chaos_card_timer: snap.next_chaos_card_timer,
            item_spawn_timer: snap.item_spawn_timer,
        })
    }

    pub fn apply_chaos_card(&mut self, card: ChaosCardEffect) {
        self.active_chaos_card = Some(card.clone());
        self.chaos_card_timer = card.duration;

        match card.effect_type {
            ChaosEffectType::LowGravity => {
                self.gravity.y = -2.0;
            }
            ChaosEffectType::GiantPlushies => {
                let player_ids: Vec<uuid::Uuid> = self.players.keys().cloned().collect();
                for pid in player_ids {
                    if let Some(player) = self.players.get_mut(&pid) {
                        if player.original_scale.is_none() {
                            player.original_scale = Some(1.0);
                        }
                        let body_handle = player.body_handle;
                        if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                            let pos = *body_mut.translation();
                            body_mut.set_translation(pos * 1.5, true);
                        }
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

    fn restore_after_chaos_card(&mut self) {
        if let Some(card) = self.active_chaos_card.take() {
            match card.effect_type {
                ChaosEffectType::LowGravity => {
                    self.gravity.y = -9.81;
                }
                ChaosEffectType::IceFloor => {
                    if let Some(floor_handle) = self.arena_floor_collider {
                        if let Some(collider) = self.collider_set.get_mut(floor_handle) {
                            collider.set_friction(0.6);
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
                    let player_ids: Vec<uuid::Uuid> = self.players.keys().cloned().collect();
                    for pid in player_ids {
                        if let Some(player) = self.players.get_mut(&pid) {
                            if player.original_scale.take().is_some() {
                                let body_handle = player.body_handle;
                                if let Some(body_mut) = self.rigid_body_set.get_mut(body_handle) {
                                    let pos = *body_mut.translation();
                                    // scale back to 1/1.5 ≈ 0.667
                                    body_mut.set_translation(pos / 1.5, true);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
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
        pub fn sim_version(&self) -> String {
            env!("CARGO_PKG_VERSION").to_string()
        }
    }
}
