//! `look_yaw` propagation tests.
//!
//! `BMWorld::process_input` stores the client's look yaw on the player and
//! `BMWorld::snapshot` emits it on every `PlayerSnapshot`. `bm-realtime`
//! broadcasts those snapshots at 30 Hz, so this field is what keeps the remote
//! avatar facing the right way. These tests pin down the store/emit contract.

use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::*;
use std::f32::consts::FRAC_PI_2;
use uuid::Uuid;

/// Build a two-player world. Players are parked away from the central
/// `steamer` hazard (radius 2.0 at x=0) so idle physics steps do not nudge
/// them.
fn world_with_two() -> (BMWorld, Uuid) {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    world
        .add_player(
            a,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(4.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            b,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(4.8, 1.0, 0.0),
        )
        .unwrap();
    (world, a)
}

fn input(player_id: Uuid, look_yaw: f32, move_x: f32, move_z: f32) -> ClientInput {
    let mut i = ClientInput::new(player_id, 0, 0);
    i.look_yaw = look_yaw;
    i.move_x = move_x;
    i.move_z = move_z;
    i.flags = BMInputFlags::NONE;
    i
}

fn look_yaw_of(world: &BMWorld, player_id: Uuid) -> f32 {
    world.snapshot().players.get(&player_id).unwrap().look_yaw
}

#[test]
fn look_yaw_from_input_is_emitted_on_snapshot() {
    let (mut world, a) = world_with_two();

    world.step(vec![input(a, 1.234, 0.0, 0.0)]).unwrap();

    assert!(
        (look_yaw_of(&world, a) - 1.234).abs() < 1e-4,
        "snapshot must echo the client look_yaw"
    );
}

#[test]
fn look_yaw_negative_and_wrapped_values_are_preserved() {
    let (mut world, a) = world_with_two();

    // A yaw just past the -PI wrap boundary must not be clamped to 0.
    world.step(vec![input(a, -3.0, 0.0, 0.0)]).unwrap();
    assert!((look_yaw_of(&world, a) + 3.0).abs() < 1e-4);

    world.step(vec![input(a, 2.5, 0.0, 0.0)]).unwrap();
    assert!((look_yaw_of(&world, a) - 2.5).abs() < 1e-4);
}

#[test]
fn look_yaw_falls_back_to_movement_direction() {
    let (mut world, a) = world_with_two();

    // look_yaw ~ 0 is treated as "no explicit look", so it derives from move.
    // atan2(move_x, move_z) with move = (+1, 0) is +PI/2.
    world.step(vec![input(a, 0.0, 1.0, 0.0)]).unwrap();
    assert!((look_yaw_of(&world, a) - FRAC_PI_2).abs() < 1e-3);

    // move = (0, +1) -> atan2(0, 1) = 0.
    world.step(vec![input(a, 0.0, 0.0, 1.0)]).unwrap();
    assert!(look_yaw_of(&world, a).abs() < 1e-3);

    // move = (-1, 0) -> atan2(-1, 0) = -PI/2.
    world.step(vec![input(a, 0.0, -1.0, 0.0)]).unwrap();
    assert!((look_yaw_of(&world, a) + FRAC_PI_2).abs() < 1e-3);
}

#[test]
fn explicit_look_yaw_wins_over_movement_direction() {
    let (mut world, a) = world_with_two();

    // Moving +x but explicitly looking -x: the explicit yaw must win.
    world.step(vec![input(a, FRAC_PI_2, 1.0, 0.0)]).unwrap();
    assert!((look_yaw_of(&world, a) - FRAC_PI_2).abs() < 1e-4);
}

#[test]
fn look_yaw_persists_when_no_further_input_arrives() {
    let (mut world, a) = world_with_two();

    world.step(vec![input(a, 0.75, 0.0, 0.0)]).unwrap();
    assert!((look_yaw_of(&world, a) - 0.75).abs() < 1e-4);

    // Empty input batches (what the 60 Hz loop sends when the client is idle)
    // must not reset the last known yaw.
    world.step(vec![]).unwrap();
    world.step(vec![]).unwrap();
    assert!(
        (look_yaw_of(&world, a) - 0.75).abs() < 1e-4,
        "idle ticks must not clear the stored look_yaw"
    );
}

#[test]
fn negligible_look_yaw_is_ignored() {
    let (mut world, a) = world_with_two();

    world.step(vec![input(a, 1.0, 0.0, 0.0)]).unwrap();
    // Below the 1e-4 epsilon and not moving -> keep the previous yaw.
    world.step(vec![input(a, 1e-5, 0.0, 0.0)]).unwrap();
    assert!(
        (look_yaw_of(&world, a) - 1.0).abs() < 1e-4,
        "sub-epsilon look_yaw should not overwrite the stored value"
    );
}
