use crate::pose_library::{get_clip, sample_clip_quats, sample_pose_targets, ClipId};
use crate::WeightClass;
use bm_protocol::{BMPlayerState, RIG_BONE_COUNT};
use nalgebra::{Point3, Unit, UnitQuaternion, Vector3};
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
pub const GROUND_ACCEL: f32 = 26.0;
pub const GROUND_DECEL: f32 = 18.0;
pub const AIR_ACCEL: f32 = 9.0;
pub const ICE_FRICTION_THRESHOLD: f32 = 0.15;
pub const ICE_CONTROL_MULT: f32 = 0.22;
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
    // Include self_group in both membership and filter to enable self-collision
    InteractionGroups::new(self_group, Group::ALL)
}

pub fn ghost_collision_groups(slot: u32) -> InteractionGroups {
    let bit = 1u32 << (2 + (slot % 30));
    let self_group = Group::from_bits_retain(bit);
    // Exclude self_group from filter to disable self-collision for ghosts
    InteractionGroups::new(self_group, Group::ALL & !self_group)
}

/// Canonical 28 bone indices (`0..=27`) matching `bm_protocol::RIG_BONE_NAMES`.
pub mod bone_idx {
    pub const PELVIS: usize = 0;
    pub const SPINE_01: usize = 1;
    pub const SPINE_02: usize = 2;
    pub const SPINE_03: usize = 3;
    pub const NECK: usize = 4;
    pub const HEAD: usize = 5;
    pub const CLAVICLE_L: usize = 6;
    pub const UPPER_ARM_L: usize = 7;
    pub const FOREARM_L: usize = 8;
    pub const HAND_L: usize = 9;
    pub const CLAVICLE_R: usize = 10;
    pub const UPPER_ARM_R: usize = 11;
    pub const FOREARM_R: usize = 12;
    pub const HAND_R: usize = 13;
    pub const THIGH_L: usize = 14;
    pub const SHIN_L: usize = 15;
    pub const FOOT_L: usize = 16;
    pub const TOE_L: usize = 17;
    pub const THIGH_R: usize = 18;
    pub const SHIN_R: usize = 19;
    pub const FOOT_R: usize = 20;
    pub const TOE_R: usize = 21;
    pub const TAIL_01: usize = 22;
    pub const TAIL_02: usize = 23;
    pub const EAR_L: usize = 24;
    pub const EAR_R: usize = 25;
    // 26, 27 reserved for finger metacarpals
    pub const RESERVED_26: usize = 26;
    pub const RESERVED_27: usize = 27;
}

/// Joint array indices (`0..=26`) inside `RigHandles::joints` — 27 joints for 28 bones.
pub mod joint_idx {
    // Spine chain (5 joints)
    pub const PELVIS_SPINE_01: usize = 0;
    pub const SPINE_01_SPINE_02: usize = 1;
    pub const SPINE_02_SPINE_03: usize = 2;
    pub const SPINE_03_NECK: usize = 3;
    pub const NECK_HEAD: usize = 4;
    // Left arm chain (4 joints)
    pub const SPINE_03_CLAVICLE_L: usize = 5;
    pub const CLAVICLE_L_UPPER_ARM_L: usize = 6;
    pub const UPPER_ARM_L_FOREARM_L: usize = 7;
    pub const FOREARM_L_HAND_L: usize = 8;
    // Right arm chain (4 joints)
    pub const SPINE_03_CLAVICLE_R: usize = 9;
    pub const CLAVICLE_R_UPPER_ARM_R: usize = 10;
    pub const UPPER_ARM_R_FOREARM_R: usize = 11;
    pub const FOREARM_R_HAND_R: usize = 12;
    // Left leg chain (4 joints)
    pub const PELVIS_THIGH_L: usize = 13;
    pub const THIGH_L_SHIN_L: usize = 14;
    pub const SHIN_L_FOOT_L: usize = 15;
    pub const FOOT_L_TOE_L: usize = 16;
    // Right leg chain (4 joints)
    pub const PELVIS_THIGH_R: usize = 17;
    pub const THIGH_R_SHIN_R: usize = 18;
    pub const SHIN_R_FOOT_R: usize = 19;
    pub const FOOT_R_TOE_R: usize = 20;
    // Tail chain (2 joints)
    pub const PELVIS_TAIL_01: usize = 21;
    pub const TAIL_01_TAIL_02: usize = 22;
    // Ears (2 joints)
    pub const HEAD_EAR_L: usize = 23;
    pub const HEAD_EAR_R: usize = 24;
    // Reserved for fingers (2 joints)
    pub const RESERVED_25: usize = 25;
    pub const RESERVED_26: usize = 26;
}

/// Canonical unscaled offsets of each of the 28 rig bodies relative to `pelvis`.
pub const REST_OFFSETS: [Vector3<f32>; RIG_BONE_COUNT] = [
    Vector3::new(0.0, 0.0, 0.0),      // 0: pelvis
    Vector3::new(0.0, 0.18, 0.0),     // 1: spine_01
    Vector3::new(0.0, 0.36, 0.0),     // 2: spine_02
    Vector3::new(0.0, 0.54, 0.0),     // 3: spine_03
    Vector3::new(0.0, 0.68, 0.0),     // 4: neck
    Vector3::new(0.0, 0.92, 0.0),     // 5: head
    Vector3::new(-0.22, 0.60, 0.0),   // 6: clavicle_l
    Vector3::new(-0.44, 0.58, 0.0),   // 7: upper_arm_l
    Vector3::new(-0.74, 0.58, 0.0),   // 8: forearm_l
    Vector3::new(-0.94, 0.58, 0.0),   // 9: hand_l
    Vector3::new(0.22, 0.60, 0.0),    // 10: clavicle_r
    Vector3::new(0.44, 0.58, 0.0),    // 11: upper_arm_r
    Vector3::new(0.74, 0.58, 0.0),    // 12: forearm_r
    Vector3::new(0.94, 0.58, 0.0),    // 13: hand_r
    Vector3::new(-0.16, -0.28, 0.0),  // 14: thigh_l
    Vector3::new(-0.16, -0.58, 0.0),  // 15: shin_l
    Vector3::new(-0.16, -0.88, 0.0),  // 16: foot_l
    Vector3::new(-0.16, -1.08, 0.0),  // 17: toe_l
    Vector3::new(0.16, -0.28, 0.0),   // 18: thigh_r
    Vector3::new(0.16, -0.58, 0.0),   // 19: shin_r
    Vector3::new(0.16, -0.88, 0.0),   // 20: foot_r
    Vector3::new(0.16, -1.08, 0.0),   // 21: toe_r
    Vector3::new(0.0, -0.10, -0.18),  // 22: tail_01
    Vector3::new(0.0, -0.15, -0.36),  // 23: tail_02
    Vector3::new(-0.12, 1.02, 0.0),   // 24: ear_l
    Vector3::new(0.12, 1.02, 0.0),    // 25: ear_r
    Vector3::new(-0.55, 0.60, -0.05), // 26: reserved (left finger metacarpals)
    Vector3::new(0.55, 0.60, -0.05),  // 27: reserved (right finger metacarpals)
];

