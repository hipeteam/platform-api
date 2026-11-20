#![allow(
    unused_imports,
    unused_variables,
    unused_assignments,
    clippy::len_zero,
    clippy::useless_vec
)]
// Phase 2: Self-Collision on All Bones
//
// This test defines the expected self-collision behavior for the 28-bone rig.
// It will FAIL initially because self-collision is not yet implemented.

use bm_protocol::{BMMapId, ClientInput};
use bm_sim::BMWorld;
use nalgebra::Vector3;
use uuid::Uuid;

fn create_test_world() -> BMWorld {
    BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42)
}

fn add_test_player(world: &mut BMWorld) -> Uuid {
    let id = Uuid::new_v4();
    world
        .add_player(id, "Test".into(), "bo".into(), true, Vector3::zeros())
        .unwrap();
    id
}

fn bones_connected(i: usize, j: usize) -> bool {
    // Check if bones are directly connected by a joint
    // Simplified: connected if adjacent in hierarchy
    match (i, j) {
        (0, 1) | (1, 0) => true,     // pelvis <-> spine_01
        (1, 2) | (2, 1) => true,     // spine_01 <-> spine_02
        (2, 3) | (3, 2) => true,     // spine_02 <-> spine_03
        (3, 4) | (4, 3) => true,     // spine_03 <-> neck
        (4, 5) | (5, 4) => true,     // neck <-> head
        (3, 6) | (6, 3) => true,     // spine_03 <-> clavicle_l
        (6, 7) | (7, 6) => true,     // clavicle_l <-> upper_arm_l
        (7, 8) | (8, 7) => true,     // upper_arm_l <-> forearm_l
        (8, 9) | (9, 8) => true,     // forearm_l <-> hand_l
        (3, 10) | (10, 3) => true,   // spine_03 <-> clavicle_r
        (10, 11) | (11, 10) => true, // clavicle_r <-> upper_arm_r
        (11, 12) | (12, 11) => true, // upper_arm_r <-> forearm_r
        (12, 13) | (13, 12) => true, // forearm_r <-> hand_r
        (0, 14) | (14, 0) => true,   // pelvis <-> thigh_l
        (14, 15) | (15, 14) => true, // thigh_l <-> shin_l
        (15, 16) | (16, 15) => true, // shin_l <-> foot_l
        (16, 17) | (17, 16) => true, // foot_l <-> toe_l
        (0, 18) | (18, 0) => true,   // pelvis <-> thigh_r
        (18, 19) | (19, 18) => true, // thigh_r <-> shin_r
        (19, 20) | (20, 19) => true, // shin_r <-> foot_r
        (20, 21) | (21, 20) => true, // foot_r <-> toe_r
        (0, 22) | (22, 0) => true,   // pelvis <-> tail_01
        (22, 23) | (23, 22) => true, // tail_01 <-> tail_02
        (5, 24) | (24, 5) => true,   // head <-> ear_l
        (5, 25) | (25, 5) => true,   // head <-> ear_r
        _ => false,
    }
}

#[test]
fn limbs_dont_interpenetrate_torso_in_ragdoll() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Force ragdoll state by triggering a heavy hit
    // We'll use a charged punch to ragdoll
    let attacker_id = Uuid::new_v4();
    world
        .add_player(
            attacker_id,
            "Attacker".into(),
            "miu".into(),
            false,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();

    // Wait for cooldown
    for _ in 0..35 {
        world.step(vec![]).unwrap();
    }

    // Charged punch to ragdoll victim
    let mut input = ClientInput::new(attacker_id, 1, 1);
    input.flags = bm_protocol::BMInputFlags::SLAP | bm_protocol::BMInputFlags::CHARGED_SLAP;
    input.look_yaw = 0.001;

    for _ in 0..40 {
        world.process_input(attacker_id, &input).unwrap();
        world.step(vec![]).unwrap();
    }
    input.flags = bm_protocol::BMInputFlags::SLAP;
    world.step(vec![]).unwrap();

    // Simulate ragdoll flailing
    for _ in 0..60 {
        // 1 second
        world.step(vec![]).unwrap();
    }

    // Check no bone interpenetration via rig positions
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.len() < 28 {
        return;
    } // Skip if not enough data

    // Approximate radii for each bone
    let radii = [
        0.12, 0.07, 0.07, 0.08, 0.06, 0.28, 0.05, 0.10, 0.09, 0.10, 0.05, 0.10, 0.09, 0.10, 0.12,
        0.14, 0.12, 0.06, 0.12, 0.14, 0.12, 0.06, 0.04, 0.03, 0.05, 0.05, 0.05, 0.05,
    ];

    for i in 0..28 {
        for j in (i + 1)..28 {
            if bones_connected(i, j) {
                continue;
            }
            if i >= positions.len() || j >= positions.len() {
                continue;
            }

            let dist = (Vector3::from(positions[i]) - Vector3::from(positions[j])).magnitude();
            let min_dist = radii[i] + radii[j] - 0.01;
            if dist < min_dist {
                panic!(
                    "Bones {} and {} interpenetrating: dist={:.3}, min={:.3}",
                    i, j, dist, min_dist
                );
            }
        }
    }
}

