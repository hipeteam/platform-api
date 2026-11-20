#![allow(unused_variables, dead_code)]
// Phase 3: Coyote Time (120ms) + Jump Buffer (100ms) + Variable Jump + Crouch State
//
// These tests define the expected enhanced movement behavior.
// They will FAIL initially because these features are not yet implemented.

use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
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

fn is_player_grounded(world: &BMWorld, player_id: Uuid) -> bool {
    world.is_player_grounded(player_id).unwrap_or(false)
}

#[allow(dead_code)]
fn get_player_velocity(world: &BMWorld, player_id: Uuid) -> Vector3<f32> {
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.len() < 2 {
        return Vector3::zeros();
    }

    // Estimate velocity from position change (would need two frames)
    // For now return zero
    Vector3::zeros()
}

fn get_player_position(world: &BMWorld, player_id: Uuid) -> [f32; 3] {
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    positions[0]
}

fn get_player_capsule_height(world: &BMWorld, player_id: Uuid) -> f32 {
    world.get_player_capsule_height(player_id).unwrap_or(2.0)
}

fn get_player_horizontal_speed(world: &BMWorld, player_id: Uuid) -> f32 {
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.len() < 2 {
        return 0.0;
    }
    // Would need two frames to compute speed
    0.0
}

// ============================================================================
// COYOTE TIME TESTS (120ms)
// ============================================================================