/// Joint anchors for all 27 joints (parent anchor, child anchor) in canonical order.
pub const JOINT_ANCHORS: [([f32; 3], [f32; 3]); 27] = [
    // Spine chain (5)
    ([0.0, 0.09, 0.0], [0.0, -0.09, 0.0]), // 0: pelvis -> spine_01
    ([0.0, 0.09, 0.0], [0.0, -0.09, 0.0]), // 1: spine_01 -> spine_02
    ([0.0, 0.09, 0.0], [0.0, -0.09, 0.0]), // 2: spine_02 -> spine_03
    ([0.0, 0.07, 0.0], [0.0, -0.07, 0.0]), // 3: spine_03 -> neck
    ([0.0, 0.12, 0.0], [0.0, -0.12, 0.0]), // 4: neck -> head
    // Left arm chain (4)
    ([-0.11, 0.04, 0.0], [0.11, -0.04, 0.0]), // 5: spine_03 -> clavicle_l
    ([-0.11, 0.0, 0.0], [0.11, 0.0, 0.0]),    // 6: clavicle_l -> upper_arm_l
    ([-0.11, 0.0, 0.0], [0.11, 0.0, 0.0]),    // 7: upper_arm_l -> forearm_l
    ([-0.10, 0.0, 0.0], [0.10, 0.0, 0.0]),    // 8: forearm_l -> hand_l
    // Right arm chain (4)
    ([0.11, 0.04, 0.0], [-0.11, -0.04, 0.0]), // 9: spine_03 -> clavicle_r
    ([0.11, 0.0, 0.0], [-0.11, 0.0, 0.0]),    // 10: clavicle_r -> upper_arm_r
    ([0.11, 0.0, 0.0], [-0.11, 0.0, 0.0]),    // 11: upper_arm_r -> forearm_r
    ([0.10, 0.0, 0.0], [-0.10, 0.0, 0.0]),    // 12: forearm_r -> hand_r
    // Left leg chain (4)
    ([-0.08, -0.14, 0.0], [0.0, 0.14, 0.0]), // 13: pelvis -> thigh_l
    ([0.0, -0.15, 0.0], [0.0, 0.15, 0.0]),   // 14: thigh_l -> shin_l
    ([0.0, -0.15, 0.0], [0.0, 0.15, 0.0]),   // 15: shin_l -> foot_l
    ([0.0, -0.10, 0.0], [0.0, 0.10, 0.0]),   // 16: foot_l -> toe_l
    // Right leg chain (4)
    ([0.08, -0.14, 0.0], [0.0, 0.14, 0.0]), // 17: pelvis -> thigh_r
    ([0.0, -0.15, 0.0], [0.0, 0.15, 0.0]),  // 18: thigh_r -> shin_r
    ([0.0, -0.15, 0.0], [0.0, 0.15, 0.0]),  // 19: shin_r -> foot_r
    ([0.0, -0.10, 0.0], [0.0, 0.10, 0.0]),  // 20: foot_r -> toe_r
    // Tail chain (2)
    ([0.0, -0.05, -0.09], [0.0, 0.05, 0.09]), // 21: pelvis -> tail_01
    ([0.0, -0.075, -0.09], [0.0, 0.075, 0.09]), // 22: tail_01 -> tail_02
    // Ears (2)
    ([-0.06, 0.05, 0.0], [0.06, -0.05, 0.0]), // 23: head -> ear_l
    ([0.06, 0.05, 0.0], [-0.06, -0.05, 0.0]), // 24: head -> ear_r
    // Reserved for fingers (2)
    ([-0.55, 0.60, -0.05], [0.05, -0.05, 0.0]), // 25: hand_l -> reserved_26 (left finger metacarpals)
    ([0.55, 0.60, -0.05], [-0.05, -0.05, 0.0]), // 26: hand_r -> reserved_27 (right finger metacarpals)
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LedgeGrabState {
    None,
    Reach,
    Hang,
    Climb,
    Fall,
}

/// Handles for a 28-body articulated ragdoll rig in canonical index order `0..=27`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigHandles {
    pub bones: [RigidBodyHandle; RIG_BONE_COUNT],
    pub colliders: [ColliderHandle; RIG_BONE_COUNT],
    // Convenience named handles for common access patterns
    pub torso: RigidBodyHandle,
    pub pelvis: RigidBodyHandle,
    pub spine_01: RigidBodyHandle,
    pub spine_02: RigidBodyHandle,
    pub spine_03: RigidBodyHandle,
    pub neck: RigidBodyHandle,
    pub head: RigidBodyHandle,
    pub clavicle_l: RigidBodyHandle,
    pub upper_arm_l: RigidBodyHandle,
    pub forearm_l: RigidBodyHandle,
    pub hand_l: RigidBodyHandle,
    pub clavicle_r: RigidBodyHandle,
    pub upper_arm_r: RigidBodyHandle,
    pub forearm_r: RigidBodyHandle,
    pub hand_r: RigidBodyHandle,
    pub thigh_l: RigidBodyHandle,
    pub shin_l: RigidBodyHandle,
    pub foot_l: RigidBodyHandle,
    pub toe_l: RigidBodyHandle,
    pub thigh_r: RigidBodyHandle,
    pub shin_r: RigidBodyHandle,
    pub foot_r: RigidBodyHandle,
    pub toe_r: RigidBodyHandle,
    pub tail_01: RigidBodyHandle,
    pub tail_02: RigidBodyHandle,
    pub ear_l: RigidBodyHandle,
    pub ear_r: RigidBodyHandle,
    pub reserved_26: RigidBodyHandle,
    pub reserved_27: RigidBodyHandle,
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

    /// Toggle collision groups for all 28 colliders (e.g., disabled while ghost/eliminated).
    /// When enabled: full collision including self-collision (player_collision_groups)
    /// When disabled: collision with world but no self-collision (ghost_collision_groups)
    pub fn set_collision_enabled(&self, collider_set: &mut ColliderSet, enabled: bool) {
        let groups = if enabled {
            player_collision_groups(self.player_group_slot)
        } else {
            ghost_collision_groups(self.player_group_slot)
        };
        for &ch in &self.colliders {
            if let Some(col) = collider_set.get_mut(ch) {
                col.set_collision_groups(groups);
            }
        }
    }

    /// Toggle limb self-collision only (keep world collision enabled and keep core spine
    /// colliders in steady rest equilibrium so flipping self-collision ON during Ragdoll/KO
    /// never triggers violent spine depenetration impulses).
    /// When enabled: limb bones collide with torso and each other (player_collision_groups)
    /// When disabled: limb bones pass through own rig without snagging PD motors (ghost_collision_groups)
    pub fn set_self_collision_enabled(&self, collider_set: &mut ColliderSet, enabled: bool) {
        const LIMB_INDICES: [usize; 10] = [
            bone_idx::FOREARM_L,
            bone_idx::HAND_L,
            bone_idx::FOREARM_R,
            bone_idx::HAND_R,
            bone_idx::SHIN_L,
            bone_idx::FOOT_L,
            bone_idx::TOE_L,
            bone_idx::SHIN_R,
            bone_idx::FOOT_R,
            bone_idx::TOE_R,
        ];
        let groups = if enabled {
            player_collision_groups(self.player_group_slot)
        } else {
            ghost_collision_groups(self.player_group_slot)
        };
        for idx in LIMB_INDICES {
            if let Some(&ch) = self.colliders.get(idx) {
                if let Some(col) = collider_set.get_mut(ch) {
                    col.set_collision_groups(groups);
                }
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
        bone_idx::SPINE_01 => SharedShape::capsule_y(0.07 * scale, 0.18 * scale),
        bone_idx::SPINE_02 => SharedShape::capsule_y(0.07 * scale, 0.18 * scale),
        bone_idx::SPINE_03 => SharedShape::capsule_y(0.08 * scale, 0.20 * scale),
        bone_idx::NECK => SharedShape::capsule_y(0.06 * scale, 0.14 * scale),
        bone_idx::HEAD => SharedShape::ball(0.28 * scale),
        bone_idx::CLAVICLE_L | bone_idx::CLAVICLE_R => {
            SharedShape::capsule_x(0.05 * scale, 0.11 * scale)
        }
        bone_idx::UPPER_ARM_L | bone_idx::UPPER_ARM_R => {
            SharedShape::capsule_x(0.10 * scale, 0.09 * scale)
        }
        bone_idx::FOREARM_L | bone_idx::FOREARM_R => {
            SharedShape::capsule_x(0.09 * scale, 0.085 * scale)
        }
        bone_idx::HAND_L | bone_idx::HAND_R => SharedShape::ball(0.10 * scale),
        bone_idx::THIGH_L | bone_idx::THIGH_R => SharedShape::capsule_y(0.12 * scale, 0.11 * scale),
        bone_idx::SHIN_L | bone_idx::SHIN_R => SharedShape::capsule_y(0.14 * scale, 0.11 * scale),
        bone_idx::FOOT_L | bone_idx::FOOT_R => SharedShape::capsule_x(0.12 * scale, 0.08 * scale),
        bone_idx::TOE_L | bone_idx::TOE_R => SharedShape::ball(0.06 * scale),
        bone_idx::TAIL_01 => SharedShape::capsule_y(0.04 * scale, 0.09 * scale),
        bone_idx::TAIL_02 => SharedShape::capsule_y(0.03 * scale, 0.09 * scale),
        bone_idx::EAR_L | bone_idx::EAR_R => SharedShape::ball(0.05 * scale),
        bone_idx::RESERVED_26 | bone_idx::RESERVED_27 => SharedShape::ball(0.05 * scale),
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
    PunchLHeavy,
    PunchRHeavy,
    ChargeWindup,
    ChargedPunch,
    Headbutt,
    Kick,
    Dropkick,
    CarryOverhead,
    Throw,
    ThrowF,
    ThrowB,
    ThrowU,
    ThrowD,
    WakeUpOther,
    Pummel,
    Parry,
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
    // Enhanced movement fields
    pub coyote_timer: f32,      // Time since leaving ground (for coyote time)
    pub jump_buffer_timer: f32, // Time jump input was buffered
    pub jump_hold_timer: f32,   // How long jump has been held (for variable jump)
    pub is_crouching: bool,     // Crouch state
    pub crouch_cooldown: f32,   // Cooldown for crouch/uncrouch
    pub was_grounded: bool,     // Previous frame grounded state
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
    /// Weight class of this plushie — affects knockback resistance, jump height, throw difficulty.
    pub weight_class: WeightClass,
    // Phase 4: Combat Depth
    pub combo_count: u8,
    pub combo_timer: f32,
    pub last_attack_time: f32,
    pub last_attack_type: Option<CombatMove>,
    pub parry_window_timer: f32,
    pub parry_success: bool,
    pub exhaustion_timer: f32,
    pub is_exhausted: bool,
    pub heavy_breathing_timer: f32,
    pub pummel_count: u8,
    pub pummel_timer: f32,
    #[serde(default)]
    pub self_collision_active: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PoseTargets {
    pub spine: [f32; 3],
    pub chest: [f32; 3],
    pub neck: [f32; 3],
    pub head: [f32; 3],
    pub shoulder_l: [f32; 3],
    pub elbow_l: f32,
    pub wrist_l: f32,
    pub shoulder_r: [f32; 3],
    pub elbow_r: f32,
    pub wrist_r: f32,
    pub hip_l: [f32; 3],
    pub knee_l: f32,
    pub ankle_l: f32,
    pub hip_r: [f32; 3],
    pub knee_r: f32,
    pub ankle_r: f32,
    pub tail_01: [f32; 3],
    pub tail_02: [f32; 3],
    pub ear_l: [f32; 3],
    pub ear_r: [f32; 3],
}

impl Default for PoseTargets {
    fn default() -> Self {
        Self {
            spine: [0.0, 0.0, 0.0],
            chest: [0.0, 0.0, 0.0],
            neck: [0.0, 0.0, 0.0],
            head: [0.0, 0.0, 0.0],
            shoulder_l: [0.0, 0.0, 0.85],
            elbow_l: 0.35,
            wrist_l: 0.0,
            shoulder_r: [0.0, 0.0, -0.85],
            elbow_r: 0.35,
            wrist_r: 0.0,
            hip_l: [0.0, 0.0, 0.05],
            knee_l: 0.08,
            ankle_l: 0.0,
            hip_r: [0.0, 0.0, -0.05],
            knee_r: 0.08,
            ankle_r: 0.0,
            tail_01: [0.0, 0.0, 0.0],
            tail_02: [0.0, 0.0, 0.0],
            ear_l: [0.0, 0.0, 0.0],
            ear_r: [0.0, 0.0, 0.0],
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

        // Densities for 28 bones (kg/m³ approximations for plushie materials)
        let densities = [
            4.6,  // 0: pelvis
            2.2,  // 1: spine_01
            2.2,  // 2: spine_02
            2.2,  // 3: spine_03
            1.8,  // 4: neck
            1.6,  // 5: head
            0.90, // 6: clavicle_l
            0.90, // 7: upper_arm_l
            0.80, // 8: forearm_l
            0.70, // 9: hand_l
            0.90, // 10: clavicle_r
            0.90, // 11: upper_arm_r
            0.80, // 12: forearm_r
            0.70, // 13: hand_r
            1.20, // 14: thigh_l
            1.10, // 15: shin_l
            0.90, // 16: foot_l
            0.60, // 17: toe_l
            1.20, // 18: thigh_r
            1.10, // 19: shin_r
            0.90, // 20: foot_r
            0.60, // 21: toe_r
            0.50, // 22: tail_01
            0.40, // 23: tail_02
            0.30, // 24: ear_l
            0.30, // 25: ear_r
            0.50, // 26: reserved
            0.50, // 27: reserved
        ];

        let mut bones = [RigidBodyHandle::invalid(); RIG_BONE_COUNT];
        let mut colliders = [ColliderHandle::invalid(); RIG_BONE_COUNT];

        for idx in 0..RIG_BONE_COUNT {
            let is_pelvis = idx == bone_idx::PELVIS;
            let is_foot = idx == bone_idx::FOOT_L || idx == bone_idx::FOOT_R;
            let is_toe = idx == bone_idx::TOE_L || idx == bone_idx::TOE_R;
            let is_ear = idx == bone_idx::EAR_L || idx == bone_idx::EAR_R;
            let is_tail = idx == bone_idx::TAIL_01 || idx == bone_idx::TAIL_02;

            let body = RigidBodyBuilder::dynamic()
                .translation(position + REST_OFFSETS[idx])
                .can_sleep(false)
                .ccd_enabled(is_pelvis)
                .linear_damping(if is_pelvis {
                    0.4
                } else if is_foot || is_toe || is_ear || is_tail {
                    0.8
                } else {
                    0.6
                })
                .angular_damping(if is_pelvis {
                    1.0
                } else if is_foot || is_toe || is_ear || is_tail {
                    2.0
                } else {
                    1.6
                })
                .build();
            let bh = rigid_body_set.insert(body);

            let mut cb = ColliderBuilder::new(base_shape_for_bone(idx, 1.0))
                .friction(if is_foot {
                    0.7
                } else if is_toe {
                    0.8
                } else if is_ear || is_tail {
                    0.3
                } else {
                    0.5
                })
                .restitution(if is_foot || is_toe {
                    0.1
                } else if is_ear || is_tail {
                    0.05
                } else {
                    0.25
                })
                .density(densities[idx])
                .collision_groups(groups);

            // Enable contact force events on key bones for impact detection
            if is_pelvis
                || idx == bone_idx::HEAD
                || idx == bone_idx::SPINE_03
                || idx == bone_idx::THIGH_L
                || idx == bone_idx::THIGH_R
                || is_foot
                || is_toe
            {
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

        // Spine chain (5 spherical joints)
        let j_pelvis_spine_01 = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::SPINE_01],
            make_spherical(
                joint_idx::PELVIS_SPINE_01,
                [-0.35, 0.35],
                [-0.4, 0.4],
                [-0.25, 0.25],
            ),
            true,
        );
        let j_spine_01_spine_02 = impulse_joint_set.insert(
            bones[bone_idx::SPINE_01],
            bones[bone_idx::SPINE_02],
            make_spherical(
                joint_idx::SPINE_01_SPINE_02,
                [-0.35, 0.35],
                [-0.4, 0.4],
                [-0.25, 0.25],
            ),
            true,
        );
        let j_spine_02_spine_03 = impulse_joint_set.insert(
            bones[bone_idx::SPINE_02],
            bones[bone_idx::SPINE_03],
            make_spherical(
                joint_idx::SPINE_02_SPINE_03,
                [-0.35, 0.35],
                [-0.4, 0.4],
                [-0.25, 0.25],
            ),
            true,
        );
        let j_spine_03_neck = impulse_joint_set.insert(
            bones[bone_idx::SPINE_03],
            bones[bone_idx::NECK],
            make_spherical(
                joint_idx::SPINE_03_NECK,
                [-0.4, 0.4],
                [-0.5, 0.5],
                [-0.3, 0.3],
            ),
            true,
        );
        let j_neck_head = impulse_joint_set.insert(
            bones[bone_idx::NECK],
            bones[bone_idx::HEAD],
            make_spherical(joint_idx::NECK_HEAD, [-0.6, 0.6], [-0.8, 0.8], [-0.5, 0.5]),
            true,
        );

        // Left arm chain (1 spherical + 2 revolute)
        let j_spine_03_clavicle_l = impulse_joint_set.insert(
            bones[bone_idx::SPINE_03],
            bones[bone_idx::CLAVICLE_L],
            make_spherical(
                joint_idx::SPINE_03_CLAVICLE_L,
                [-0.8, 0.8],
                [-0.5, 0.5],
                [-0.4, 0.4],
            ),
            true,
        );
        let j_clavicle_l_upper_arm_l = impulse_joint_set.insert(
            bones[bone_idx::CLAVICLE_L],
            bones[bone_idx::UPPER_ARM_L],
            make_spherical(
                joint_idx::CLAVICLE_L_UPPER_ARM_L,
                [-2.4, 2.4],
                [-1.8, 1.8],
                [-1.4, 1.4],
            ),
            true,
        );
        let j_upper_arm_l_forearm_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::UPPER_ARM_L_FOREARM_L];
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
        let j_forearm_l_hand_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::FOREARM_L_HAND_L];
            let j = RevoluteJointBuilder::new(Vector3::y_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([-0.5, 0.5]) // Wrist flexion/extension
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::FOREARM_L], bones[bone_idx::HAND_L], j, true)
        };

        // Right arm chain (1 spherical + 2 revolute)
        let j_spine_03_clavicle_r = impulse_joint_set.insert(
            bones[bone_idx::SPINE_03],
            bones[bone_idx::CLAVICLE_R],
            make_spherical(
                joint_idx::SPINE_03_CLAVICLE_R,
                [-0.8, 0.8],
                [-0.5, 0.5],
                [-0.4, 0.4],
            ),
            true,
        );
        let j_clavicle_r_upper_arm_r = impulse_joint_set.insert(
            bones[bone_idx::CLAVICLE_R],
            bones[bone_idx::UPPER_ARM_R],
            make_spherical(
                joint_idx::CLAVICLE_R_UPPER_ARM_R,
                [-2.4, 2.4],
                [-1.8, 1.8],
                [-1.4, 1.4],
            ),
            true,
        );
        let j_upper_arm_r_forearm_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::UPPER_ARM_R_FOREARM_R];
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
        let j_forearm_r_hand_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::FOREARM_R_HAND_R];
            let j = RevoluteJointBuilder::new(-Vector3::y_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([-0.5, 0.5]) // Wrist flexion/extension
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::FOREARM_R], bones[bone_idx::HAND_R], j, true)
        };

        // Left leg chain (1 spherical + 3 revolute)
        let j_pelvis_thigh_l = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::THIGH_L],
            make_spherical(
                joint_idx::PELVIS_THIGH_L,
                [-1.2, 1.2],
                [-0.4, 0.4],
                [-0.6, 0.6],
            ),
            true,
        );
        let j_thigh_l_shin_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::THIGH_L_SHIN_L];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([0.0, ELBOW_KNEE_MAX_RAD])
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::THIGH_L], bones[bone_idx::SHIN_L], j, true)
        };
        let j_shin_l_foot_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::SHIN_L_FOOT_L];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([-0.5, 0.8]) // Ankle dorsiflexion/plantarflexion
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::SHIN_L], bones[bone_idx::FOOT_L], j, true)
        };
        let j_foot_l_toe_l = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::FOOT_L_TOE_L];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([-0.3, 0.5]) // Toe flexion
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::FOOT_L], bones[bone_idx::TOE_L], j, true)
        };

        // Right leg chain (1 spherical + 3 revolute)
        let j_pelvis_thigh_r = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::THIGH_R],
            make_spherical(
                joint_idx::PELVIS_THIGH_R,
                [-1.2, 1.2],
                [-0.4, 0.4],
                [-0.6, 0.6],
            ),
            true,
        );
        let j_thigh_r_shin_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::THIGH_R_SHIN_R];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([0.0, ELBOW_KNEE_MAX_RAD])
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::THIGH_R], bones[bone_idx::SHIN_R], j, true)
        };
        let j_shin_r_foot_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::SHIN_R_FOOT_R];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([-0.5, 0.8]) // Ankle dorsiflexion/plantarflexion
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::SHIN_R], bones[bone_idx::FOOT_R], j, true)
        };
        let j_foot_r_toe_r = {
            let (a1, a2) = JOINT_ANCHORS[joint_idx::FOOT_R_TOE_R];
            let j = RevoluteJointBuilder::new(Vector3::x_axis())
                .local_anchor1(Point3::new(a1[0], a1[1], a1[2]))
                .local_anchor2(Point3::new(a2[0], a2[1], a2[2]))
                .contacts_enabled(false)
                .limits([-0.3, 0.5]) // Toe flexion
                .motor_model(MotorModel::AccelerationBased)
                .build();
            impulse_joint_set.insert(bones[bone_idx::FOOT_R], bones[bone_idx::TOE_R], j, true)
        };

        // Tail chain (2 spherical)
        let j_pelvis_tail_01 = impulse_joint_set.insert(
            bones[bone_idx::PELVIS],
            bones[bone_idx::TAIL_01],
            make_spherical(
                joint_idx::PELVIS_TAIL_01,
                [-0.5, 0.5],
                [-0.5, 0.5],
                [-0.5, 0.5],
            ),
            true,
        );
        let j_tail_01_tail_02 = impulse_joint_set.insert(
            bones[bone_idx::TAIL_01],
            bones[bone_idx::TAIL_02],
            make_spherical(
                joint_idx::TAIL_01_TAIL_02,
                [-0.4, 0.4],
                [-0.4, 0.4],
                [-0.4, 0.4],
            ),
            true,
        );

        // Ears (2 spherical)
        let j_head_ear_l = impulse_joint_set.insert(
            bones[bone_idx::HEAD],
            bones[bone_idx::EAR_L],
            make_spherical(joint_idx::HEAD_EAR_L, [-0.8, 0.8], [-0.8, 0.8], [-0.5, 0.5]),
            true,
        );
        let j_head_ear_r = impulse_joint_set.insert(
            bones[bone_idx::HEAD],
            bones[bone_idx::EAR_R],
            make_spherical(joint_idx::HEAD_EAR_R, [-0.8, 0.8], [-0.8, 0.8], [-0.5, 0.5]),
            true,
        );

        // Reserved joints (2 spherical - finger metacarpals at hands)
        let j_reserved_25 = impulse_joint_set.insert(
            bones[bone_idx::HAND_L],
            bones[bone_idx::RESERVED_26],
            make_spherical(
                joint_idx::RESERVED_25,
                [-0.5, 0.5],
                [-0.5, 0.5],
                [-0.3, 0.3],
            ),
            true,
        );
        let j_reserved_26 = impulse_joint_set.insert(
            bones[bone_idx::HAND_R],
            bones[bone_idx::RESERVED_27],
            make_spherical(
                joint_idx::RESERVED_26,
                [-0.5, 0.5],
                [-0.5, 0.5],
                [-0.3, 0.3],
            ),
            true,
        );

        let rig = RigHandles {
            bones,
            colliders,
            torso: bones[bone_idx::PELVIS],
            pelvis: bones[bone_idx::PELVIS],
            spine_01: bones[bone_idx::SPINE_01],
            spine_02: bones[bone_idx::SPINE_02],
            spine_03: bones[bone_idx::SPINE_03],
            neck: bones[bone_idx::NECK],
            head: bones[bone_idx::HEAD],
            clavicle_l: bones[bone_idx::CLAVICLE_L],
            upper_arm_l: bones[bone_idx::UPPER_ARM_L],
            forearm_l: bones[bone_idx::FOREARM_L],
            hand_l: bones[bone_idx::HAND_L],
            clavicle_r: bones[bone_idx::CLAVICLE_R],
            upper_arm_r: bones[bone_idx::UPPER_ARM_R],
            forearm_r: bones[bone_idx::FOREARM_R],
            hand_r: bones[bone_idx::HAND_R],
            thigh_l: bones[bone_idx::THIGH_L],
            shin_l: bones[bone_idx::SHIN_L],
            foot_l: bones[bone_idx::FOOT_L],
            toe_l: bones[bone_idx::TOE_L],
            thigh_r: bones[bone_idx::THIGH_R],
            shin_r: bones[bone_idx::SHIN_R],
            foot_r: bones[bone_idx::FOOT_R],
            toe_r: bones[bone_idx::TOE_R],
            tail_01: bones[bone_idx::TAIL_01],
            tail_02: bones[bone_idx::TAIL_02],
            ear_l: bones[bone_idx::EAR_L],
            ear_r: bones[bone_idx::EAR_R],
            reserved_26: bones[bone_idx::RESERVED_26],
            reserved_27: bones[bone_idx::RESERVED_27],
            joints: vec![
                j_pelvis_spine_01,
                j_spine_01_spine_02,
                j_spine_02_spine_03,
                j_spine_03_neck,
                j_neck_head,
                j_spine_03_clavicle_l,
                j_clavicle_l_upper_arm_l,
                j_upper_arm_l_forearm_l,
                j_forearm_l_hand_l,
                j_spine_03_clavicle_r,
                j_clavicle_r_upper_arm_r,
                j_upper_arm_r_forearm_r,
                j_forearm_r_hand_r,
                j_pelvis_thigh_l,
                j_thigh_l_shin_l,
                j_shin_l_foot_l,
                j_foot_l_toe_l,
                j_pelvis_thigh_r,
                j_thigh_r_shin_r,
                j_shin_r_foot_r,
                j_foot_r_toe_r,
                j_pelvis_tail_01,
                j_tail_01_tail_02,
                j_head_ear_l,
                j_head_ear_r,
                j_reserved_25,
                j_reserved_26,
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
                CombatMove::PunchLHeavy | CombatMove::PunchRHeavy => ClipId::PunchL, // Use PunchL for heavy punches
                CombatMove::ChargeWindup | CombatMove::ChargedPunch => ClipId::ChargePunch,
                CombatMove::Headbutt => ClipId::Headbutt,
                CombatMove::Kick => ClipId::Kick,
                CombatMove::Dropkick => ClipId::Dropkick,
                CombatMove::ThrowF
                | CombatMove::ThrowB
                | CombatMove::ThrowU
                | CombatMove::ThrowD => ClipId::Throw,
                CombatMove::CarryOverhead => ClipId::CarryOverhead,
                CombatMove::Throw => ClipId::Throw,
                CombatMove::WakeUpOther => ClipId::WakeUpOther,
                CombatMove::Pummel => ClipId::PunchL, // Use PunchL for pummel
                CombatMove::Parry => ClipId::StunnedLoop, // Use StunnedLoop for parry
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
                BMPlayerState::FlinchFront
                | BMPlayerState::FlinchBack
                | BMPlayerState::FlinchLeft
                | BMPlayerState::FlinchRight
                | BMPlayerState::FlinchFrontLeft
                | BMPlayerState::FlinchFrontRight
                | BMPlayerState::FlinchBackLeft
                | BMPlayerState::FlinchBackRight => (ClipId::StunnedLoop, anim_time),
                BMPlayerState::Stagger
                | BMPlayerState::LaunchFront
                | BMPlayerState::LaunchBack
                | BMPlayerState::LaunchUp
                | BMPlayerState::Tumble => (ClipId::KoSleep, anim_time),
                BMPlayerState::WallSplat | BMPlayerState::GroundBounce => {
                    (ClipId::KoSleep, anim_time)
                }
                BMPlayerState::KoFront | BMPlayerState::KoBack | BMPlayerState::KoSide => {
                    (ClipId::KoSleep, anim_time)
                }
                BMPlayerState::Eliminated | BMPlayerState::Ghost => (ClipId::GhostFloat, anim_time),
                BMPlayerState::Crouching => (ClipId::Idle, anim_time),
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

    pub fn apply_pose_targets(
        rig: &RigHandles,
        impulse_joint_set: &mut ImpulseJointSet,
        pose: &PoseTargets,
        muscle_strength: f32,
    ) {
        Self::apply_pose_targets_inner(rig, impulse_joint_set, pose, muscle_strength);
    }

    fn apply_pose_targets_inner(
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

        let mid_spine = [
            pose.spine[0] * 0.5 + pose.chest[0] * 0.5,
            pose.spine[1] * 0.5 + pose.chest[1] * 0.5,
            pose.spine[2] * 0.5 + pose.chest[2] * 0.5,
        ];

        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::PELVIS_SPINE_01],
            pose.spine,
            1.25,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SPINE_01_SPINE_02],
            mid_spine,
            1.2,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SPINE_02_SPINE_03],
            pose.chest,
            1.05,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::CLAVICLE_L_UPPER_ARM_L],
            pose.shoulder_l,
            0.85,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::UPPER_ARM_L_FOREARM_L],
            pose.elbow_l,
            0.8,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::CLAVICLE_R_UPPER_ARM_R],
            pose.shoulder_r,
            0.85,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::UPPER_ARM_R_FOREARM_R],
            pose.elbow_r,
            0.8,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::PELVIS_THIGH_L],
            pose.hip_l,
            1.0,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::THIGH_L_SHIN_L],
            pose.knee_l,
            0.95,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::PELVIS_THIGH_R],
            pose.hip_r,
            1.0,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::THIGH_R_SHIN_R],
            pose.knee_r,
            0.95,
        );

        // Configure remaining spherical joints (clavicles, tail, ears, neck)
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SPINE_03_CLAVICLE_L],
            [0.0, 0.0, 0.0],
            0.6,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SPINE_03_CLAVICLE_R],
            [0.0, 0.0, 0.0],
            0.6,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::SPINE_03_NECK],
            pose.neck,
            0.70,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::NECK_HEAD],
            pose.head,
            0.80,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::PELVIS_TAIL_01],
            pose.tail_01,
            0.4,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::TAIL_01_TAIL_02],
            pose.tail_02,
            0.3,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::HEAD_EAR_L],
            pose.ear_l,
            0.3,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::HEAD_EAR_R],
            pose.ear_r,
            0.3,
        );

        // Configure remaining revolute joints (wrists, ankles, toes)
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::FOREARM_L_HAND_L],
            pose.wrist_l * 0.5,
            0.4,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::FOREARM_R_HAND_R],
            pose.wrist_r * 0.5,
            0.4,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::SHIN_L_FOOT_L],
            pose.ankle_l * 0.35,
            0.5,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::FOOT_L_TOE_L],
            0.0,
            0.3,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::SHIN_R_FOOT_R],
            pose.ankle_r * 0.35,
            0.5,
        );
        set_revolute(
            impulse_joint_set,
            rig.joints[joint_idx::FOOT_R_TOE_R],
            0.0,
            0.3,
        );

        // Reserved joints (locked)
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::RESERVED_25],
            [0.0, 0.0, 0.0],
            0.0,
        );
        set_spherical(
            impulse_joint_set,
            rig.joints[joint_idx::RESERVED_26],
            [0.0, 0.0, 0.0],
            0.0,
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
                rig.spine_03,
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
            let up: Vector3<f32> = rot * Vector3::new(0.0, 1.0, 0.0);
            let axis = up.cross(&Vector3::y_axis());
            let angle = axis.magnitude().atan2(up.dot(&Vector3::y_axis()));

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
                    let current_fwd: Vector3<f32> = rot * Vector3::new(0.0, 0.0, 1.0);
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
        for &bh in &[rig.spine_03, rig.head] {
            if let Some(b) = rigid_body_set.get_mut(bh) {
                b.apply_impulse(sub, true);
            }
        }
    }
}