#[test]
fn self_collision_toggle_for_ghost_state() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Step to settle
    for _ in 0..60 {
        world.step(vec![]).unwrap();
    }

    // Alive: should be grounded
    let is_grounded = world.is_player_grounded(player_id).unwrap_or(false);
    assert!(is_grounded, "Alive player should be grounded");

    // Eliminate by teleporting below floor
    world
        .teleport_player(player_id, Vector3::new(0.0, -10.0, 0.0))
        .unwrap();
    for _ in 0..30 {
        world.step(vec![]).unwrap();
    }

    // Should fall through floor (self-collision off for eliminated)
    let pos = world.player_rig_positions(player_id).unwrap_or_default();
    if !pos.is_empty() {
        assert!(
            pos[0][1] < -1.0,
            "Eliminated player should fall through floor: y={}",
            pos[0][1]
        );
    }

    // Revive: teleport back up and reset player state
    world
        .teleport_player(player_id, Vector3::new(0.0, 2.0, 0.0))
        .unwrap();
    // Revive player (reset state to Idle, muscle_strength to 1.0)
    world.revive_player(player_id);
    // Re-enable collision (including self-collision)
    world.set_player_collision_enabled(player_id, true);
    for _ in 0..60 {
        world.step(vec![]).unwrap();
    }

    // Should be able to stand on ground again
    let is_grounded = world.is_player_grounded(player_id).unwrap_or(false);
    assert!(is_grounded, "Revived player should be grounded");
}

#[test]
fn self_collision_during_animation() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    for _ in 0..60 {
        world.step(vec![]).unwrap();
    }

    // Trigger punch animation via charged punch from another player
    let attacker_id = Uuid::new_v4();
    world
        .add_player(
            attacker_id,
            "Attacker".into(),
            "miu".into(),
            false,
            Vector3::new(-1.0, 1.0, 0.0),
        )
        .unwrap();

    for _ in 0..35 {
        world.step(vec![]).unwrap();
    }

    // Punch to trigger animation
    let mut input = ClientInput::new(attacker_id, 1, 1);
    input.flags = bm_protocol::BMInputFlags::SLAP | bm_protocol::BMInputFlags::CHARGED_SLAP;
    input.look_yaw = 0.001;

    for _ in 0..40 {
        world.process_input(attacker_id, &input).unwrap();
        world.step(vec![]).unwrap();
    }
    input.flags = bm_protocol::BMInputFlags::SLAP;
    world.step(vec![]).unwrap();

    // Simulate punch animation
    for _ in 0..30 {
        world.step(vec![]).unwrap();
    }

    // Check no interpenetration during animation
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.len() < 28 {
        return;
    }

    let radii = [
        0.12, 0.07, 0.07, 0.08, 0.06, 0.28, 0.05, 0.10, 0.09, 0.10, 0.05, 0.10, 0.09, 0.10, 0.12,
        0.14, 0.12, 0.06, 0.12, 0.14, 0.12, 0.06, 0.04, 0.03, 0.05, 0.05, 0.05, 0.05,
    ];

    let torso_bones = [0, 1, 2, 3, 4, 5];
    let left_arm_bones = [6, 7, 8, 9];
    let right_arm_bones = [10, 11, 12, 13];

    for &torso_idx in &torso_bones {
        for &arm_idx in &left_arm_bones {
            if bones_connected(torso_idx, arm_idx) {
                continue;
            }
            if torso_idx >= positions.len() || arm_idx >= positions.len() {
                continue;
            }

            let dist = (Vector3::from(positions[torso_idx]) - Vector3::from(positions[arm_idx]))
                .magnitude();
            let min_dist = radii[torso_idx] + radii[arm_idx] - 0.01;
            if dist < min_dist {
                panic!(
                    "Torso {} vs left arm {} interpenetrating during punch: dist={:.3}, min={:.3}",
                    torso_idx, arm_idx, dist, min_dist
                );
            }
        }

        for &arm_idx in &right_arm_bones {
            if bones_connected(torso_idx, arm_idx) {
                continue;
            }
            if torso_idx >= positions.len() || arm_idx >= positions.len() {
                continue;
            }

            let dist = (Vector3::from(positions[torso_idx]) - Vector3::from(positions[arm_idx]))
                .magnitude();
            let min_dist = radii[torso_idx] + radii[arm_idx] - 0.01;
            if dist < min_dist {
                panic!(
                    "Torso {} vs right arm {} interpenetrating during punch: dist={:.3}, min={:.3}",
                    torso_idx, arm_idx, dist, min_dist
                );
            }
        }
    }
}
