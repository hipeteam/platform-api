use crate::pose_library::{sample_pose_targets, ClipId};
use bm_protocol::{BMPlayerState, RIG_BONE_COUNT};
use nalgebra::{Point3, Vector3};
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PLAYER_CAPSULE_RADIUS: f32 = 0.5;
pub const PLAYER_CAPSULE_HALF_HEIGHT: f32 = 1.0;
pub const MAX_STAMINA: f32 = 100.0;
pub const STAMINA_REGEN_RATE: f32 = 15.0;
pub const STAMINA_DASH_COST: f32 = 30.0;
pub const STAMINA_KICK_COST: f32 = 10.0;
pub const STAMINA_HEADBUTT_COST: f32 = 15.0;
pub const STAMINA_CHARGED_PUNCH_COST: f32 = 20.0;
pub const STAMINA_DROPKICK_COST: f32 = 25.0;
pub const STAMINA_ROLL_COST: f32 = 15.0;
pub const STAMINA_BLOCK_DRAIN_PER_SEC: f32 = 18.0;
pub const KO_WAKEUP_DIZZY: f32 = 40.0;
pub const KO_WAKEUP_INVULN_SECS: f32 = 1.5;
pub const ROLL_IFRAME_SECS: f32 = 0.3;
pub const ROLL_COOLDOWN_SECS: f32 = 0.8;
pub const ROLL_SPEED: f32 = 13.0;
pub const MOVE_SPEED: f32 = 6.0;
pub const DASH_SPEED: f32 = 18.0;
pub const JUMP_IMPULSE: f32 = 8.0;
pub const SLAP_IMPULSE: f32 = 12.0;
pub const SLAP_COOLDOWN: f32 = 0.5;
pub const GRAB_RANGE: f32 = 1.5;
pub const THROW_IMPULSE: f32 = 15.0;
pub const RECOVERY_DURATION_SECS: f32 = 0.8;
pub const ELBOW_KNEE_MAX_RAD: f32 = 2.44; // ~140 degrees

pub const ARENA_GROUP: Group = Group::GROUP_1;
pub const ITEM_GROUP: Group = Group::GROUP_2;

pub fn arena_collision_groups() -> InteractionGroups {
    InteractionGroups::new(ARENA_GROUP, Group::ALL)
}

pub fn item_collision_groups() -> InteractionGroups {
    InteractionGroups::new(ITEM_GROUP, Group::ALL)
}

pub fn player_collision_groups(slot: u32) -> InteractionGroups {
    let bit = 1u32 << (2 + (slot % 30));
    let self_group = Group::from_bits_retain(bit);
    InteractionGroups::new(self_group, Group::ALL & !self_group)
}

/// Canonical 12 bone indices (`0..=11`) matching `bm_protocol::RIG_BONE_NAMES`.
pub mod bone_idx {
    pub const PELVIS: usize = 0;
    pub const SPINE: usize = 1;
    pub const CHEST: usize = 2;
    pub const HEAD: usize = 3;
    pub const UPPER_ARM_L: usize = 4;
    pub const FOREARM_L: usize = 5;
    pub const UPPER_ARM_R: usize = 6;
    pub const FOREARM_R: usize = 7;
    pub const THIGH_L: usize = 8;
    pub const SHIN_L: usize = 9;
    pub const THIGH_R: usize = 10;
    pub const SHIN_R: usize = 11;
}

/// Joint array indices (`0..=10`) inside `RigHandles::joints`.
pub mod joint_idx {
    pub const SPINE: usize = 0;
    pub const CHEST: usize = 1;
    pub const HEAD: usize = 2;
    pub const SHOULDER_L: usize = 3;
    pub const ELBOW_L: usize = 4;
    pub const SHOULDER_R: usize = 5;
    pub const ELBOW_R: usize = 6;
    pub const HIP_L: usize = 7;
    pub const KNEE_L: usize = 8;
    pub const HIP_R: usize = 9;
    pub const KNEE_R: usize = 10;
}

/// Canonical unscaled offsets of each of the 12 rig bodies relative to `pelvis`.
pub const REST_OFFSETS: [Vector3<f32>; RIG_BONE_COUNT] = [
    Vector3::new(0.0, 0.0, 0.0),     // 0: pelvis
    Vector3::new(0.0, 0.28, 0.0),    // 1: spine
    Vector3::new(0.0, 0.54, 0.0),    // 2: chest
    Vector3::new(0.0, 0.96, 0.0),    // 3: head
    Vector3::new(-0.44, 0.52, 0.0),  // 4: upper_arm_l
    Vector3::new(-0.74, 0.52, 0.0),  // 5: forearm_l
    Vector3::new(0.44, 0.52, 0.0),   // 6: upper_arm_r
    Vector3::new(0.74, 0.52, 0.0),   // 7: forearm_r
    Vector3::new(-0.16, -0.32, 0.0), // 8: thigh_l
    Vector3::new(-0.16, -0.66, 0.0), // 9: shin_l
    Vector3::new(0.16, -0.32, 0.0),  // 10: thigh_r
    Vector3::new(0.16, -0.66, 0.0),  // 11: shin_r
];

