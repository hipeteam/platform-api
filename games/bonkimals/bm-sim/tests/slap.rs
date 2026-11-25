//! Slap variant tests.
//!
//! `BMWorld::do_slap` scales range, force and vertical launch by attack type:
//!   * ground slap        -> range 1.8, force 12.0, +1.6 up -> Tumbling
//!   * airborne dropkick  -> range 2.05, force 17.4, +2.8 up -> Ragdoll
//!   * dash headbutt      -> same as airborne (state == Dashing)
//!   * toy_hammer slam    -> range 2.5, force 19.8, +3.4 up -> Ragdoll (AoE)
//!
//! The `steamer` hazard sits at x=0 (radius 2.0), so all action is staged near
//! x=3 to keep idle physics deterministic.

use bm_protocol::{BMInputFlags, BMMapId, BMPlayerState, ClientInput};
use bm_sim::*;
use uuid::Uuid;

const BASE: Vector3<f32> = Vector3::new(3.0, 1.0, 0.0);

fn world_two(a_pos: Vector3<f32>, b_pos: Vector3<f32>) -> (BMWorld, Uuid, Uuid) {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    world
        .add_player(a, "Slapper".into(), "bo".into(), true, a_pos)
        .unwrap();
    world
        .add_player(b, "Target".into(), "miu".into(), false, b_pos)
        .unwrap();
    (world, a, b)
}

fn advance(world: &mut BMWorld, n: usize) {
    for _ in 0..n {
        world.step(vec![]).unwrap();
    }
}

fn input(player_id: Uuid, flags: BMInputFlags) -> ClientInput {
    let mut i = ClientInput::new(player_id, 0, 0);
    i.flags = flags;
    i
}

fn target_of(world: &BMWorld, id: Uuid) -> bm_protocol::PlayerSnapshot {
    world.snapshot().players.get(&id).unwrap().clone()
}

fn speed_xz(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[2] * v[2]).sqrt()
}

#[test]
fn ground_slap_tumbles_with_small_lift() {
    let (mut world, a, b) = world_two(BASE, BASE + Vector3::new(0.0, 0.0, 3.0));
    advance(&mut world, 150); // settle on the floor -> is_grounded

    let a_pos = target_of(&world, a).position;
    world
        .teleport_player(b, Vector3::new(a_pos[0] + 1.0, a_pos[1], a_pos[2]))
        .unwrap();

    world.step(vec![input(a, BMInputFlags::SLAP)]).unwrap();

    let b_snap = target_of(&world, b);
    assert_eq!(
        b_snap.state,
        BMPlayerState::Tumbling,
        "ground slap (force 12) must not reach the Ragdoll threshold"
    );
    assert!(
        b_snap.linear_velocity[1] > 0.5 && b_snap.linear_velocity[1] < 5.0,
        "ground slap applies modest upward lift (vy={}, new ragdoll distributes impulse across pelvis)",
        b_snap.linear_velocity[1]
    );
    assert!(
        speed_xz(b_snap.linear_velocity) > 1.0,
        "ground slap still knocks the target back horizontally"
    );
}

#[test]
fn airborne_slap_is_a_dropkick_that_launches() {
    // No settling: is_grounded is false, so this is an airborne attack.
    let (mut world, a, b) = world_two(Vector3::new(3.0, 3.0, 0.0), Vector3::new(4.0, 3.0, 0.0));

    world
        .teleport_player(b, Vector3::new(4.0, 3.0, 0.0))
        .unwrap();
    world.step(vec![input(a, BMInputFlags::SLAP)]).unwrap();

    let b_snap = target_of(&world, b);
    assert_eq!(
        b_snap.state,
        BMPlayerState::Ragdoll,
        "airborne slap (force 17.4) exceeds the Ragdoll threshold"
    );
    assert!(
        b_snap.linear_velocity[1] > 0.5,
        "dropkick adds upward launch (vy={})",
        b_snap.linear_velocity[1]
    );
}

#[test]
fn dash_slap_is_a_headbutt_that_launches() {
    let (mut world, a, b) = world_two(Vector3::new(3.0, 3.0, 0.0), Vector3::new(4.0, 3.0, 0.0));

    // DASH sets state = Dashing before the slap resolves, so do_slap treats it
    // as a flying attack. DASH also consumes stamina.
    world
        .step(vec![input(a, BMInputFlags::DASH | BMInputFlags::SLAP)])
        .unwrap();

    let b_snap = target_of(&world, b);
    assert_eq!(
        b_snap.state,
        BMPlayerState::Ragdoll,
        "dash headbutt must Ragdoll the target"
    );
    assert!(
        b_snap.linear_velocity[1] > 0.5,
        "headbutt adds upward launch (vy={})",
        b_snap.linear_velocity[1]
    );
    assert!(
        target_of(&world, a).stamina < bm_sim::MAX_STAMINA,
        "dashing consumes stamina"
    );
}

