//! Ground-item hazard tests.
//!
//! `BMWorld::update_ground_item_hazards` (run every tick from `update_hazards`)
//! turns loose items into area effects:
//!   * `banana`        -> slips a grounded, moving player into Ragdoll
//!   * `bomb`          -> 3.2 m radial knockback + Ragdoll
//!   * `water_balloon` -> 2.4 m radial knockback + Ragdoll
//!
//! The `steamer` hazard sits at x=0 (radius 2.0); all staging happens near x=3.

use bm_protocol::{BMInputFlags, BMMapId, BMPlayerState, ClientInput};
use bm_sim::*;
use uuid::Uuid;

fn world_two() -> (BMWorld, Uuid, Uuid) {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    world
        .add_player(
            a,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            b,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 3.0),
        )
        .unwrap();
    (world, a, b)
}

fn advance(world: &mut BMWorld, n: usize) {
    for _ in 0..n {
        world.step(vec![]).unwrap();
    }
}

fn state_of(world: &BMWorld, id: Uuid) -> BMPlayerState {
    world.snapshot().players.get(&id).unwrap().state
}

fn move_input(player_id: Uuid, dx: f32, dz: f32) -> ClientInput {
    let mut i = ClientInput::new(player_id, 0, 0);
    i.move_x = dx;
    i.move_z = dz;
    i
}

fn flag_input(player_id: Uuid, flags: BMInputFlags) -> ClientInput {
    let mut i = ClientInput::new(player_id, 0, 0);
    i.flags = flags;
    i
}

#[test]
fn banana_does_not_slip_a_stationary_player() {
    let (mut world, a, _b) = world_two();
    advance(&mut world, 150); // settle -> grounded

    let a_pos = world.snapshot().players.get(&a).unwrap().position;
    let banana = Uuid::new_v4();
    world.spawn_ground_item(
        banana,
        "banana".into(),
        Vector3::new(a_pos[0] + 0.5, 0.1, a_pos[2]),
    );

    // Standing still on the banana must not trigger the slip.
    advance(&mut world, 10);
    assert_ne!(
        state_of(&world, a),
        BMPlayerState::Ragdoll,
        "a stationary player does not slip"
    );
}

#[test]
fn banana_slips_a_moving_grounded_player_into_ragdoll() {
    let (mut world, a, _b) = world_two();
    advance(&mut world, 150);

    let a_pos = world.snapshot().players.get(&a).unwrap().position;
    let banana = Uuid::new_v4();
    // Just ahead of the player, in the direction of travel.
    world.spawn_ground_item(
        banana,
        "banana".into(),
        Vector3::new(a_pos[0] + 0.5, 0.1, a_pos[2]),
    );

    for _ in 0..4 {
        world.step(vec![move_input(a, 1.0, 0.0)]).unwrap();
    }

    assert_eq!(
        state_of(&world, a),
        BMPlayerState::Ragdoll,
        "running over a banana must ragdoll the player"
    );
}

#[test]
fn thrown_bomb_explodes_with_radial_knockback() {
    let (mut world, a, b) = world_two();
    // `b` sits 2.9 m away in z: inside the 3.2 m bomb radius, outside the
    // 2.4 m water-balloon radius.
    let bomb = Uuid::new_v4();
    // Directly below the thrower so the throw is purely vertical: the bomb
    // falls straight down, lands at the thrower's feet and detonates.
    world.spawn_ground_item(bomb, "bomb".into(), Vector3::new(3.0, 0.15, 0.0));

    world
        .process_input(a, &flag_input(a, BMInputFlags::GRAB))
        .unwrap();
    world
        .process_input(a, &flag_input(a, BMInputFlags::THROW))
        .unwrap();
    world.step(vec![]).unwrap();

    assert_eq!(
        state_of(&world, a),
        BMPlayerState::Ragdoll,
        "the thrower is caught in the blast"
    );
    assert_eq!(
        state_of(&world, b),
        BMPlayerState::Ragdoll,
        "a player 2.9 m away is inside the 3.2 m bomb radius"
    );
}

#[test]
fn bomb_knockback_pushes_players_away_from_the_blast() {
    // a throws a bomb straight down at its own feet; b sits due +z and c due -x
    // of the blast. Both are inside the 3.2 m radius and must be blasted
    // radially OUTWARDS along their own bearing from the origin.
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let c = Uuid::new_v4();
    world
        .add_player(
            a,
            "Thrower".into(),
            "bo".into(),
            true,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            b,
            "North".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 3.0),
        )
        .unwrap();
    world
        .add_player(
            c,
            "West".into(),
            "mochi".into(),
            false,
            Vector3::new(0.8, 1.0, 0.0),
        )
        .unwrap();

    let bomb = Uuid::new_v4();
    world.spawn_ground_item(bomb, "bomb".into(), Vector3::new(3.0, 0.15, 0.0));

    world
        .process_input(a, &flag_input(a, BMInputFlags::GRAB))
        .unwrap();
    world
        .process_input(a, &flag_input(a, BMInputFlags::THROW))
        .unwrap();
    world.step(vec![]).unwrap();

    let snap = world.snapshot();
    let b_snap = snap.players.get(&b).unwrap();
    assert_eq!(
        b_snap.state,
        BMPlayerState::Ragdoll,
        "b is inside the 3.2 m blast radius"
    );
    assert!(
        b_snap.linear_velocity[2] > 1.0,
        "b must be blown away towards +z (vz={})",
        b_snap.linear_velocity[2]
    );

    let c_snap = snap.players.get(&c).unwrap();
    assert_eq!(
        c_snap.state,
        BMPlayerState::Ragdoll,
        "c is inside the 3.2 m blast radius"
    );
    assert!(
        c_snap.linear_velocity[0] < -1.0,
        "c must be blown away towards -x (vx={})",
        c_snap.linear_velocity[0]
    );

    assert!(
        snap.ground_items.is_empty(),
        "the detonated bomb is consumed from the world"
    );
}

#[test]
fn thrown_water_balloon_splash_has_a_smaller_radius() {
    let (mut world, a, b) = world_two();
    let balloon = Uuid::new_v4();
    world.spawn_ground_item(
        balloon,
        "water_balloon".into(),
        Vector3::new(3.0, 0.15, 0.0),
    );

    world
        .process_input(a, &flag_input(a, BMInputFlags::GRAB))
        .unwrap();
    world
        .process_input(a, &flag_input(a, BMInputFlags::THROW))
        .unwrap();
    world.step(vec![]).unwrap();

    assert_eq!(
        state_of(&world, a),
        BMPlayerState::Ragdoll,
        "the thrower is still splashed"
    );
    assert_ne!(
        state_of(&world, b),
        BMPlayerState::Ragdoll,
        "a player 2.9 m away is outside the 2.4 m splash radius"
    );
}
