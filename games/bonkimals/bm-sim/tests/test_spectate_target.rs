#![allow(unused_variables, dead_code)]
// Task 4: Spectate Camera — Backend spectator target API
//
// Tests define expected behavior for:
// - spectate_target stores a spectator -> target mapping
// - spectator_target_for returns the mapping
// - spectate_target rejects eliminated/ghost targets
// - spectate_target with self clears the mapping
// - spectator_clear_target removes the mapping

use bm_protocol::BMMapId;
use bm_sim::BMWorld;
use nalgebra::Vector3;
use uuid::Uuid;

fn create_test_world() -> BMWorld {
    BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42)
}

#[test]
fn spectate_target_stores_mapping() {
    let mut world = create_test_world();
    let spec = Uuid::new_v4();
    let target = Uuid::new_v4();
    world
        .add_player(
            spec,
            "Spectator".into(),
            "bo".into(),
            true,
            Vector3::zeros(),
        )
        .unwrap();
    world
        .add_player(
            target,
            "Target".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 0.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    world.spectate_target(spec, target).unwrap();
    assert_eq!(world.spectator_target_for(spec), Some(target));
}

#[test]
fn spectate_target_self_clears() {
    let mut world = create_test_world();
    let spec = Uuid::new_v4();
    let dummy = Uuid::new_v4();
    world
        .add_player(
            spec,
            "Spectator".into(),
            "bo".into(),
            true,
            Vector3::zeros(),
        )
        .unwrap();
    world
        .add_player(
            dummy,
            "Dummy".into(),
            "miu".into(),
            false,
            Vector3::new(5.0, 0.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    world.spectate_target(spec, spec).unwrap();
    assert_eq!(world.spectator_target_for(spec), None);
}

#[test]
fn spectate_target_rejects_eliminated_target() {
    let mut world = create_test_world();
    let spec = Uuid::new_v4();
    let target = Uuid::new_v4();
    world
        .add_player(
            spec,
            "Spectator".into(),
            "bo".into(),
            true,
            Vector3::zeros(),
        )
        .unwrap();
    world
        .add_player(
            target,
            "Target".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 0.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Eliminate target by teleporting below floor
    world
        .teleport_player(target, Vector3::new(0.0, -10.0, 0.0))
        .unwrap();
    for _ in 0..30 {
        world.step(vec![]).unwrap();
    }

    let result = world.spectate_target(spec, target);
    assert!(result.is_err());
    assert_eq!(world.spectator_target_for(spec), None);
}

#[test]
fn spectate_target_unknown_target_errors() {
    let mut world = create_test_world();
    let spec = Uuid::new_v4();
    let dummy = Uuid::new_v4();
    let fake_target = Uuid::new_v4();
    world
        .add_player(
            spec,
            "Spectator".into(),
            "bo".into(),
            true,
            Vector3::zeros(),
        )
        .unwrap();
    world
        .add_player(
            dummy,
            "Dummy".into(),
            "miu".into(),
            false,
            Vector3::new(5.0, 0.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    let result = world.spectate_target(spec, fake_target);
    assert!(result.is_err());
}

#[test]
fn spectator_clear_target_removes_mapping() {
    let mut world = create_test_world();
    let spec = Uuid::new_v4();
    let target = Uuid::new_v4();
    world
        .add_player(
            spec,
            "Spectator".into(),
            "bo".into(),
            true,
            Vector3::zeros(),
        )
        .unwrap();
    world
        .add_player(
            target,
            "Target".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 0.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    world.spectate_target(spec, target).unwrap();
    assert_eq!(world.spectator_target_for(spec), Some(target));

    world.spectator_clear_target(spec);
    assert_eq!(world.spectator_target_for(spec), None);
}

#[test]
fn spectator_target_for_unknown_spectator_returns_none() {
    let mut world = create_test_world();
    let spec = Uuid::new_v4();
    let dummy = Uuid::new_v4();
    world
        .add_player(
            spec,
            "Spectator".into(),
            "bo".into(),
            true,
            Vector3::zeros(),
        )
        .unwrap();
    world
        .add_player(
            dummy,
            "Dummy".into(),
            "miu".into(),
            false,
            Vector3::new(5.0, 0.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    assert_eq!(world.spectator_target_for(spec), None);
}
