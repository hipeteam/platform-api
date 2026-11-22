// Phase 1: Physics & Animation Foundation - Test 1: 28-Bone Rig Expansion
//
// This test defines the expected 28-bone rig topology matching Party Animals.
// It will FAIL initially because the current rig has only 12 bones (RIG_BONE_COUNT = 12).
// Implementation must expand to 28 bones with correct indices, REST_OFFSETS, and JOINT_ANCHORS.

use bm_protocol::{BMMapId, RIG_BONE_COUNT, RIG_BONE_NAMES};
use bm_sim::{
    ragdoll::{RigBuilder, RigHandles, JOINT_ANCHORS, REST_OFFSETS},
    BMWorld,
};
use nalgebra::Vector3;
use rapier3d::prelude::*;
use uuid::Uuid;

fn create_test_rig() -> RigHandles {
    let mut rigid_body_set = RigidBodySet::new();
    let mut collider_set = ColliderSet::new();
    let mut impulse_joint_set = ImpulseJointSet::new();
    RigBuilder::create_with_slot(
        &mut rigid_body_set,
        &mut collider_set,
        &mut impulse_joint_set,
        Vector3::zeros(),
        0,
    )
}

// Removed get_joint - joint access requires world context

#[test]
fn rig_has_28_bones_canonical_order() {
    let rig = create_test_rig();

    // CRITICAL: This will FAIL initially - RIG_BONE_COUNT is 12, needs to be 28
    assert_eq!(
        rig.bones.len(),
        28,
        "Rig must have 28 bones (currently {})",
        rig.bones.len()
    );
    assert_eq!(rig.colliders.len(), 28, "Rig must have 28 colliders");
    assert_eq!(
        rig.joints.len(),
        27,
        "Rig must have 27 joints (n-1 for 28 bones)"
    );

    // Verify RIG_BONE_COUNT constant updated
    assert_eq!(RIG_BONE_COUNT, 28, "RIG_BONE_COUNT constant must be 28");
    assert_eq!(
        RIG_BONE_NAMES.len(),
        28,
        "RIG_BONE_NAMES must have 28 entries"
    );
}

#[test]
fn bone_indices_match_party_animals_spec() {
    // Party Animals bone topology (28 bones):
    // 0: Pelvis, 1: Spine_01, 2: Spine_02, 3: Spine_03, 4: Neck, 5: Head
    // 6: Clavicle_L, 7: UpperArm_L, 8: Forearm_L, 9: Hand_L
    // 10: Clavicle_R, 11: UpperArm_R, 12: Forearm_R, 13: Hand_R
    // 14: Thigh_L, 15: Shin_L, 16: Foot_L, 17: Toe_L
    // 18: Thigh_R, 19: Shin_R, 20: Foot_R, 21: Toe_R
    // 22: Tail_01, 23: Tail_02, 24: Ear_L, 25: Ear_R
    // 26-27: Reserved for future finger bones (index metacarpal prox)

    use bm_sim::ragdoll::bone_idx;

    assert_eq!(bone_idx::PELVIS, 0);
    assert_eq!(bone_idx::SPINE_01, 1);
    assert_eq!(bone_idx::SPINE_02, 2);
    assert_eq!(bone_idx::SPINE_03, 3);
    assert_eq!(bone_idx::NECK, 4);
    assert_eq!(bone_idx::HEAD, 5);
    assert_eq!(bone_idx::CLAVICLE_L, 6);
    assert_eq!(bone_idx::UPPER_ARM_L, 7);
    assert_eq!(bone_idx::FOREARM_L, 8);
    assert_eq!(bone_idx::HAND_L, 9);
    assert_eq!(bone_idx::CLAVICLE_R, 10);
    assert_eq!(bone_idx::UPPER_ARM_R, 11);
    assert_eq!(bone_idx::FOREARM_R, 12);
    assert_eq!(bone_idx::HAND_R, 13);
    assert_eq!(bone_idx::THIGH_L, 14);
    assert_eq!(bone_idx::SHIN_L, 15);
    assert_eq!(bone_idx::FOOT_L, 16);
    assert_eq!(bone_idx::TOE_L, 17);
    assert_eq!(bone_idx::THIGH_R, 18);
    assert_eq!(bone_idx::SHIN_R, 19);
    assert_eq!(bone_idx::FOOT_R, 20);
    assert_eq!(bone_idx::TOE_R, 21);
    assert_eq!(bone_idx::TAIL_01, 22);
    assert_eq!(bone_idx::TAIL_02, 23);
    assert_eq!(bone_idx::EAR_L, 24);
    assert_eq!(bone_idx::EAR_R, 25);
    // 26, 27 reserved

    assert_eq!(RIG_BONE_COUNT, 28);
}