const JOINT_ANCHORS: [([f32; 3], [f32; 3]); 11] = [
    ([0.0, 0.16, 0.0], [0.0, -0.12, 0.0]),   // 0: pelvis -> spine
    ([0.0, 0.12, 0.0], [0.0, -0.14, 0.0]),   // 1: spine -> chest
    ([0.0, 0.20, 0.0], [0.0, -0.22, 0.0]),   // 2: chest -> head
    ([-0.26, 0.0, 0.0], [0.18, 0.0, 0.0]),   // 3: chest -> upper_arm_l
    ([-0.16, 0.0, 0.0], [0.14, 0.0, 0.0]),   // 4: upper_arm_l -> forearm_l
    ([0.26, 0.0, 0.0], [-0.18, 0.0, 0.0]),   // 5: chest -> upper_arm_r
    ([0.16, 0.0, 0.0], [-0.14, 0.0, 0.0]),   // 6: upper_arm_r -> forearm_r
    ([-0.16, -0.14, 0.0], [0.0, 0.18, 0.0]), // 7: pelvis -> thigh_l
    ([0.0, -0.18, 0.0], [0.0, 0.16, 0.0]),   // 8: thigh_l -> shin_l
    ([0.16, -0.14, 0.0], [0.0, 0.18, 0.0]),  // 9: pelvis -> thigh_r
    ([0.0, -0.18, 0.0], [0.0, 0.16, 0.0]),   // 10: thigh_r -> shin_r
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgeGrabState {
    None,
    Reach,
    Hang,
    Climb,
    Fall,
}

/// Handles for a 12-body articulated ragdoll rig in canonical index order `0..=11`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigHandles {
    pub bones: [RigidBodyHandle; RIG_BONE_COUNT],
    pub colliders: [ColliderHandle; RIG_BONE_COUNT],
    pub torso: RigidBodyHandle,
    pub pelvis: RigidBodyHandle,
    pub spine: RigidBodyHandle,
    pub chest: RigidBodyHandle,
    pub head: RigidBodyHandle,
    pub upper_arm_l: RigidBodyHandle,
    pub forearm_l: RigidBodyHandle,
    pub upper_arm_r: RigidBodyHandle,
    pub forearm_r: RigidBodyHandle,
    pub thigh_l: RigidBodyHandle,
    pub shin_l: RigidBodyHandle,
    pub thigh_r: RigidBodyHandle,
    pub shin_r: RigidBodyHandle,
    pub joints: Vec<ImpulseJointHandle>,
    pub player_group_slot: u32,
}

impl RigHandles {
    pub fn owns_collider(&self, handle: ColliderHandle) -> bool {
        self.colliders.contains(&handle)
    }

    pub fn owns_body(&self, handle: RigidBodyHandle) -> bool {
        self.bones.contains(&handle)
    }

    /// Translate all 12 rigid bodies cohesively to `target_pelvis_pos` and zero velocities.
    pub fn translate_cohesively(
        &self,
        rigid_body_set: &mut RigidBodySet,
        target_pelvis_pos: Vector3<f32>,
        reset_orientation: bool,
        scale: f32,
    ) {
        let current_pelvis_pos = rigid_body_set
            .get(self.pelvis)
            .map(|b| *b.translation())
            .unwrap_or(target_pelvis_pos);

        for (idx, &handle) in self.bones.iter().enumerate() {
            if let Some(body) = rigid_body_set.get_mut(handle) {
                if reset_orientation {
                    let pos = target_pelvis_pos + REST_OFFSETS[idx] * scale;
                    body.set_position(Isometry::translation(pos.x, pos.y, pos.z), true);
                } else {
                    let rel = *body.translation() - current_pelvis_pos;
                    body.set_translation(target_pelvis_pos + rel, true);
                }
                body.set_linvel(Vector3::zeros(), true);
                body.set_angvel(Vector3::zeros(), true);
            }
        }
    }

    /// Apply uniform linear and angular velocity across all 12 bodies (used by WASM reconciliation).
    pub fn set_all_velocities(
        &self,
        rigid_body_set: &mut RigidBodySet,
        linvel: Vector3<f32>,
        angvel: Vector3<f32>,
    ) {
        for &handle in &self.bones {
            if let Some(body) = rigid_body_set.get_mut(handle) {
                body.set_linvel(linvel, true);
                body.set_angvel(angvel, true);
            }
        }
    }

    /// Toggle collision groups for all 12 colliders (e.g., disabled while ghost/eliminated).
    pub fn set_collision_enabled(&self, collider_set: &mut ColliderSet, enabled: bool) {
        let groups = if enabled {
            player_collision_groups(self.player_group_slot)
        } else {
            InteractionGroups::none()
        };
        for &ch in &self.colliders {
            if let Some(col) = collider_set.get_mut(ch) {
                col.set_collision_groups(groups);
            }
        }
    }

