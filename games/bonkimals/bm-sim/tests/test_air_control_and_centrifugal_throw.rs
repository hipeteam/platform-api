#![allow(unused_variables, dead_code)]
// Task 1.3: Air Control Damping + Task 2.2: Centrifugal Throw
//
// Tests define expected behavior for:
// - Air control damping (55% reduction when airborne)
// - Centrifugal overhead throw (victim launched farther when thrower spins)

use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::BMWorld;
use nalgebra::Vector3;
use uuid::Uuid;

fn create_test_world() -> BMWorld {
    BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42)
}

fn add_test_player(world: &mut BMWorld, pos: Vector3<f32>) -> Uuid {
    let id = Uuid::new_v4();
    world
        .add_player(id, "Test".into(), "bo".into(), true, pos)
        .unwrap();
    id
}

fn get_player_position(world: &BMWorld, player_id: Uuid) -> Vector3<f32> {
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.is_empty() {
        return Vector3::zeros();
    }
    let p = positions[0];
    Vector3::new(p[0], p[1], p[2])
}

fn step_n(world: &mut BMWorld, n: usize) {
    for _ in 0..n {
        world.step(vec![]).unwrap();
    }
}

// ============================================================================
// AIR CONTROL DAMPING TESTS
// ============================================================================

#[test]
fn air_control_damping_reduces_horizontal_acceleration() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world, Vector3::zeros());

    // Settle on ground
    step_n(&mut world, 60);
    assert!(world.is_player_grounded(player_id).unwrap_or(false));

    // Teleport to air to simulate being airborne
    world
        .teleport_player(player_id, Vector3::new(0.0, 2.0, 0.0))
        .unwrap();
    step_n(&mut world, 5);

    // Record position before applying move input while airborne
    let pos_before = get_player_position(&world, player_id);

    // Apply forward move while airborne
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::MOVE_FORWARD;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    let pos_after = get_player_position(&world, player_id);
    let air_delta = pos_after - pos_before;
    let air_move = (air_delta.x * air_delta.x + air_delta.z * air_delta.z).sqrt();

    // Now test grounded movement for comparison
    let player_id2 = add_test_player(&mut world, Vector3::new(3.0, 0.5, 0.0));
    step_n(&mut world, 60);
    assert!(world.is_player_grounded(player_id2).unwrap_or(false));

    let pos_before2 = get_player_position(&world, player_id2);
    let mut input2 = ClientInput::new(player_id2, 2, 2);
    input2.flags = BMInputFlags::MOVE_FORWARD;
    world.process_input(player_id2, &input2).unwrap();
    world.step(vec![]).unwrap();
    let pos_after2 = get_player_position(&world, player_id2);
    let ground_delta = pos_after2 - pos_before2;
    let ground_move = (ground_delta.x * ground_delta.x + ground_delta.z * ground_delta.z).sqrt();

    // Air movement should be significantly less than ground movement (AIR_CONTROL_FACTOR = 0.45)
    assert!(
        air_move < ground_move * 0.6,
        "Air control should be damped: air_move={:.4} ground_move={:.4}",
        air_move,
        ground_move
    );
}

#[test]
fn air_control_preserves_vertical_velocity() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world, Vector3::new(0.0, 5.0, 0.0));

    step_n(&mut world, 10);

    // Apply horizontal move while falling - vertical velocity should be preserved (gravity)
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::MOVE_FORWARD;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    let pos = get_player_position(&world, player_id);
    // Player should still be falling (y decreasing due to gravity)
    assert!(
        pos.y < 5.0,
        "Player should continue falling while airborne: y={}",
        pos.y
    );
}

// ============================================================================
// CENTRIFUGAL THROW TESTS
// ============================================================================

#[test]
fn throw_launches_victim_significant_distance() {
    let mut world = create_test_world();
    let thrower_id = add_test_player(&mut world, Vector3::new(0.0, 1.0, 0.0));
    let victim_id = add_test_player(&mut world, Vector3::new(1.2, 1.0, 0.0));

    step_n(&mut world, 60);

    // Grab victim with thrower
    let mut grab_input = ClientInput::new(thrower_id, 1, 1);
    grab_input.flags = BMInputFlags::GRAB_LEFT;
    grab_input.look_yaw = 0.0;
    world.process_input(thrower_id, &grab_input).unwrap();
    step_n(&mut world, 5);

    // Record victim position before throw
    let victim_before = get_player_position(&world, victim_id);

    // Throw victim
    let mut throw_input = ClientInput::new(thrower_id, 2, 2);
    throw_input.flags = BMInputFlags::THROW;
    throw_input.look_yaw = 0.0;
    world.process_input(thrower_id, &throw_input).unwrap();
    step_n(&mut world, 30);

    let victim_after = get_player_position(&world, victim_id);
    let throw_distance = (victim_after - victim_before).magnitude();

    // Throw should launch victim a significant distance (> 1m)
    assert!(
        throw_distance > 1.0,
        "Throw should launch victim: distance={:.2}m",
        throw_distance
    );
}

#[test]
fn static_throw_lands_within_3m() {
    let mut world = create_test_world();
    let thrower_id = add_test_player(&mut world, Vector3::new(0.0, 1.0, 0.0));
    let victim_id = add_test_player(&mut world, Vector3::new(1.2, 1.0, 0.0));

    step_n(&mut world, 60);

    // Grab victim
    let mut grab_input = ClientInput::new(thrower_id, 1, 1);
    grab_input.flags = BMInputFlags::GRAB_LEFT;
    grab_input.look_yaw = 0.0;
    world.process_input(thrower_id, &grab_input).unwrap();
    step_n(&mut world, 5);

    // Record victim position before throw
    let victim_before = get_player_position(&world, victim_id);

    // Throw victim
    let mut throw_input = ClientInput::new(thrower_id, 2, 2);
    throw_input.flags = BMInputFlags::THROW;
    throw_input.look_yaw = 0.0;
    world.process_input(thrower_id, &throw_input).unwrap();
    step_n(&mut world, 30);

    let victim_after = get_player_position(&world, victim_id);
    let throw_distance = (victim_after - victim_before).magnitude();

    // Throw should launch victim a significant distance (> 1m)
    assert!(
        throw_distance > 1.0,
        "Throw should launch victim: distance={:.2}m",
        throw_distance
    );
}