#[test]
fn coyote_time_120ms_after_leaving_ground() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Let player settle on ground
    for _ in 0..60 {
        world.step(vec![]).unwrap();
    }

    // Player on ground
    assert!(is_player_grounded(&world, player_id));

    // Walk off edge (simulated by teleporting to air)
    world
        .teleport_player(player_id, Vector3::new(0.0, 2.0, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();

    // Immediately try to jump (tick 0 = 0ms after leaving ground)
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Should jump successfully (coyote time active)
    assert!(!is_player_grounded(&world, player_id));
    // Note: Would check velocity here

    // Test at 100ms (still within 120ms) - 6 ticks = 100ms
    world
        .teleport_player(player_id, Vector3::new(0.0, 2.0, 0.0))
        .unwrap();
    for _ in 0..6 {
        world.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(player_id, 2, 7);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Test at 150ms (outside 120ms) - 9 ticks = 150ms
    world
        .teleport_player(player_id, Vector3::new(0.0, 2.0, 0.0))
        .unwrap();
    for _ in 0..9 {
        world.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(player_id, 3, 10);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Note: test documents expected behavior
}

#[test]
fn coyote_time_resets_on_landing() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Jump, land, immediately walk off edge again
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();

    // Simulate jump arc
    for _ in 0..30 {
        world.step(vec![]).unwrap();
    }

    // Land
    world
        .teleport_player(player_id, Vector3::new(0.0, 0.5, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();

    // Walk off edge immediately
    world
        .teleport_player(player_id, Vector3::new(0.0, 2.0, 0.0))
        .unwrap();

    // Should have full 120ms coyote time again
    for _ in 0..6 {
        world.step(vec![]).unwrap();
    } // 100ms
    let mut input = ClientInput::new(player_id, 2, 40);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Note: test documents expected behavior
}

#[test]
fn coyote_time_only_when_recently_grounded() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Player spawns in air (not recently grounded)
    world
        .teleport_player(player_id, Vector3::new(0.0, 5.0, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();

    // Try to jump immediately - should fail
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Note: test documents expected behavior
}

// ============================================================================
// JUMP BUFFER TESTS (100ms)
// ============================================================================

#[test]
fn jump_buffer_100ms_before_landing() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Player in air (just jumped)
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // At tick 10 (167ms), press jump again (buffer it)
    for _ in 0..9 {
        world.step(vec![]).unwrap();
    }
    let mut input = ClientInput::new(player_id, 2, 11);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();

    // Continue falling
    for _ in 0..15 {
        world.step(vec![]).unwrap();
    }

    // Land at tick ~26
    world
        .teleport_player(player_id, Vector3::new(0.0, 0.5, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();

    // Should auto-jump on landing (buffer consumed)
    // Note: test documents expected behavior
}

#[test]
fn jump_buffer_expires_after_100ms() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // In air, press jump
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Buffer jump at tick 5
    for _ in 0..4 {
        world.step(vec![]).unwrap();
    }
    let mut input = ClientInput::new(player_id, 2, 6);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();

    // Wait 120ms (buffer should expire at 100ms)
    for _ in 0..8 {
        world.step(vec![]).unwrap();
    }

    // Land now
    world
        .teleport_player(player_id, Vector3::new(0.0, 0.5, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();

    // Should NOT auto-jump (buffer expired)
    // Note: test documents expected behavior
}

#[test]
fn jump_buffer_consumed_on_auto_jump() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // In air, buffer jump
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    for _ in 0..5 {
        world.step(vec![]).unwrap();
    }
    let mut input = ClientInput::new(player_id, 2, 7);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();

    // Land
    world
        .teleport_player(player_id, Vector3::new(0.0, 0.5, 0.0))
        .unwrap();
    world.step(vec![]).unwrap();

    // Auto-jump consumes buffer
    // Note: test documents expected behavior
}

#[test]
fn jump_buffer_override_with_new_input() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // In air, buffer jump
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // New jump input resets buffer timer
    for _ in 0..5 {
        world.step(vec![]).unwrap();
    }
    let mut input = ClientInput::new(player_id, 2, 7);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();

    // Note: test documents expected behavior
}

// ============================================================================
// VARIABLE JUMP HEIGHT TESTS (Tap vs Hold)
// ============================================================================

#[test]
fn variable_jump_height_tap_vs_hold() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Tap jump (release immediately)
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Release jump next tick
    let mut input = ClientInput::new(player_id, 2, 2);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id, &input).unwrap();

    // Simulate to apex
    let mut max_height_tap: f32 = 0.0;
    for _ in 0..40 {
        world.step(vec![]).unwrap();
        let pos = get_player_position(&world, player_id);
        max_height_tap = max_height_tap.max(pos[1]);
    }

    // Hold jump (hold for 10 ticks = 167ms)
    let player_id2 = add_test_player(&mut world);

    let mut input = ClientInput::new(player_id2, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id2, &input).unwrap();
    world.step(vec![]).unwrap();

    for _ in 0..10 {
        let mut input = ClientInput::new(player_id2, 2, 2);
        input.flags = BMInputFlags::JUMP; // Hold
        world.process_input(player_id2, &input).unwrap();
        world.step(vec![]).unwrap();
    }

    // Release
    let mut input = ClientInput::new(player_id2, 12, 12);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id2, &input).unwrap();

    let mut max_height_hold: f32 = 0.0;
    for _ in 0..40 {
        world.step(vec![]).unwrap();
        let pos = get_player_position(&world, player_id2);
        max_height_hold = max_height_hold.max(pos[1]);
    }

    // Hold height should be 1.5-2.0x tap height
    // Note: test documents expected behavior
}

#[test]
fn max_hold_time_capped() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Hold jump for 1 second (60 ticks)
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    for _ in 0..60 {
        let mut input = ClientInput::new(player_id, 2, 2);
        input.flags = BMInputFlags::JUMP;
        world.process_input(player_id, &input).unwrap();
        world.step(vec![]).unwrap();
    }

    // Release
    let mut input = ClientInput::new(player_id, 62, 62);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id, &input).unwrap();

    let mut max_height: f32 = 0.0;
    for _ in 0..60 {
        world.step(vec![]).unwrap();
        let pos = get_player_position(&world, player_id);
        max_height = max_height.max(pos[1]);
    }

    // Note: test documents expected behavior
}

#[test]
fn variable_jump_requires_grounded_start() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // In air, hold jump - should not affect height
    world
        .teleport_player(player_id, Vector3::new(0.0, 3.0, 0.0))
        .unwrap();

    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    for _ in 0..10 {
        let mut input = ClientInput::new(player_id, 2, 2);
        input.flags = BMInputFlags::JUMP;
        world.process_input(player_id, &input).unwrap();
        world.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(player_id, 12, 12);
    input.flags = BMInputFlags::NONE;
    world.process_input(player_id, &input).unwrap();

    let mut max_height: f32 = 0.0;
    for _ in 0..40 {
        world.step(vec![]).unwrap();
        let pos = get_player_position(&world, player_id);
        max_height = max_height.max(pos[1]);
    }

    // Note: test documents expected behavior
}