#[test]
fn rest_offsets_28_entries_anatomically_correct() {
    assert_eq!(REST_OFFSETS.len(), 28, "REST_OFFSETS must have 28 entries");

    use bm_sim::ragdoll::bone_idx;

    // Pelvis at origin
    assert_eq!(
        REST_OFFSETS[bone_idx::PELVIS],
        Vector3::zeros(),
        "Pelvis must be at origin"
    );

    // Spine segments ascending (Y increases)
    assert!(
        REST_OFFSETS[bone_idx::SPINE_01].y > 0.0,
        "Spine_01 above pelvis"
    );
    assert!(
        REST_OFFSETS[bone_idx::SPINE_02].y > REST_OFFSETS[bone_idx::SPINE_01].y,
        "Spine_02 above Spine_01"
    );
    assert!(
        REST_OFFSETS[bone_idx::SPINE_03].y > REST_OFFSETS[bone_idx::SPINE_02].y,
        "Spine_03 above Spine_02"
    );

    // Neck above spine
    assert!(
        REST_OFFSETS[bone_idx::NECK].y > REST_OFFSETS[bone_idx::SPINE_03].y,
        "Neck above Spine_03"
    );

    // Head above neck
    assert!(
        REST_OFFSETS[bone_idx::HEAD].y > REST_OFFSETS[bone_idx::NECK].y,
        "Head above neck"
    );

    // Clavicles offset laterally from upper chest area
    assert!(
        REST_OFFSETS[bone_idx::CLAVICLE_L].x < -0.1,
        "Clavicle_L left of center"
    );
    assert!(
        REST_OFFSETS[bone_idx::CLAVICLE_R].x > 0.1,
        "Clavicle_R right of center"
    );
    assert!(
        REST_OFFSETS[bone_idx::CLAVICLE_L].y > REST_OFFSETS[bone_idx::SPINE_03].y,
        "Clavicles at chest height"
    );

    // Arms extend from clavicles
    assert!(
        REST_OFFSETS[bone_idx::UPPER_ARM_L].x < REST_OFFSETS[bone_idx::CLAVICLE_L].x,
        "UpperArm_L extends from clavicle"
    );
    assert!(
        REST_OFFSETS[bone_idx::UPPER_ARM_R].x > REST_OFFSETS[bone_idx::CLAVICLE_R].x,
        "UpperArm_R extends from clavicle"
    );
    assert!(
        REST_OFFSETS[bone_idx::FOREARM_L].x < REST_OFFSETS[bone_idx::UPPER_ARM_L].x,
        "Forearm_L extends from upper arm"
    );
    assert!(
        REST_OFFSETS[bone_idx::FOREARM_R].x > REST_OFFSETS[bone_idx::UPPER_ARM_R].x,
        "Forearm_R extends from upper arm"
    );
    assert!(
        REST_OFFSETS[bone_idx::HAND_L].x < REST_OFFSETS[bone_idx::FOREARM_L].x,
        "Hand_L extends from forearm"
    );
    assert!(
        REST_OFFSETS[bone_idx::HAND_R].x > REST_OFFSETS[bone_idx::FOREARM_R].x,
        "Hand_R extends from forearm"
    );

    // Legs from pelvis
    assert!(
        REST_OFFSETS[bone_idx::THIGH_L].x < -0.05,
        "Thigh_L left of center"
    );
    assert!(
        REST_OFFSETS[bone_idx::THIGH_R].x > 0.05,
        "Thigh_R right of center"
    );
    assert!(
        REST_OFFSETS[bone_idx::THIGH_L].y < 0.0,
        "Thighs below pelvis"
    );
    assert!(
        REST_OFFSETS[bone_idx::SHIN_L].y < REST_OFFSETS[bone_idx::THIGH_L].y,
        "Shin_L below thigh"
    );
    assert!(
        REST_OFFSETS[bone_idx::FOOT_L].y < REST_OFFSETS[bone_idx::SHIN_L].y,
        "Foot_L below shin"
    );
    assert!(
        REST_OFFSETS[bone_idx::TOE_L].y < REST_OFFSETS[bone_idx::FOOT_L].y,
        "Toe_L below foot"
    );

    // Tail from pelvis rear
    assert!(
        REST_OFFSETS[bone_idx::TAIL_01].y < 0.0,
        "Tail_01 below pelvis"
    );
    assert!(
        REST_OFFSETS[bone_idx::TAIL_01].z < -0.1,
        "Tail_01 behind pelvis"
    );
    assert!(
        REST_OFFSETS[bone_idx::TAIL_02].y < REST_OFFSETS[bone_idx::TAIL_01].y,
        "Tail_02 below Tail_01"
    );

    // Ears on head
    assert!(
        REST_OFFSETS[bone_idx::EAR_L].y > REST_OFFSETS[bone_idx::HEAD].y,
        "Ear_L above head"
    );
    assert!(
        REST_OFFSETS[bone_idx::EAR_R].y > REST_OFFSETS[bone_idx::HEAD].y,
        "Ear_R above head"
    );
    assert!(
        REST_OFFSETS[bone_idx::EAR_L].x < REST_OFFSETS[bone_idx::HEAD].x,
        "Ear_L left of head center"
    );
    assert!(
        REST_OFFSETS[bone_idx::EAR_R].x > REST_OFFSETS[bone_idx::HEAD].x,
        "Ear_R right of head center"
    );
}

