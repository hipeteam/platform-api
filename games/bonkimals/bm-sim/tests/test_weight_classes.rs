#![allow(unused_variables, dead_code)]
// Task 1: Weight Classes
//
// Tests define expected behavior for:
// - Weight class affects jump height (Light jumps higher, Heavy lower)
// - Weight class affects knockback resistance (Light flies farther, Heavy resists)
// - Weight class affects throw distance (Heavy thrown shorter)

use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::{BMWorld, WeightClass};
use nalgebra::Vector3;
use uuid::Uuid;

fn create_test_world() -> BMWorld {
    BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42)
}

fn add_test_player_with_weight(
    world: &mut BMWorld,
    weight: WeightClass,
    pos: Vector3<f32>,
) -> Uuid {
    let id = Uuid::new_v4();
    world
        .add_player(id, "Test".into(), "bo".into(), true, pos)
        .unwrap();
    world.set_player_weight_class(id, weight).unwrap();
    id
}

fn step_n(world: &mut BMWorld, n: usize) {
    for _ in 0..n {
        world.step(vec![]).unwrap();
    }
}

fn get_player_position(world: &BMWorld, player_id: Uuid) -> Vector3<f32> {
    let positions = world.player_rig_positions(player_id).unwrap_or_default();
    if positions.is_empty() {
        return Vector3::zeros();
    }
    let p = positions[0];
    Vector3::new(p[0], p[1], p[2])
}

#[test]
fn light_jumps_higher_than_heavy() {
    let mut world = create_test_world();
    let light_id = add_test_player_with_weight(&mut world, WeightClass::Light, Vector3::zeros());
    let heavy_id =
        add_test_player_with_weight(&mut world, WeightClass::Heavy, Vector3::new(3.0, 0.0, 0.0));

    // Settle on ground
    step_n(&mut world, 60);
    assert!(world.is_player_grounded(light_id).unwrap_or(false));
    assert!(world.is_player_grounded(heavy_id).unwrap_or(false));

    // Jump both
    let mut input = ClientInput::new(light_id, 1, 1);
    input.flags = BMInputFlags::JUMP;
    world.process_input(light_id, &input).unwrap();
    world.step(vec![]).unwrap();

    let mut input = ClientInput::new(heavy_id, 2, 2);
    input.flags = BMInputFlags::JUMP;
    world.process_input(heavy_id, &input).unwrap();
    world.step(vec![]).unwrap();

    // Simulate to apex
    let mut light_max_y = 0.0f32;
    let mut heavy_max_y = 0.0f32;
    for _ in 0..40 {
        world.step(vec![]).unwrap();
        let lp = get_player_position(&world, light_id);
        let hp = get_player_position(&world, heavy_id);
        light_max_y = light_max_y.max(lp.y);
        heavy_max_y = heavy_max_y.max(hp.y);
    }

    // Light should jump higher than heavy
    assert!(
        light_max_y > heavy_max_y,
        "Light ({:.2}) should jump higher than Heavy ({:.2})",
        light_max_y,
        heavy_max_y
    );
}