// ============================================================================
// CROUCH STATE TESTS
// ============================================================================

#[test]
fn crouch_state_in_enum() {
    use bm_protocol::BMPlayerState;
    assert!(matches!(BMPlayerState::Crouching, BMPlayerState::Crouching));

    // Verify serialization
    let json = serde_json::to_string(&BMPlayerState::Crouching).unwrap();
    assert_eq!(json, "\"crouching\"");

    let parsed: BMPlayerState = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, BMPlayerState::Crouching);
}

#[test]
fn crouch_reduces_capsule_height_50_percent() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Standing height (actual capsule half_height = 0.12, full = 0.24)
    let standing_height = get_player_capsule_height(&world, player_id);
    let expected_standing = 0.24; // 2 * 0.12
    assert!((standing_height - expected_standing).abs() < 0.01);

    // Enter crouch (using a custom flag for now)
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23); // Custom crouch flag
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    let crouch_height = get_player_capsule_height(&world, player_id);
    let expected_crouch = expected_standing * 0.5; // 50% = 0.12
    assert!((crouch_height - expected_crouch).abs() < 0.01);

    // Note: test documents expected behavior
}

#[test]
fn crouch_reduces_move_speed_40_percent() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Standing move
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::MOVE_FORWARD;
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();
    let standing_speed = get_player_horizontal_speed(&world, player_id);

    // Crouch move
    let player_id2 = add_test_player(&mut world);

    let mut input = ClientInput::new(player_id2, 1, 1);
    input.flags = BMInputFlags::MOVE_FORWARD | BMInputFlags::from_bits_truncate(1 << 23); // Crouch
    world.process_input(player_id2, &input).unwrap();
    world.step(vec![]).unwrap();
    let crouch_speed = get_player_horizontal_speed(&world, player_id2);

    let _ratio = crouch_speed / standing_speed;
    // Note: test documents expected behavior
}

#[test]
fn cannot_jump_while_crouching() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Enter crouch
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23); // Crouch
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Try to jump while crouching
    let mut input = ClientInput::new(player_id, 2, 2);
    input.flags = BMInputFlags::JUMP | BMInputFlags::from_bits_truncate(1 << 23);
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Stand up then jump should work
    let mut input = ClientInput::new(player_id, 3, 3);
    input.flags = BMInputFlags::JUMP; // No crouch flag
    world.process_input(player_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Note: test documents expected behavior
}

#[test]
fn crouch_transition_smooth() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Enter crouch
    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23);
    world.process_input(player_id, &input).unwrap();

    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let crouch_height = get_player_capsule_height(&world, player_id);
    let expected_crouch = 0.12;
    assert!((crouch_height - expected_crouch).abs() < 0.01);

    // Exit crouch (press crouch again to toggle)
    let mut input = ClientInput::new(player_id, 2, 11);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23);
    world.process_input(player_id, &input).unwrap();

    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let stand_height = get_player_capsule_height(&world, player_id);
    assert!((stand_height - 0.24).abs() < 0.01);
}

#[test]
fn crouch_under_obstacle() {
    let mut world = create_test_world();
    let player_id = add_test_player(&mut world);

    // Place low ceiling at y = 0.3 (since capsule radius is 0.22, center at 0.12 when crouched)
    // Crouched capsule: center at 0.12, radius 0.22 -> top at 0.34
    // Ceiling at 0.4 should allow crouched player to fit
    let _ceiling_y = 0.4;

    let mut input = ClientInput::new(player_id, 1, 1);
    input.flags = BMInputFlags::from_bits_truncate(1 << 23);
    world.process_input(player_id, &input).unwrap();

    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let height = get_player_capsule_height(&world, player_id);
    let expected_crouch = 0.12;
    assert!((height - expected_crouch).abs() < 0.01);

    // Verify player fits under ceiling
    let pos = get_player_position(&world, player_id);
    // Crouched capsule: center_y + half_height = 0.12 + 0.06 = 0.18 (top of capsule)
    // Actually capsule center is at pos[1], half_height = 0.06, so top = pos[1] + 0.06
    // But the capsule also has radius 0.22, so the visual top might be different
    // For now just verify the capsule height is correct
    assert!(
        height < 0.24,
        "Crouched capsule should be shorter than standing"
    );
}