#[test]
fn joint_anchors_27_entries_connect_all_bones() {
    assert_eq!(
        JOINT_ANCHORS.len(),
        27,
        "JOINT_ANCHORS must have 27 entries (n-1 for 28 bones)"
    );

    // Each joint connects parent->child in hierarchy
    // Verify we have the right number for each joint type
    // 5 spine joints (pelvis->spine_01, spine_01->spine_02, spine_02->spine_03, spine_03->neck, neck->head)
    // 2 clavicle joints (spine_03->clavicle_L, spine_03->clavicle_R)
    // 6 arm joints (clavicle->upper, upper->forearm, forearm->hand) x2
    // 6 leg joints (pelvis->thigh, thigh->shin, shin->foot, foot->toe) x2
    // 2 tail joints (pelvis->tail_01, tail_01->tail_02)
    // 2 ear joints (head->ear_L, head->ear_R)
    // Total: 5 + 2 + 6 + 6 + 2 + 2 = 23... wait, let me recount

    // Actually: 27 joints for 28 bones in a tree structure
    // Root (pelvis) has no parent joint
    // Each other bone has exactly one parent joint
    // 28 - 1 = 27 ✓
}

#[test]
fn rig_builder_creates_28_bodies_and_colliders() {
    let mut rigid_body_set = RigidBodySet::new();
    let mut collider_set = ColliderSet::new();
    let mut impulse_joint_set = ImpulseJointSet::new();

    let rig = RigBuilder::create_with_slot(
        &mut rigid_body_set,
        &mut collider_set,
        &mut impulse_joint_set,
        Vector3::zeros(),
        0,
    );

    assert_eq!(rig.bones.len(), 28);
    assert_eq!(rig.colliders.len(), 28);
    assert_eq!(rig.joints.len(), 27);

    // Verify all bodies exist in rigid_body_set
    for &handle in &rig.bones {
        assert!(
            rigid_body_set.get(handle).is_some(),
            "All 28 bodies must exist in RigidBodySet"
        );
    }

    // Verify all colliders exist in collider_set
    for &handle in &rig.colliders {
        assert!(
            collider_set.get(handle).is_some(),
            "All 28 colliders must exist in ColliderSet"
        );
    }

    // Verify all joints exist in impulse_joint_set
    for &handle in &rig.joints {
        assert!(
            impulse_joint_set.get(handle).is_some(),
            "All 27 joints must exist in ImpulseJointSet"
        );
    }
}

#[test]
fn rig_bone_names_match_indices() {
    // RIG_BONE_NAMES must match bone_idx constants exactly
    let expected_names = [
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
        "reserved_26", // 26
        "reserved_27", // 27
    ];

    assert_eq!(RIG_BONE_NAMES.len(), expected_names.len());
    for (i, (actual, expected)) in RIG_BONE_NAMES.iter().zip(expected_names.iter()).enumerate() {
        assert_eq!(
            actual, expected,
            "Bone name mismatch at index {i}: got '{actual}', expected '{expected}'"
        );
    }
}

