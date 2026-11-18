use nalgebra::{Point3, Vector3};
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
pub struct RigHandles {
    pub torso: RigidBodyHandle,
    pub head: RigidBodyHandle,
    pub left_arm: RigidBodyHandle,
    pub right_arm: RigidBodyHandle,
    pub left_foot: RigidBodyHandle,
    pub right_foot: RigidBodyHandle,
    pub joints: Vec<ImpulseJointHandle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerPhysics {
    pub body_handle: RigidBodyHandle,
    pub collider_handle: ColliderHandle,
    pub rig: RigHandles,
    pub state: bm_protocol::BMPlayerState,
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
    pub is_grounded: bool,
    pub jump_cooldown: f32,
    pub dash_cooldown: f32,
    pub skill_cooldown: f32,
    pub mash_accumulator: f32,
    pub stun_timer: f32,
    pub recovery_timer: f32,
    pub ledge_grab_state: LedgeGrabState,
    pub ledge_contact_normal: Option<Vector3<f32>>,
    pub ledge_contact_point: Option<Vector3<f32>>,
    pub held_item: Option<(Uuid, ImpulseJointHandle)>,
    pub upright_correction: f32,
    pub original_scale: Option<f32>,
    pub last_look_yaw: f32,
}

pub struct RigBuilder;

impl RigBuilder {
    pub fn create(
        rigid_body_set: &mut RigidBodySet,
        collider_set: &mut ColliderSet,
        impulse_joint_set: &mut ImpulseJointSet,
        position: Vector3<f32>,
    ) -> RigHandles {
        let torso_pos = position;
        let head_pos = torso_pos + Vector3::new(0.0, 0.9, 0.0);
        let left_arm_pos = torso_pos + Vector3::new(-0.6, 0.3, 0.0);
        let right_arm_pos = torso_pos + Vector3::new(0.6, 0.3, 0.0);
        let left_foot_pos = torso_pos + Vector3::new(-0.3, -0.9, 0.0);
        let right_foot_pos = torso_pos + Vector3::new(0.3, -0.9, 0.0);

        let torso_body = RigidBodyBuilder::dynamic()
            .translation(torso_pos)
            .can_sleep(false)
            .ccd_enabled(true)
            .linear_damping(0.5)
            .angular_damping(1.0)
            .build();
        let torso_handle = rigid_body_set.insert(torso_body);
        let torso_collider = ColliderBuilder::capsule_y(
            PLAYER_CAPSULE_HALF_HEIGHT * 0.7,
            PLAYER_CAPSULE_RADIUS * 0.8,
        )
        .friction(0.5)
        .restitution(0.38)
        .density(1.0)
        .active_events(ActiveEvents::CONTACT_FORCE_EVENTS)
        .build();
        collider_set.insert_with_parent(torso_collider, torso_handle, rigid_body_set);

        let head_body = RigidBodyBuilder::dynamic()
            .translation(head_pos)
            .can_sleep(false)
            .ccd_enabled(true)
            .linear_damping(0.5)
            .angular_damping(1.0)
            .build();
        let head_handle = rigid_body_set.insert(head_body);
        let head_collider = ColliderBuilder::ball(0.35)
            .friction(0.5)
            .restitution(0.38)
            .density(0.8)
            .build();
        collider_set.insert_with_parent(head_collider, head_handle, rigid_body_set);

        let left_arm_body = RigidBodyBuilder::dynamic()
            .translation(left_arm_pos)
            .can_sleep(false)
            .ccd_enabled(true)
            .linear_damping(0.5)
            .angular_damping(1.0)
            .build();
        let left_arm_handle = rigid_body_set.insert(left_arm_body);
        let left_arm_collider = ColliderBuilder::capsule_x(0.15, 0.15)
            .friction(0.5)
            .restitution(0.3)
            .density(0.5)
            .build();
        collider_set.insert_with_parent(left_arm_collider, left_arm_handle, rigid_body_set);

        let right_arm_body = RigidBodyBuilder::dynamic()
            .translation(right_arm_pos)
            .can_sleep(false)
            .ccd_enabled(true)
            .linear_damping(0.5)
            .angular_damping(1.0)
            .build();
        let right_arm_handle = rigid_body_set.insert(right_arm_body);
        let right_arm_collider = ColliderBuilder::capsule_x(0.15, 0.15)
            .friction(0.5)
            .restitution(0.3)
            .density(0.5)
            .build();
        collider_set.insert_with_parent(right_arm_collider, right_arm_handle, rigid_body_set);

        let left_foot_body = RigidBodyBuilder::dynamic()
            .translation(left_foot_pos)
            .can_sleep(false)
            .ccd_enabled(true)
            .linear_damping(0.5)
            .angular_damping(1.0)
            .build();
        let left_foot_handle = rigid_body_set.insert(left_foot_body);
        let left_foot_collider = ColliderBuilder::capsule_y(0.1, 0.15)
            .friction(0.6)
            .restitution(0.2)
            .density(0.5)
            .build();
        collider_set.insert_with_parent(left_foot_collider, left_foot_handle, rigid_body_set);

        let right_foot_body = RigidBodyBuilder::dynamic()
            .translation(right_foot_pos)
            .can_sleep(false)
            .ccd_enabled(true)
            .linear_damping(0.5)
            .angular_damping(1.0)
            .build();
        let right_foot_handle = rigid_body_set.insert(right_foot_body);
        let right_foot_collider = ColliderBuilder::capsule_y(0.1, 0.15)
            .friction(0.6)
            .restitution(0.2)
            .density(0.5)
            .build();
        collider_set.insert_with_parent(right_foot_collider, right_foot_handle, rigid_body_set);

        let head_joint = SphericalJointBuilder::new()
            .local_anchor1(Point3::new(0.0, 0.4, 0.0))
            .local_anchor2(Point3::new(0.0, -0.35, 0.0))
            .build();
        let head_joint_handle =
            impulse_joint_set.insert(torso_handle, head_handle, head_joint, true);

        let left_arm_joint = SphericalJointBuilder::new()
            .local_anchor1(Point3::new(-0.4, 0.2, 0.0))
            .local_anchor2(Point3::new(0.15, 0.0, 0.0))
            .build();
        let left_arm_joint_handle =
            impulse_joint_set.insert(torso_handle, left_arm_handle, left_arm_joint, true);

        let right_arm_joint = SphericalJointBuilder::new()
            .local_anchor1(Point3::new(0.4, 0.2, 0.0))
            .local_anchor2(Point3::new(-0.15, 0.0, 0.0))
            .build();
        let right_arm_joint_handle =
            impulse_joint_set.insert(torso_handle, right_arm_handle, right_arm_joint, true);

        let left_foot_joint = SphericalJointBuilder::new()
            .local_anchor1(Point3::new(-0.2, -0.4, 0.0))
            .local_anchor2(Point3::new(0.0, 0.1, 0.0))
            .build();
        let left_foot_joint_handle =
            impulse_joint_set.insert(torso_handle, left_foot_handle, left_foot_joint, true);

        let right_foot_joint = SphericalJointBuilder::new()
            .local_anchor1(Point3::new(0.2, -0.4, 0.0))
            .local_anchor2(Point3::new(0.0, 0.1, 0.0))
            .build();
        let right_foot_joint_handle =
            impulse_joint_set.insert(torso_handle, right_foot_handle, right_foot_joint, true);

        RigHandles {
            torso: torso_handle,
            head: head_handle,
            left_arm: left_arm_handle,
            right_arm: right_arm_handle,
            left_foot: left_foot_handle,
            right_foot: right_foot_handle,
            joints: vec![
                head_joint_handle,
                left_arm_joint_handle,
                right_arm_joint_handle,
                left_foot_joint_handle,
                right_foot_joint_handle,
            ],
        }
    }