    /// Scale collider shapes, joint anchors, and relative body offsets cleanly in place.
    pub fn scale_rig(
        &self,
        rigid_body_set: &mut RigidBodySet,
        collider_set: &mut ColliderSet,
        impulse_joint_set: &mut ImpulseJointSet,
        old_scale: f32,
        new_scale: f32,
    ) {
        let mut pelvis_pos = rigid_body_set
            .get(self.pelvis)
            .map(|b| *b.translation())
            .unwrap_or_else(Vector3::zeros);

        // Lift pelvis slightly when growing so scaled legs do not penetrate the floor.
        if new_scale > old_scale {
            pelvis_pos.y += (new_scale - old_scale) * 0.9;
        }

        for (idx, &ch) in self.colliders.iter().enumerate() {
            if let Some(col) = collider_set.get_mut(ch) {
                col.set_shape(base_shape_for_bone(idx, new_scale));
            }
        }

        for (idx, &jh) in self.joints.iter().enumerate() {
            if let Some((a1, a2)) = JOINT_ANCHORS.get(idx) {
                if let Some(joint) = impulse_joint_set.get_mut(jh) {
                    joint.data.set_local_anchor1(Point3::new(
                        a1[0] * new_scale,
                        a1[1] * new_scale,
                        a1[2] * new_scale,
                    ));
                    joint.data.set_local_anchor2(Point3::new(
                        a2[0] * new_scale,
                        a2[1] * new_scale,
                        a2[2] * new_scale,
                    ));
                }
            }
        }

        for (idx, &bh) in self.bones.iter().enumerate() {
            if let Some(body) = rigid_body_set.get_mut(bh) {
                if idx == bone_idx::PELVIS {
                    body.set_translation(pelvis_pos, true);
                } else {
                    body.set_translation(pelvis_pos + REST_OFFSETS[idx] * new_scale, true);
                }
            }
        }
    }
}

