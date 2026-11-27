// Canonical 12-Bone Chibi Active Ragdoll Rig Contract Tests
// Matches `games/bonkimals/maps/rig_spec_12.json` (~1.08m chibi proportions, soles at y = 0.00m).

use bm_protocol::{BMMapId, RIG_BONE_COUNT, RIG_BONE_NAMES};
use bm_sim::{
    ragdoll::{bone_idx, joint_idx, RigBuilder, RigHandles, JOINT_ANCHORS, REST_OFFSETS},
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

#[test]
fn rig_has_12_bones_canonical_order() {
    let rig = create_test_rig();

    assert_eq!(
        rig.bones.len(),
        12,
        "Rig must have 12 Tier-1 gameplay bones"
    );
    assert_eq!(rig.colliders.len(), 12, "Rig must have 12 colliders");
    assert_eq!(
        rig.joints.len(),
        11,
        "Rig must have 11 joints (n-1 for 12 bones)"
    );
    assert_eq!(RIG_BONE_COUNT, 12);
    assert_eq!(RIG_BONE_NAMES.len(), 12);
}

#[test]
fn bone_indices_match_canonical_12_bone_spec() {
    assert_eq!(bone_idx::PELVIS, 0);
    assert_eq!(bone_idx::SPINE, 1);
    assert_eq!(bone_idx::CHEST, 2);
    assert_eq!(bone_idx::HEAD, 3);
    assert_eq!(bone_idx::UPPER_ARM_L, 4);
    assert_eq!(bone_idx::FOREARM_L, 5);
    assert_eq!(bone_idx::UPPER_ARM_R, 6);
    assert_eq!(bone_idx::FOREARM_R, 7);
    assert_eq!(bone_idx::THIGH_L, 8);
    assert_eq!(bone_idx::SHIN_L, 9);
    assert_eq!(bone_idx::THIGH_R, 10);
    assert_eq!(bone_idx::SHIN_R, 11);
}

#[test]
fn rest_offsets_match_chibi_proportions_and_exact_joint_anchors() {
    assert_eq!(REST_OFFSETS.len(), 12);
    assert_eq!(JOINT_ANCHORS.len(), 11);

    assert_eq!(REST_OFFSETS[bone_idx::PELVIS], Vector3::zeros());
    assert!(REST_OFFSETS[bone_idx::SPINE].y > 0.0);
    assert!(REST_OFFSETS[bone_idx::CHEST].y > REST_OFFSETS[bone_idx::SPINE].y);
    assert!(REST_OFFSETS[bone_idx::HEAD].y > REST_OFFSETS[bone_idx::CHEST].y);
    // Chibi scale: head is ~0.52m above pelvis (total height ~1.08m), NOT 2.0m human scale
    assert!(
        REST_OFFSETS[bone_idx::HEAD].y > 0.40 && REST_OFFSETS[bone_idx::HEAD].y < 0.65,
        "Head offset must match chibi proportions: {:?}",
        REST_OFFSETS[bone_idx::HEAD]
    );
    assert!(REST_OFFSETS[bone_idx::UPPER_ARM_L].x < -0.15);
    assert!(REST_OFFSETS[bone_idx::FOREARM_L].x < REST_OFFSETS[bone_idx::UPPER_ARM_L].x);
    assert!(REST_OFFSETS[bone_idx::UPPER_ARM_R].x > 0.15);
    assert!(REST_OFFSETS[bone_idx::FOREARM_R].x > REST_OFFSETS[bone_idx::UPPER_ARM_R].x);
    assert!(REST_OFFSETS[bone_idx::THIGH_L].y < 0.0);
    assert!(REST_OFFSETS[bone_idx::SHIN_L].y < REST_OFFSETS[bone_idx::THIGH_L].y);
    assert!(REST_OFFSETS[bone_idx::SHIN_R].y < REST_OFFSETS[bone_idx::THIGH_R].y);

    // Every joint anchor must match parent_pos + a1 == child_pos + a2 to < 1mm (zero spawn pop)
    let pairs: [(usize, usize, usize); 11] = [
        (joint_idx::PELVIS_SPINE, bone_idx::PELVIS, bone_idx::SPINE),
        (joint_idx::SPINE_CHEST, bone_idx::SPINE, bone_idx::CHEST),
        (joint_idx::CHEST_HEAD, bone_idx::CHEST, bone_idx::HEAD),
        (
            joint_idx::CHEST_UPPER_ARM_L,
            bone_idx::CHEST,
            bone_idx::UPPER_ARM_L,
        ),
        (
            joint_idx::UPPER_ARM_L_FOREARM_L,
            bone_idx::UPPER_ARM_L,
            bone_idx::FOREARM_L,
        ),
        (
            joint_idx::CHEST_UPPER_ARM_R,
            bone_idx::CHEST,
            bone_idx::UPPER_ARM_R,
        ),
        (
            joint_idx::UPPER_ARM_R_FOREARM_R,
            bone_idx::UPPER_ARM_R,
            bone_idx::FOREARM_R,
        ),
        (
            joint_idx::PELVIS_THIGH_L,
            bone_idx::PELVIS,
            bone_idx::THIGH_L,
        ),
        (
            joint_idx::THIGH_L_SHIN_L,
            bone_idx::THIGH_L,
            bone_idx::SHIN_L,
        ),
        (
            joint_idx::PELVIS_THIGH_R,
            bone_idx::PELVIS,
            bone_idx::THIGH_R,
        ),
        (
            joint_idx::THIGH_R_SHIN_R,
            bone_idx::THIGH_R,
            bone_idx::SHIN_R,
        ),
    ];
    for (j_idx, p_idx, c_idx) in pairs {
        let (a1, a2) = JOINT_ANCHORS[j_idx];
        let p_world = REST_OFFSETS[p_idx] + Vector3::new(a1[0], a1[1], a1[2]);
        let c_world = REST_OFFSETS[c_idx] + Vector3::new(a2[0], a2[1], a2[2]);
        let err = (p_world - c_world).magnitude();
        assert!(
            err < 1e-4,
            "Joint {j_idx} anchor mismatch: parent_world={p_world:?}, child_world={c_world:?}, err={err}"
        );
    }
}

#[test]
fn world_emits_12_bone_rig_poses_in_snapshot() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42);
    let pid = Uuid::new_v4();
    world
        .add_player(
            pid,
            "Bo".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 0.5, 0.0),
        )
        .unwrap();
    world.step(vec![]).unwrap();

    let snap = world.snapshot();
    assert_eq!(snap.players.len(), 1);
    let poses = snap.players[&pid]
        .rig_poses
        .as_ref()
        .expect("rig_poses present");
    assert_eq!(poses.len(), 12);
}