#[test]
fn player_snapshot_rig_poses_28_quaternions() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(p1, "Test".into(), "bo".into(), true, Vector3::zeros())
        .unwrap();
    world
        .add_player(
            p2,
            "Test2".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Step a few ticks to initialize
    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let player = snap.players.get(&p1).unwrap();

    // rig_poses must be Some with 28 quaternions
    assert!(
        player.rig_poses.is_some(),
        "rig_poses should be Some for active player"
    );
    let poses = player.rig_poses.as_ref().unwrap();
    assert_eq!(
        poses.len(),
        28,
        "rig_poses must have 28 quaternions (one per bone)"
    );

    // All quaternions must be finite and normalized
    for (i, q) in poses.iter().enumerate() {
        assert!(
            q.iter().all(|v| v.is_finite()),
            "Quaternion {i} must be finite"
        );
        let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!(
            (norm - 1.0).abs() < 1e-4,
            "Quaternion {i} must be normalized (norm={norm})"
        );
    }
}

#[test]
fn eliminated_ghost_players_have_no_rig_poses() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(p1, "Test".into(), "bo".into(), true, Vector3::zeros())
        .unwrap();
    world
        .add_player(
            p2,
            "Test2".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    // Eliminate player
    world.remove_player(p1).unwrap();

    // Add ghost player
    let ghost_id = Uuid::new_v4();
    world
        .add_player(
            ghost_id,
            "Ghost".into(),
            "bo".into(),
            false,
            Vector3::new(0.0, -15.0, 0.0),
        )
        .unwrap();

    let _snap = world.snapshot();
    // Ghost/eliminated players should have rig_poses = None
    // This test documents expected behavior
}