#[test]
fn toy_hammer_extends_range_and_ragdolls() {
    // Contrast: a plain ground slap cannot reach 2.0m (range 1.8).
    let (mut world, a, b) = world_two(BASE, BASE + Vector3::new(0.0, 0.0, 3.0));
    advance(&mut world, 150);
    let a_pos = target_of(&world, a).position;
    world
        .teleport_player(b, Vector3::new(a_pos[0] + 2.0, a_pos[1], a_pos[2]))
        .unwrap();

    world.step(vec![input(a, BMInputFlags::SLAP)]).unwrap();
    assert_ne!(
        target_of(&world, b).state,
        BMPlayerState::Ragdoll,
        "bare slap at 2.0m must miss (range 1.8)"
    );

    // Fresh world: hand the attacker a toy_hammer and repeat at the same 2.0 m.
    let (mut world, a, b) = world_two(BASE, BASE + Vector3::new(0.0, 0.0, 3.0));
    advance(&mut world, 150);
    let a_pos = target_of(&world, a).position;

    let hammer = Uuid::new_v4();
    world.spawn_ground_item(
        hammer,
        "toy_hammer".into(),
        Vector3::new(a_pos[0] + 0.3, a_pos[1], a_pos[2]),
    );
    world
        .process_input(a, &input(a, BMInputFlags::GRAB))
        .unwrap();

    world
        .teleport_player(b, Vector3::new(a_pos[0] + 2.0, a_pos[1], a_pos[2]))
        .unwrap();
    world.step(vec![input(a, BMInputFlags::SLAP)]).unwrap();

    let b_snap = target_of(&world, b);
    assert_eq!(
        b_snap.state,
        BMPlayerState::Ragdoll,
        "toy_hammer slam (range 2.5, force 19.8) reaches and Ragdolls"
    );
    assert!(
        b_snap.linear_velocity[1] > 0.5,
        "hammer slam adds extra upward launch (vy={})",
        b_snap.linear_velocity[1]
    );
}

#[test]
fn toy_hammer_slam_is_aoe_and_spares_targets_beyond_range() {
    // Hammer slam hits EVERY player inside 2.5 m, not just the nearest one.
    // Distances from the attacker after settling:
    //   b -> 2.00 m (hit), c -> ~2.24 m (hit), d -> ~2.92 m (spared).
    let (mut world, a, _b) = world_two(BASE, BASE + Vector3::new(0.0, 0.0, 3.0));
    let c = Uuid::new_v4();
    let d = Uuid::new_v4();
    world
        .add_player(
            c,
            "Echo".into(),
            "mochi".into(),
            false,
            Vector3::new(4.0, 1.0, 1.0),
        )
        .unwrap();
    world
        .add_player(
            d,
            "Outside".into(),
            "bep".into(),
            false,
            Vector3::new(3.5, 1.0, -1.5),
        )
        .unwrap();
    advance(&mut world, 150);

    let a_pos = target_of(&world, a).position;
    world
        .teleport_player(_b, Vector3::new(a_pos[0], a_pos[1], a_pos[2] + 2.0))
        .unwrap();
    world
        .teleport_player(c, Vector3::new(a_pos[0] + 2.0, a_pos[1], a_pos[2] + 1.0))
        .unwrap();
    world
        .teleport_player(d, Vector3::new(a_pos[0] + 2.5, a_pos[1], a_pos[2] - 1.5))
        .unwrap();

    let hammer = Uuid::new_v4();
    world.spawn_ground_item(
        hammer,
        "toy_hammer".into(),
        Vector3::new(a_pos[0] + 0.3, a_pos[1], a_pos[2]),
    );
    world
        .process_input(a, &input(a, BMInputFlags::GRAB))
        .unwrap();

    world.step(vec![input(a, BMInputFlags::SLAP)]).unwrap();

    for id in [_b, c] {
        assert_eq!(
            target_of(&world, id).state,
            BMPlayerState::Ragdoll,
            "toy_hammer slam must Ragdoll every player inside 2.5 m"
        );
    }
    assert_eq!(
        target_of(&world, d).state,
        BMPlayerState::Idle,
        "players beyond the 2.5 m hammer range stay untouched"
    );
}

#[test]
fn slap_ignores_targets_out_of_range() {
    let (mut world, a, b) = world_two(BASE, BASE + Vector3::new(0.0, 0.0, 3.0));
    advance(&mut world, 150);
    let a_pos = target_of(&world, a).position;
    world
        .teleport_player(b, Vector3::new(a_pos[0] + 3.0, a_pos[1], a_pos[2]))
        .unwrap();

    let before = target_of(&world, b).state;
    world.step(vec![input(a, BMInputFlags::SLAP)]).unwrap();

    assert_eq!(
        target_of(&world, b).state,
        before,
        "targets beyond every slap range are untouched"
    );
}