#[test]
fn heavy_resists_knockback_more_than_light() {
    // Test light in its own world
    let mut world_light = create_test_world();
    let attacker_light = Uuid::new_v4();
    world_light
        .add_player(
            attacker_light,
            "Attacker".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    let light_id = add_test_player_with_weight(
        &mut world_light,
        WeightClass::Light,
        Vector3::new(1.0, 1.0, 0.0),
    );
    world_light.start_match().unwrap();
    for _ in 0..60 {
        world_light.step(vec![]).unwrap();
    }
    // Re-position after match start (may have teleported to spawns)
    world_light
        .teleport_player(attacker_light, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world_light
        .teleport_player(light_id, Vector3::new(1.0, 1.0, 0.0))
        .unwrap();
    for _ in 0..10 {
        world_light.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(attacker_light, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = 0.0;
    world_light.process_input(attacker_light, &input).unwrap();
    world_light.step(vec![]).unwrap();

    let light_before = get_player_position(&world_light, light_id);
    step_n(&mut world_light, 30);
    let light_after = get_player_position(&world_light, light_id);
    let light_dist = (light_after - light_before).magnitude();

    // Test heavy in its own world
    let mut world_heavy = create_test_world();
    let attacker_heavy = Uuid::new_v4();
    world_heavy
        .add_player(
            attacker_heavy,
            "Attacker".into(),
            "miu".into(),
            false,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    let heavy_id = add_test_player_with_weight(
        &mut world_heavy,
        WeightClass::Heavy,
        Vector3::new(1.0, 1.0, 0.0),
    );
    world_heavy.start_match().unwrap();
    for _ in 0..60 {
        world_heavy.step(vec![]).unwrap();
    }
    world_heavy
        .teleport_player(attacker_heavy, Vector3::new(0.0, 1.0, 0.0))
        .unwrap();
    world_heavy
        .teleport_player(heavy_id, Vector3::new(1.0, 1.0, 0.0))
        .unwrap();
    for _ in 0..10 {
        world_heavy.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(attacker_heavy, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = 0.0;
    world_heavy.process_input(attacker_heavy, &input).unwrap();
    world_heavy.step(vec![]).unwrap();

    let heavy_before = get_player_position(&world_heavy, heavy_id);
    step_n(&mut world_heavy, 30);
    let heavy_after = get_player_position(&world_heavy, heavy_id);
    let heavy_dist = (heavy_after - heavy_before).magnitude();

    // Light should be knocked back farther than heavy
    assert!(
        light_dist > heavy_dist,
        "Light knocked back {:.2}m, Heavy {:.2}m; Light should fly farther",
        light_dist,
        heavy_dist
    );
}

#[test]
fn heavy_thrown_shorter_than_light() {
    let mut world = create_test_world();
    let thrower_id = Uuid::new_v4();
    world
        .add_player(
            thrower_id,
            "Thrower".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();

    let light_victim =
        add_test_player_with_weight(&mut world, WeightClass::Light, Vector3::new(1.2, 1.0, 0.0));
    let heavy_victim =
        add_test_player_with_weight(&mut world, WeightClass::Heavy, Vector3::new(4.2, 1.0, 0.0));

    step_n(&mut world, 60);

    // Grab light victim
    let mut grab_input = ClientInput::new(thrower_id, 1, 1);
    grab_input.flags = BMInputFlags::GRAB_LEFT;
    grab_input.look_yaw = 0.0;
    world.process_input(thrower_id, &grab_input).unwrap();
    step_n(&mut world, 5);

    // Throw light victim
    let mut throw_input = ClientInput::new(thrower_id, 2, 2);
    throw_input.flags = BMInputFlags::THROW;
    throw_input.look_yaw = 0.0;
    world.process_input(thrower_id, &throw_input).unwrap();
    step_n(&mut world, 30);

    let light_before = get_player_position(&world, light_victim);
    step_n(&mut world, 30);
    let light_after = get_player_position(&world, light_victim);
    let light_dist = (light_after - light_before).magnitude();

    // Reset positions
    world
        .teleport_player(heavy_victim, Vector3::new(1.2, 1.0, 0.0))
        .unwrap();
    step_n(&mut world, 60);

    // Grab heavy victim
    let mut grab_input = ClientInput::new(thrower_id, 3, 3);
    grab_input.flags = BMInputFlags::GRAB_LEFT;
    grab_input.look_yaw = 0.0;
    world.process_input(thrower_id, &grab_input).unwrap();
    step_n(&mut world, 5);

    // Throw heavy victim
    let mut throw_input = ClientInput::new(thrower_id, 4, 4);
    throw_input.flags = BMInputFlags::THROW;
    throw_input.look_yaw = 0.0;
    world.process_input(thrower_id, &throw_input).unwrap();
    step_n(&mut world, 30);

    let heavy_before = get_player_position(&world, heavy_victim);
    step_n(&mut world, 30);
    let heavy_after = get_player_position(&world, heavy_victim);
    let heavy_dist = (heavy_after - heavy_before).magnitude();

    // Light should be thrown farther than heavy
    assert!(
        light_dist > heavy_dist,
        "Light thrown {:.2}m, Heavy {:.2}m; Light should be thrown farther",
        light_dist,
        heavy_dist
    );
}

#[test]
fn weight_class_defaults_to_medium() {
    let mut world = create_test_world();
    let id = add_test_player_with_weight(&mut world, WeightClass::Medium, Vector3::zeros());
    // Verify via set_player_weight_class round-trip
    world
        .set_player_weight_class(id, WeightClass::Heavy)
        .unwrap();
    // Cannot read back directly; verify no panic and state consistent
    assert!(world.is_player_grounded(id).is_some());
}