fn base_shape_for_bone(idx: usize, scale: f32) -> SharedShape {
    match idx {
        bone_idx::PELVIS => SharedShape::capsule_y(0.12 * scale, 0.22 * scale),
        bone_idx::SPINE => SharedShape::capsule_y(0.08 * scale, 0.20 * scale),
        bone_idx::CHEST => SharedShape::capsule_y(0.12 * scale, 0.24 * scale),
        bone_idx::HEAD => SharedShape::ball(0.28 * scale),
        bone_idx::UPPER_ARM_L | bone_idx::UPPER_ARM_R => {
            SharedShape::capsule_x(0.10 * scale, 0.09 * scale)
        }
        bone_idx::FOREARM_L | bone_idx::FOREARM_R => {
            SharedShape::capsule_x(0.09 * scale, 0.085 * scale)
        }
        bone_idx::THIGH_L | bone_idx::THIGH_R => SharedShape::capsule_y(0.12 * scale, 0.11 * scale),
        bone_idx::SHIN_L | bone_idx::SHIN_R => SharedShape::capsule_y(0.14 * scale, 0.11 * scale),
        _ => SharedShape::ball(0.2 * scale),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HandGrabTarget {
    PlayerLimb {
        player_id: Uuid,
        body_handle: RigidBodyHandle,
    },
    GroundItem {
        item_id: Uuid,
        body_handle: RigidBodyHandle,
    },
    WallLedge {
        body_handle: RigidBodyHandle,
        point: [f32; 3],
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandGrab {
    pub joint_handle: ImpulseJointHandle,
    pub target: HandGrabTarget,
    pub break_force: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatMove {
    PunchL,
    PunchR,
    ChargeWindup,
    ChargedPunch,
    Headbutt,
    Kick,
    Dropkick,
    CarryOverhead,
    Throw,
    WakeUpOther,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerPhysics {
    pub body_handle: RigidBodyHandle,
    pub collider_handle: ColliderHandle,
    pub rig: RigHandles,
    pub state: BMPlayerState,
    pub name: String,
    pub plushie_type: String,
    pub stamina: f32,
    pub max_stamina: f32,
    pub score: u32,
    pub round_wins: u32,
    pub is_host: bool,
    pub last_slap_time: f32,
    pub grab_target: Option<Uuid>,
    pub grab_joint: Option<ImpulseJointHandle>,
    pub left_grab: Option<HandGrab>,
    pub right_grab: Option<HandGrab>,
    pub prev_grab_left_held: bool,
    pub prev_grab_right_held: bool,
    pub prev_legacy_grab_held: bool,
    pub is_grounded: bool,
    pub jump_cooldown: f32,
    pub dash_cooldown: f32,
    pub skill_cooldown: f32,
    pub mash_accumulator: f32,
    pub stun_timer: f32,
    pub recovery_timer: f32,
    pub recovery_start_muscle: f32,
    pub muscle_strength: f32,
    pub dizzy: f32,
    pub ko_remaining: f32,
    pub ko_count: u32,
    pub invuln_timer: f32,
    pub is_blocking: bool,
    pub roll_timer: f32,
    pub roll_cooldown: f32,
    pub last_attacker_id: Option<Uuid>,
    pub dizzy_decay_delay: f32,
    pub slap_charge_time: f32,
    pub slap_was_held: bool,
    pub next_punch_left: bool,
    pub active_move: Option<CombatMove>,
    pub active_move_timer: f32,
    pub active_clip_override: Option<(ClipId, f32)>,
    pub freeze_timer: f32,
    pub taser_timer: f32,
    pub ledge_grab_state: LedgeGrabState,
    pub ledge_contact_normal: Option<Vector3<f32>>,
    pub ledge_contact_point: Option<Vector3<f32>>,
    pub ledge_hang_timer: f32,
    pub held_item: Option<(Uuid, ImpulseJointHandle)>,
    pub upright_correction: f32,
    pub original_scale: Option<f32>,
    pub current_scale: f32,
    pub last_look_yaw: f32,
    pub last_processed_input_seq: u32,
    pub anim_time: f32,
    pub wants_climb: bool,
    pub team_id: Option<u8>,
    pub color: Option<String>,
    pub accessory: String,
    pub is_bot: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PoseTargets {
    pub spine: [f32; 3],
    pub chest: [f32; 3],
    pub head: [f32; 3],
    pub shoulder_l: [f32; 3],
    pub elbow_l: f32,
    pub shoulder_r: [f32; 3],
    pub elbow_r: f32,
    pub hip_l: [f32; 3],
    pub knee_l: f32,
    pub hip_r: [f32; 3],
    pub knee_r: f32,
}

impl Default for PoseTargets {
    fn default() -> Self {
        Self {
            spine: [0.0, 0.0, 0.0],
            chest: [0.0, 0.0, 0.0],
            head: [0.0, 0.0, 0.0],
            shoulder_l: [0.0, 0.0, 0.85],
            elbow_l: 0.35,
            shoulder_r: [0.0, 0.0, -0.85],
            elbow_r: 0.35,
            hip_l: [0.0, 0.0, 0.05],
            knee_l: 0.08,
            hip_r: [0.0, 0.0, -0.05],
            knee_r: 0.08,
        }
    }
}

pub struct RigBuilder;

impl RigBuilder {
    pub fn create_with_slot(
        rigid_body_set: &mut RigidBodySet,
        collider_set: &mut ColliderSet,
        impulse_joint_set: &mut ImpulseJointSet,
        position: Vector3<f32>,
        player_group_slot: u32,
    ) -> RigHandles {
        let groups = player_collision_groups(player_group_slot);

        let densities = [
            4.6,  // pelvis
            2.2,  // spine
            2.4,  // chest
            1.6,  // head
            0.90, // upper_arm_l
            0.80, // forearm_l
            0.90, // upper_arm_r
            0.80, // forearm_r
            1.20, // thigh_l
            1.10, // shin_l
            1.20, // thigh_r
            1.10, // shin_r
        ];

        let mut bones = [RigidBodyHandle::invalid(); RIG_BONE_COUNT];
        let mut colliders = [ColliderHandle::invalid(); RIG_BONE_COUNT];

        for idx in 0..RIG_BONE_COUNT {
            let is_pelvis = idx == bone_idx::PELVIS;
            let is_shin = idx == bone_idx::SHIN_L || idx == bone_idx::SHIN_R;
            let body = RigidBodyBuilder::dynamic()
                .translation(position + REST_OFFSETS[idx])
                .can_sleep(false)
                .ccd_enabled(is_pelvis)
                .linear_damping(if is_pelvis { 0.4 } else { 0.6 })
                .angular_damping(if is_pelvis { 1.0 } else { 1.6 })
                .build();
            let bh = rigid_body_set.insert(body);

            let mut cb = ColliderBuilder::new(base_shape_for_bone(idx, 1.0))
                .friction(if is_shin { 0.7 } else { 0.5 })
                .restitution(if is_shin { 0.1 } else { 0.25 })
                .density(densities[idx])
                .collision_groups(groups);

            if is_pelvis || idx == bone_idx::HEAD || idx == bone_idx::CHEST {
                cb = cb
                    .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
                    .contact_force_event_threshold(12.0);
            }

            let ch = collider_set.insert_with_parent(cb.build(), bh, rigid_body_set);
            bones[idx] = bh;
            colliders[idx] = ch;
        }

        let make_spherical = |idx: usize, lim_x: [f32; 2], lim_y: [f32; 2], lim_z: [f32; 2]| {
            let (a1, a2) = JOINT_ANCHORS[idx];
            SphericalJointBuilder::new()
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits(JointAxis::AngX, lim_x)
                .limits(JointAxis::AngY, lim_y)
                .limits(JointAxis::AngZ, lim_z)
                .motor_model(JointAxis::AngX, MotorModel::AccelerationBased)
                .motor_model(JointAxis::AngY, MotorModel::AccelerationBased)
                .motor_model(JointAxis::AngZ, MotorModel::AccelerationBased)
                .build()
        };

        let j_spine = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::SPINE],
            make_spherical(joint_idx::SPINE, [-0.45, 0.45], [-0.5, 0.5], [-0.35, 0.35]),
            true,
        );
        let j_chest = impulse_joint_set.insert(
            bones[bone_idx::SPINE],
            bones[bone_idx::CHEST],
            make_spherical(joint_idx::CHEST, [-0.45, 0.45], [-0.5, 0.5], [-0.35, 0.35]),
            true,
        );
        let j_head = impulse_joint_set.insert(
            bones[bone_idx::CHEST],
            bones[bone_idx::HEAD],
            make_spherical(joint_idx::HEAD, [-0.6, 0.6], [-0.8, 0.8], [-0.5, 0.5]),
            true,
        );
        let j_shoulder_l = impulse_joint_set.insert(
            bones[bone_idx::CHEST],
            bones[bone_idx::UPPER_ARM_L],
            make_spherical(joint_idx::SHOULDER_L, [-2.4, 2.4], [-1.8, 1.8], [-1.4, 1.4]),
            true,
        );
        let j_elbow_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::ELBOW_L];
            let j = RevoluteJointBuilder::new(Vector3::y_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([0.0, ELBOW_KNEE_MAX_RAD])
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(
                bones[bone_idx::UPPER_ARM_L],
                bones[bone_idx::FOREARM_L],
                j,
                true,
            )
        };
        let j_shoulder_r = impulse_joint_set.insert(
            bones[bone_idx::CHEST],
            bones[bone_idx::UPPER_ARM_R],
            make_spherical(joint_idx::SHOULDER_R, [-2.4, 2.4], [-1.8, 1.8], [-1.4, 1.4]),
            true,
        );
        let j_elbow_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::ELBOW_R];
            let j = RevoluteJointBuilder::new(-Vector3::y_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([0.0, ELBOW_KNEE_MAX_RAD])
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(
                bones[bone_idx::UPPER_ARM_R],
                bones[bone_idx::FOREARM_R],
                j,
                true,
            )
        };
        let j_hip_l = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::THIGH_L],
            make_spherical(joint_idx::HIP_L, [-1.2, 1.2], [-0.4, 0.4], [-0.6, 0.6]),
            true,
        );
        let j_knee_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::KNEE_L];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([0.0, ELBOW_KNEE_MAX_RAD])
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::THIGH_L], bones[bone_idx::SHIN_L], j, true)
        };
        let j_hip_r = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::THIGH_R],
            make_spherical(joint_idx::HIP_R, [-1.2, 1.2], [-0.4, 0.4], [-0.6, 0.6]),
            true,
        );
        let j_knee_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::KNEE_R];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([0.0, ELBOW_KNEE_MAX_RAD])
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::THIGH_R], bones[bone_idx::SHIN_R], j, true)
        };

        let rig = RigHandles {
            bones,
            colliders,
            torso: bones[bone_idx::PELVIS],
            pelvis: bones[bone_idx::PELVIS],
            spine: bones[bone_idx::SPINE],
            chest: bones[bone_idx::CHEST],
            head: bones[bone_idx::HEAD],
            upper_arm_l: bones[bone_idx::UPPER_ARM_L],
            forearm_l: bones[bone_idx::FOREARM_L],
            upper_arm_r: bones[bone_idx::UPPER_ARM_R],
            forearm_r: bones[bone_idx::FOREARM_R],
            thigh_l: bones[bone_idx::THIGH_L],
            shin_l: bones[bone_idx::SHIN_L],
            thigh_r: bones[bone_idx::THIGH_R],
            shin_r: bones[bone_idx::SHIN_R],
            joints: vec![
                j_spine,
                j_chest,
                j_head,
                j_shoulder_l,
                j_elbow_l,
                j_shoulder_r,
                j_elbow_r,
                j_hip_l,
                j_knee_l,
                j_hip_r,
                j_knee_r,
            ],
            player_group_slot,
        };

        Self::reset_joint_motors(&rig, impulse_joint_set);
        rig
    }

    pub fn create(
        rigid_body_set: &mut RigidBodySet,
        collider_set: &mut ColliderSet,
        impulse_joint_set: &mut ImpulseJointSet,
        position: Vector3<f32>,
    ) -> RigHandles {
        Self::create_with_slot(rigid_body_set, collider_set, impulse_joint_set, position, 0)
    }

    /// Emit 12 `[f32; 4]` quaternions (`[x, y, z, w]`) in canonical `0..=11` bone order.
    pub fn get_rig_poses(rig: &RigHandles, rigid_body_set: &RigidBodySet) -> Vec<[f32; 4]> {
        let mut poses = Vec::with_capacity(RIG_BONE_COUNT);
        for &h in &rig.bones {
            if let Some(b) = rigid_body_set.get(h) {
                let r = b.rotation();
                poses.push([r.i, r.j, r.k, r.w]);
            } else {
                poses.push([0.0, 0.0, 0.0, 1.0]);
            }
        }
        poses
    }

    pub fn reset_joint_motors(rig: &RigHandles, impulse_joint_set: &mut ImpulseJointSet) {
        let idle = PoseTargets::default();
        Self::apply_pose_targets(rig, impulse_joint_set, &idle, 1.0);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compute_pose_targets(
        state: BMPlayerState,
        horiz_speed: f32,
        anim_time: f32,
        is_grounded: bool,
        active_move: Option<CombatMove>,
        active_move_timer: f32,
        active_clip_override: Option<(ClipId, f32)>,
        ko_remaining: f32,
        grab_left: bool,
        grab_right: bool,
    ) -> PoseTargets {
        let (clip, t) = if let Some((clip, t)) = active_clip_override {
            (clip, t)
        } else if ko_remaining > 0.0 {
            (ClipId::KoSleep, anim_time)
        } else if let Some(mv) = active_move {
            let clip = match mv {
                CombatMove::PunchL => ClipId::PunchL,
                CombatMove::PunchR => ClipId::PunchR,
                CombatMove::ChargeWindup | CombatMove::ChargedPunch => ClipId::ChargePunch,
                CombatMove::Headbutt => ClipId::Headbutt,
                CombatMove::Kick => ClipId::Kick,
                CombatMove::Dropkick => ClipId::Dropkick,
                CombatMove::CarryOverhead => ClipId::CarryOverhead,
                CombatMove::Throw => ClipId::Throw,
                CombatMove::WakeUpOther => ClipId::WakeUpOther,
            };
            (clip, active_move_timer)
        } else {
            match state {
                BMPlayerState::Idle => (
                    if anim_time > 8.0 {
                        ClipId::IdleBored
                    } else {
                        ClipId::Idle
                    },
                    anim_time,
                ),
                BMPlayerState::Recovering => (ClipId::GetUpFront, anim_time),
                BMPlayerState::Running => (
                    if horiz_speed > MOVE_SPEED * 0.85 {
                        ClipId::Run
                    } else {
                        ClipId::Walk
                    },
                    anim_time,
                ),
                BMPlayerState::Dashing => (ClipId::Sprint, anim_time),
                BMPlayerState::Jumping => (ClipId::JumpAir, anim_time),
                BMPlayerState::Slapping => (ClipId::PunchR, anim_time),
                BMPlayerState::Throwing => (ClipId::Throw, anim_time),
                BMPlayerState::Grabbing => {
                    if grab_left && grab_right {
                        (ClipId::CarryOverhead, anim_time)
                    } else if grab_left {
                        (ClipId::GrabReachL, anim_time)
                    } else {
                        (ClipId::GrabReachR, anim_time)
                    }
                }
                BMPlayerState::LedgeHanging => (ClipId::Hang, anim_time),
                BMPlayerState::LedgeClimbing => (ClipId::Climb, anim_time),
                BMPlayerState::Stunned | BMPlayerState::Tumbling => {
                    (ClipId::StunnedLoop, anim_time)
                }
                BMPlayerState::Ragdoll => (ClipId::KoSleep, anim_time),
                BMPlayerState::Eliminated | BMPlayerState::Ghost => (ClipId::GhostFloat, anim_time),
            }
        };

        let mut pose = sample_pose_targets(clip, t);

        if state == BMPlayerState::Running
            && active_move.is_none()
            && active_clip_override.is_none()
        {
            let speed_norm = (horiz_speed / MOVE_SPEED).clamp(0.2, 1.5);
            let freq = 7.5 + speed_norm * 3.5;
            let phase = anim_time * freq;
            pose.knee_l = pose
                .knee_l
                .max((0.12 + 0.85 * (phase + 0.55).sin().max(0.0)).min(2.1));
            pose.knee_r = pose
                .knee_r
                .max((0.12 + 0.85 * (phase + std::f32::consts::PI + 0.55).sin().max(0.0)).min(2.1));
        }

        if !is_grounded
            && matches!(
                state,
                BMPlayerState::Idle | BMPlayerState::Running | BMPlayerState::Recovering
            )
        {
            pose.hip_l = [0.35, 0.0, 0.06];
            pose.hip_r = [0.25, 0.0, -0.06];
            pose.knee_l = 0.75;
            pose.knee_r = 0.65;
        }

        pose
    }

    fn apply_pose_targets(
        rig: &RigHandles,
        impulse_joint_set: &mut ImpulseJointSet,
        pose: &PoseTargets,
        muscle_strength: f32,
    ) {
        let strength = muscle_strength.clamp(0.0, 1.0);
        let is_limp = strength <= 0.01;
        let stiffness = if is_limp { 0.0 } else { 42.0 * strength };
        let damping = if is_limp {
            0.5
        } else {
            8.0 * strength.max(0.25)
        };
        let max_force = if is_limp { 0.0 } else { 14.0 * strength };

        let set_spherical = |impulse_joint_set: &mut ImpulseJointSet,
                             jh: ImpulseJointHandle,
                             target: [f32; 3],
                             mult: f32| {
            if let Some(joint) = impulse_joint_set.get_mut(jh) {
                for (i, axis) in [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ]
                    .into_iter()
                    .enumerate()
                {
                    joint.data.set_motor_position(
                        axis,
                        target[i],
                        stiffness * mult,
                        damping * mult,
                    );
                    joint.data.set_motor_max_force(axis, max_force * mult);
                }
            }
        };

        let set_revolute = |impulse_joint_set: &mut ImpulseJointSet,
                            jh: ImpulseJointHandle,
                            angle: f32,
                            mult: f32| {
            if let Some(joint) = impulse_joint_set.get_mut(jh) {
                joint.data.set_motor_position(
                    JointAxis::AngX,
                    angle.clamp(0.0, ELBOW_KNEE_MAX_RAD),
                    stiffness * mult,
                    damping * mult,
                );
                joint
                    .data
                    .set_motor_max_force(JointAxis::AngX, max_force * mult);
            }
        };

        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SPINE],
            pose.spine,
            1.2,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::CHEST],
            pose.chest,
            1.2,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::HEAD],
            pose.head,
            0.9,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SHOULDER_L],
            pose.shoulder_l,
            0.85,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::ELBOW_L],
            pose.elbow_l,
            0.8,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SHOULDER_R],
            pose.shoulder_r,
            0.85,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::ELBOW_R],
            pose.elbow_r,
            0.8,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::HIP_L],
            pose.hip_l,
            1.0,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::KNEE_L],
            pose.knee_l,
            0.95,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::HIP_R],
            pose.hip_r,
            1.0,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::KNEE_R],
            pose.knee_r,
            0.95,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn drive_active_ragdoll_with_context(
        rig: &RigHandles,
        rigid_body_set: &mut RigidBodySet,
        impulse_joint_set: &mut ImpulseJointSet,
        state: BMPlayerState,
        muscle_strength: f32,
        upright_correction: f32,
        is_grounded: bool,
        horiz_speed: f32,
        anim_time: f32,
        look_yaw: f32,
        fixed_timestep: f32,
        active_move: Option<CombatMove>,
        active_move_timer: f32,
        active_clip_override: Option<(ClipId, f32)>,
        ko_remaining: f32,
        grab_left: bool,
        grab_right: bool,
    ) {
        let effective_state = if state == BMPlayerState::Idle && horiz_speed > 0.35 && is_grounded {
            BMPlayerState::Running
        } else {
            state
        };

        let pose = Self::compute_pose_targets(
            effective_state,
            horiz_speed,
            anim_time,
            is_grounded,
            active_move,
            active_move_timer,
            active_clip_override,
            ko_remaining,
            grab_left,
            grab_right,
        );
        Self::apply_pose_targets(rig, impulse_joint_set, &pose, muscle_strength);

        let stabilize = (upright_correction * muscle_strength).clamp(0.0, 1.0);
        if stabilize > 0.05 {
            Self::apply_pd_upright_body(
                rig.pelvis,
                rigid_body_set,
                stabilize,
                Some(look_yaw),
                is_grounded,
                fixed_timestep,
                1.0,
            );
            Self::apply_pd_upright_body(
                rig.chest,
                rigid_body_set,
                stabilize,
                None,
                false,
                fixed_timestep,
                0.7,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn drive_active_ragdoll(
        rig: &RigHandles,
        rigid_body_set: &mut RigidBodySet,
        impulse_joint_set: &mut ImpulseJointSet,
        state: BMPlayerState,
        muscle_strength: f32,
        upright_correction: f32,
        is_grounded: bool,
        horiz_speed: f32,
        anim_time: f32,
        look_yaw: f32,
        fixed_timestep: f32,
    ) {
        Self::drive_active_ragdoll_with_context(
            rig,
            rigid_body_set,
            impulse_joint_set,
            state,
            muscle_strength,
            upright_correction,
            is_grounded,
            horiz_speed,
            anim_time,
            look_yaw,
            fixed_timestep,
            None,
            0.0,
            None,
            0.0,
            false,
            false,
        );
    }

    pub fn apply_pd_upright(
        torso_handle: RigidBodyHandle,
        rigid_body_set: &mut RigidBodySet,
        upright_correction: f32,
        is_grounded: bool,
        fixed_timestep: f32,
    ) {
        Self::apply_pd_upright_body(
            torso_handle,
            rigid_body_set,
            upright_correction,
            None,
            is_grounded,
            fixed_timestep,
            1.0,
        );
    }

    fn apply_pd_upright_body(
        body_handle: RigidBodyHandle,
        rigid_body_set: &mut RigidBodySet,
        upright_correction: f32,
        target_yaw: Option<f32>,
        is_grounded: bool,
        fixed_timestep: f32,
        scale_gain: f32,
    ) {
        if upright_correction <= 0.05 {
            return;
        }

        if let Some(body) = rigid_body_set.get_mut(body_handle) {
            let rot = *body.rotation();
            let up = rot * Vector3::new(0.0, 1.0, 0.0);
            let axis = up.cross(&Vector3::new(0.0, 1.0, 0.0));
            let angle = up.angle(&Vector3::new(0.0, 1.0, 0.0));

            // Acceleration-space PD gains scaled by body principal inertia so
            // small plushie segments never over-correct or explode numerically.
            let inertia = body.mass_properties().local_mprops.principal_inertia();
            let eff_inertia = ((inertia.x + inertia.y + inertia.z) / 3.0).clamp(0.001, 2.0);
            let kp = 45.0 * upright_correction * scale_gain;
            let kd = 9.0 * upright_correction * scale_gain;
            let angular_vel = *body.angvel();

            let mut alpha = Vector3::zeros();
            if angle > 0.01 && axis.magnitude_squared() > 1e-4 {
                alpha += axis.normalize() * (kp * angle);
            }

            if let Some(yaw) = target_yaw {
                if yaw.is_finite() {
                    let desired_fwd = Vector3::new(yaw.sin(), 0.0, yaw.cos());
                    let current_fwd = rot * Vector3::new(0.0, 0.0, 1.0);
                    let flat_fwd = Vector3::new(current_fwd.x, 0.0, current_fwd.z);
                    if flat_fwd.magnitude_squared() > 1e-4 {
                        let flat_norm = flat_fwd.normalize();
                        let cross_y = flat_norm.z * desired_fwd.x - flat_norm.x * desired_fwd.z;
                        let dot_xz = flat_norm.dot(&desired_fwd).clamp(-1.0, 1.0);
                        let yaw_err = cross_y.atan2(dot_xz);
                        alpha.y += yaw_err * 24.0 * upright_correction;
                    }
                }
            }

            alpha -= Vector3::new(angular_vel.x, angular_vel.y * 0.6, angular_vel.z) * kd;
            let torque_impulse = (alpha * eff_inertia) * fixed_timestep;
            body.apply_torque_impulse(torque_impulse, true);

            let linvel = *body.linvel();
            let mass = body.mass();
            if linvel.y < -0.5 && is_grounded {
                let bounce = Vector3::new(0.0, -linvel.y * 0.38 * mass, 0.0);
                body.apply_impulse(bounce, true);
            }
        }
    }
}

pub fn default_target_muscle_strength(state: BMPlayerState) -> f32 {
    match state {
        BMPlayerState::Eliminated | BMPlayerState::Ghost | BMPlayerState::Ragdoll => 0.0,
        BMPlayerState::Stunned | BMPlayerState::Tumbling => 0.3,
        _ => 1.0,
    }
}

pub fn update_player_muscle_strength(player: &mut PlayerPhysics, dt: f32) {
    if player.ko_remaining > 0.0 {
        player.muscle_strength = 0.0;
        return;
    }
    if player.taser_timer > 0.0 {
        player.muscle_strength = 0.1;
        return;
    }
    if player.freeze_timer > 0.0 {
        player.muscle_strength = 0.05;
        return;
    }

    if player.state == BMPlayerState::Recovering {
        let progress = (1.0 - player.recovery_timer / RECOVERY_DURATION_SECS).clamp(0.0, 1.0);
        let start = player.recovery_start_muscle.clamp(0.0, 1.0);
        player.muscle_strength = start + (1.0 - start) * progress;
        return;
    }

    let target = if player.stun_timer > 0.0 {
        match player.state {
            BMPlayerState::Ragdoll | BMPlayerState::Eliminated | BMPlayerState::Ghost => 0.0,
            _ => 0.3,
        }
    } else {
        default_target_muscle_strength(player.state)
    };

    if (player.muscle_strength - target).abs() < 0.01 {
        player.muscle_strength = target;
    } else {
        let rate = if target < player.muscle_strength {
            15.0
        } else {
            1.0 / RECOVERY_DURATION_SECS
        };
        let step = rate * dt;
        if target < player.muscle_strength {
            player.muscle_strength = (player.muscle_strength - step).max(target);
        } else {
            player.muscle_strength = (player.muscle_strength + step).min(target);
        }
    }
}

pub fn compute_rig_center_of_mass(rig: &RigHandles, rigid_body_set: &RigidBodySet) -> Vector3<f32> {
    let mut sum = Vector3::zeros();
    let mut count = 0.0f32;
    for &bh in &rig.bones {
        if let Some(b) = rigid_body_set.get(bh) {
            sum += b.translation();
            count += 1.0;
        }
    }
    if count > 0.0 {
        sum / count
    } else {
        Vector3::zeros()
    }
}

pub fn apply_rig_impulse(
    rig: &RigHandles,
    rigid_body_set: &mut RigidBodySet,
    pelvis_impulse: Vector3<f32>,
    limb_fraction: f32,
) {
    if let Some(pelvis) = rigid_body_set.get_mut(rig.pelvis) {
        pelvis.apply_impulse(pelvis_impulse, true);
    }
    if limb_fraction > 0.0 {
        let sub = pelvis_impulse * (limb_fraction * 0.5);
        for &bh in &[rig.chest, rig.head] {
            if let Some(b) = rigid_body_set.get_mut(bh) {
                b.apply_impulse(sub, true);
            }
        }
    }
}