/// Foot IK result from 2-raycast ground detection
#[derive(Debug, Clone)]
pub struct FootIKResult {
    pub enabled: bool,
    pub target_position: Vector3<f32>,
    pub target_rotation: UnitQuaternion<f32>,
    pub ground_normal: Vector3<f32>,
}

/// Compute foot IK using 2 raycasts (heel + toe) per foot
pub fn compute_foot_ik(
    rig: &RigHandles,
    rigid_body_set: &RigidBodySet,
    query_pipeline: &QueryPipeline,
    collider_set: &ColliderSet,
    foot: Foot,
) -> FootIKResult {
    let foot_idx = match foot {
        Foot::Left => bone_idx::FOOT_L,
        Foot::Right => bone_idx::FOOT_R,
    };
    let ankle_idx = match foot {
        Foot::Left => bone_idx::SHIN_L,
        Foot::Right => bone_idx::SHIN_R,
    };

    let _foot_pos = rigid_body_set
        .get(rig.bones[foot_idx])
        .map(|b| *b.translation())
        .unwrap_or(Vector3::zeros());

    let ankle_pos = rigid_body_set
        .get(rig.bones[ankle_idx])
        .map(|b| *b.translation())
        .unwrap_or(Vector3::zeros());

    // Raycast from heel (ankle slightly down + inward)
    let heel_ray = Ray::new(
        Point3::from(ankle_pos + Vector3::new(0.0, 0.15, 0.07)),
        Vector3::new(0.0, -1.0, 0.0),
    );

    // Raycast from toe (ankle slightly down + forward)
    let toe_ray = Ray::new(
        Point3::from(ankle_pos + Vector3::new(0.0, 0.15, -0.07)),
        Vector3::new(0.0, -1.0, 0.0),
    );

    let filter = QueryFilter::default().exclude_sensors();

    let heel_hit = query_pipeline.cast_ray_and_get_normal(
        rigid_body_set,
        collider_set,
        &heel_ray,
        2.0,
        true,
        filter,
    );

    let toe_hit = query_pipeline.cast_ray_and_get_normal(
        rigid_body_set,
        collider_set,
        &toe_ray,
        2.0,
        true,
        filter,
    );

    match (heel_hit, toe_hit) {
        (Some((_, heel_hit_data)), Some((_, toe_hit_data))) => {
            let heel_point = heel_ray.point_at(heel_hit_data.time_of_impact);
            let toe_point = toe_ray.point_at(toe_hit_data.time_of_impact);

            // Target position = average of two hit points
            let target_position = (heel_point.coords + toe_point.coords) * 0.5;

            // Average ground normal
            let ground_normal = (heel_hit_data.normal + toe_hit_data.normal).normalize();

            // Target rotation aligns with ground normal
            let up = Vector3::new(0.0, 1.0, 0.0);
            let target_rotation = if (ground_normal - up).magnitude() < 0.001 {
                UnitQuaternion::identity()
            } else {
                let axis = ground_normal.cross(&up);
                if axis.magnitude() < 0.001 {
                    UnitQuaternion::identity()
                } else {
                    UnitQuaternion::from_axis_angle(
                        &Unit::new_normalize(axis),
                        ground_normal
                            .dot(&up)
                            .acos()
                            .clamp(0.0, std::f32::consts::PI),
                    )
                }
            };

            FootIKResult {
                enabled: true,
                target_position,
                target_rotation,
                ground_normal,
            }
        }
        (Some((_, heel_hit_data)), None) => {
            let heel_point = heel_ray.point_at(heel_hit_data.time_of_impact);
            FootIKResult {
                enabled: true,
                target_position: heel_point.coords,
                target_rotation: UnitQuaternion::identity(),
                ground_normal: heel_hit_data.normal,
            }
        }
        (None, Some((_, toe_hit_data))) => {
            let toe_point = toe_ray.point_at(toe_hit_data.time_of_impact);
            FootIKResult {
                enabled: true,
                target_position: toe_point.coords,
                target_rotation: UnitQuaternion::identity(),
                ground_normal: toe_hit_data.normal,
            }
        }
        (None, None) => FootIKResult {
            enabled: false,
            target_position: Vector3::zeros(),
            target_rotation: UnitQuaternion::identity(),
            ground_normal: *Vector3::y_axis(),
        },
    }
}