    pub fn get_rig_poses(rig: &RigHandles, rigid_body_set: &RigidBodySet) -> Vec<[f32; 4]> {
        let mut poses = Vec::with_capacity(6);
        for &h in &[
            rig.torso,
            rig.head,
            rig.left_arm,
            rig.right_arm,
            rig.left_foot,
            rig.right_foot,
        ] {
            if let Some(b) = rigid_body_set.get(h) {
                let r = b.rotation();
                poses.push([r.i, r.j, r.k, r.w]);
            } else {
                poses.push([0.0, 0.0, 0.0, 1.0]);
            }
        }
        poses
    }

    pub fn apply_pd_upright(
        torso_handle: RigidBodyHandle,
        rigid_body_set: &mut RigidBodySet,
        upright_correction: f32,
        is_grounded: bool,
        fixed_timestep: f32,
    ) {
        if upright_correction <= 0.1 {
            return;
        }

        if let Some(torso) = rigid_body_set.get_mut(torso_handle) {
            let rot = *torso.rotation();
            let up = rot * Vector3::new(0.0, 1.0, 0.0);
            let axis = up.cross(&Vector3::new(0.0, 1.0, 0.0));
            let angle = up.angle(&Vector3::new(0.0, 1.0, 0.0));

            if angle > 0.01 && axis.magnitude_squared() > 0.001 {
                let kp = 8.0 * upright_correction;
                let kd = 1.5 * upright_correction;
                let angular_vel = torso.angvel();
                let torque = axis.normalize() * (kp * angle)
                    - Vector3::new(angular_vel.x, angular_vel.y, angular_vel.z) * kd;
                torso.apply_torque_impulse(torque * fixed_timestep, true);
            }

            let linvel = torso.linvel();
            if linvel.y < -0.5 && is_grounded {
                let bounce = Vector3::new(0.0, -linvel.y * 0.38, 0.0);
                torso.apply_impulse(bounce, true);
            }
        }
    }
}