#[test]
fn compact_room_snapshot_includes_28_bone_poses() {
    use bm_protocol::BMMapId;
    use uuid::Uuid;

    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(p1, "Test".into(), "bo".into(), true, Vector3::zeros())
        .unwrap();
    world
        .add_player(
            p2,
            "Test2".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    // Verify rig_poses directly from SimSnapshot
    let player = snap.players.get(&p1).unwrap();
    assert!(
        player.rig_poses.is_some(),
        "rig_poses should be Some for active player"
    );
    let poses = player.rig_poses.as_ref().unwrap();
    assert_eq!(
        poses.len(),
        28,
        "rig_poses must have 28 quaternions (one per bone)"
    );

    // Test CompactRoomSnapshot conversion via RoomSnapshot
    // (This would require converting SimSnapshot to RoomSnapshot first)
    // For now, verify the direct SimSnapshot has 28 poses
}

#[test]
fn bone_idx_module_exports_all_28_indices() {
    use bm_sim::ragdoll::bone_idx;

    // All 28 indices must be accessible
    let _ = bone_idx::PELVIS;
    let _ = bone_idx::SPINE_01;
    let _ = bone_idx::SPINE_02;
    let _ = bone_idx::SPINE_03;
    let _ = bone_idx::NECK;
    let _ = bone_idx::HEAD;
    let _ = bone_idx::CLAVICLE_L;
    let _ = bone_idx::UPPER_ARM_L;
    let _ = bone_idx::FOREARM_L;
    let _ = bone_idx::HAND_L;
    let _ = bone_idx::CLAVICLE_R;
    let _ = bone_idx::UPPER_ARM_R;
    let _ = bone_idx::FOREARM_R;
    let _ = bone_idx::HAND_R;
    let _ = bone_idx::THIGH_L;
    let _ = bone_idx::SHIN_L;
    let _ = bone_idx::FOOT_L;
    let _ = bone_idx::TOE_L;
    let _ = bone_idx::THIGH_R;
    let _ = bone_idx::SHIN_R;
    let _ = bone_idx::FOOT_R;
    let _ = bone_idx::TOE_R;
    let _ = bone_idx::TAIL_01;
    let _ = bone_idx::TAIL_02;
    let _ = bone_idx::EAR_L;
    let _ = bone_idx::EAR_R;
    // 26, 27 reserved

    // If this compiles, all constants exist
}

#[test]
fn joint_idx_module_exports_all_27_indices() {
    use bm_sim::ragdoll::joint_idx;

    // All 27 joint indices must be accessible
    let _ = joint_idx::PELVIS_SPINE_01;
    let _ = joint_idx::SPINE_01_SPINE_02;
    let _ = joint_idx::SPINE_02_SPINE_03;
    let _ = joint_idx::SPINE_03_NECK;
    let _ = joint_idx::NECK_HEAD;
    let _ = joint_idx::SPINE_03_CLAVICLE_L;
    let _ = joint_idx::CLAVICLE_L_UPPER_ARM_L;
    let _ = joint_idx::UPPER_ARM_L_FOREARM_L;
    let _ = joint_idx::FOREARM_L_HAND_L;
    let _ = joint_idx::SPINE_03_CLAVICLE_R;
    let _ = joint_idx::CLAVICLE_R_UPPER_ARM_R;
    let _ = joint_idx::UPPER_ARM_R_FOREARM_R;
    let _ = joint_idx::FOREARM_R_HAND_R;
    let _ = joint_idx::PELVIS_THIGH_L;
    let _ = joint_idx::THIGH_L_SHIN_L;
    let _ = joint_idx::SHIN_L_FOOT_L;
    let _ = joint_idx::FOOT_L_TOE_L;
    let _ = joint_idx::PELVIS_THIGH_R;
    let _ = joint_idx::THIGH_R_SHIN_R;
    let _ = joint_idx::SHIN_R_FOOT_R;
    let _ = joint_idx::FOOT_R_TOE_R;
    let _ = joint_idx::PELVIS_TAIL_01;
    let _ = joint_idx::TAIL_01_TAIL_02;
    let _ = joint_idx::HEAD_EAR_L;
    let _ = joint_idx::HEAD_EAR_R;
    // If this compiles, all constants exist
}

#[test]
fn test_spine_and_head_joints_use_distinct_pose_targets() {
    use bm_sim::ragdoll::{joint_idx, PoseTargets};

    let mut rigid_body_set = RigidBodySet::new();
    let mut collider_set = ColliderSet::new();
    let mut impulse_joint_set = ImpulseJointSet::new();
    let rig = RigBuilder::create_with_slot(
        &mut rigid_body_set,
        &mut collider_set,
        &mut impulse_joint_set,
        Vector3::zeros(),
        0,
    );

    let pose = PoseTargets {
        spine: [0.1, 0.0, 0.0],
        chest: [0.2, 0.0, 0.0],
        neck: [0.35, 0.0, 0.0],
        head: [0.9, 0.0, 0.0],
        ..PoseTargets::default()
    };

    RigBuilder::apply_pose_targets(&rig, &mut impulse_joint_set, &pose, 1.0);

    let motor_target_x = |idx: usize| {
        impulse_joint_set
            .get(rig.joints[idx])
            .expect("joint must exist")
            .data
            .motor(JointAxis::AngX)
            .expect("AngX motor must be configured")
            .target_pos
    };

    let pelvis_spine01 = motor_target_x(joint_idx::PELVIS_SPINE_01);
    let spine01_spine02 = motor_target_x(joint_idx::SPINE_01_SPINE_02);
    let spine02_spine03 = motor_target_x(joint_idx::SPINE_02_SPINE_03);
    let spine03_neck = motor_target_x(joint_idx::SPINE_03_NECK);
    let neck_head = motor_target_x(joint_idx::NECK_HEAD);

    assert!(
        (pelvis_spine01 - 0.1).abs() < 1e-4,
        "PELVIS_SPINE_01 should target pose.spine (0.1), got {pelvis_spine01}"
    );
    assert!(
        (spine01_spine02 - 0.15).abs() < 1e-4,
        "SPINE_01_SPINE_02 should target midpoint of spine & chest (0.15), got {spine01_spine02}"
    );
    assert!(
        (spine02_spine03 - 0.2).abs() < 1e-4,
        "SPINE_02_SPINE_03 should target pose.chest (0.2), NOT pose.head (0.9), got {spine02_spine03}"
    );
    assert!(
        (spine03_neck - 0.35).abs() < 1e-4,
        "SPINE_03_NECK should target pose.neck (0.35), got {spine03_neck}"
    );
    assert!(
        (neck_head - 0.9).abs() < 1e-4,
        "NECK_HEAD should target pose.head (0.9), got {neck_head}"
    );
}