/// Foot selector
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Foot {
    Left,
    Right,
}

/// Angular distance (radians) between two unit quaternions, treating `q` and
/// `-q` as the same rotation.
fn quat_angle(a: UnitQuaternion<f32>, b: UnitQuaternion<f32>) -> f32 {
    let dot = a.coords.dot(&b.coords).abs().clamp(0.0, 1.0);
    2.0 * dot.acos()
}

/// Result of gesture verification for a single animation clip.
#[derive(Debug, Clone)]
pub struct GestureReport {
    pub clip: ClipId,
    /// Per-bone max angular displacement (radians) across the clip, relative to
    /// the clip's first frame (rest pose).
    pub bone_motion: [f32; RIG_BONE_COUNT],
}

/// Validates that an animation clip moves the expected body parts (gesture
/// distinctness) so punches use arms, kicks use legs, headbutts use the head,
/// grabs use hands, etc.
pub struct GestureValidator;

const GESTURE_SAMPLES: usize = 12;

impl GestureValidator {
    /// Sample `clip` across its duration and return, for each bone, the maximum
    /// angular displacement (radians) from the clip's first (rest) frame.
    pub fn bone_motion(clip: ClipId) -> [f32; RIG_BONE_COUNT] {
        let c = get_clip(clip);
        let duration = c.duration_sec();
        let mut max_motion = [0.0f32; RIG_BONE_COUNT];
        let mut rest: Option<[UnitQuaternion<f32>; RIG_BONE_COUNT]> = None;
        for i in 0..=GESTURE_SAMPLES {
            let t = duration * (i as f32 / GESTURE_SAMPLES as f32);
            let quats = sample_clip_quats(clip, t);
            if let Some(p) = &rest {
                for b in 0..RIG_BONE_COUNT {
                    let delta = quat_angle(quats[b], p[b]);
                    if delta > max_motion[b] {
                        max_motion[b] = delta;
                    }
                }
            } else {
                rest = Some(quats);
            }
        }
        max_motion
    }

    /// Build a full `GestureReport` for `clip`.
    pub fn validate(clip: ClipId) -> GestureReport {
        GestureReport {
            clip,
            bone_motion: Self::bone_motion(clip),
        }
    }
}

/// Convenience: sum of motion over a set of bone indices.
pub fn bone_group_motion(report: &GestureReport, indices: &[usize]) -> f32 {
    indices.iter().map(|&b| report.bone_motion[b]).sum::<f32>()
}
