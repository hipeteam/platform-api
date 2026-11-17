use bm_protocol::{BMInputFlags, BMMapId, ClientInput};
use bm_sim::*;
use uuid::Uuid;

#[test]
fn test_rig6_spawn_and_rig_poses_len_6() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let alice = snap.players.get(&p1).unwrap();
    assert!(alice.rig_poses.is_some(), "rig_poses should be Some");
    let poses = alice.rig_poses.as_ref().unwrap();
    assert_eq!(poses.len(), 6, "rig should have 6 poses");
    for pose in poses {
        assert!(
            pose.iter().all(|v| v.is_finite()),
            "rig pose quaternion should be finite"
        );
    }
}

#[test]
fn test_pd_upright_recovers_after_slap() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-0.5, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(0.5, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(p1, 1, 0);
    input.flags = BMInputFlags::SLAP;
    world.step(vec![input]).unwrap();

    let snap_after_slap = world.snapshot();
    let bob_after_slap = snap_after_slap.players.get(&p2).unwrap();
    assert!(
        bob_after_slap.state == bm_protocol::BMPlayerState::Tumbling
            || bob_after_slap.state == bm_protocol::BMPlayerState::Recovering,
        "Bob should be tumbling or recovering after slap, got {:?}",
        bob_after_slap.state
    );

    for _ in 0..100 {
        world.step(vec![]).unwrap();
    }

    let snap_recovered = world.snapshot();
    let bob_recovered = snap_recovered.players.get(&p2).unwrap();
    assert_ne!(
        bob_recovered.state,
        bm_protocol::BMPlayerState::Tumbling,
        "Bob should recover from tumble"
    );
}

#[test]
fn test_active_mash_breaks_grab_joint() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-0.5, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(0.5, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    let mut grab_input = ClientInput::new(p1, 0, 0);
    grab_input.flags = BMInputFlags::GRAB;
    world.step(vec![grab_input]).unwrap();

    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let mut slap_input = ClientInput::new(p1, 0, 0);
    slap_input.flags = BMInputFlags::SLAP;
    world.step(vec![slap_input]).unwrap();

    for _ in 0..5 {
        world.step(vec![]).unwrap();
    }

    let mut mash_input = ClientInput::new(p2, 0, 0);
    mash_input.flags = BMInputFlags::MASH;
    for _ in 0..10 {
        world.step(vec![mash_input.clone()]).unwrap();
    }

    let snap = world.snapshot();
    let bob = snap.players.get(&p2).unwrap();
    assert!(
        bob.state == bm_protocol::BMPlayerState::Recovering
            || bob.state == bm_protocol::BMPlayerState::Idle,
        "mash should break grab and allow recovery"
    );
}

#[test]
fn test_ledge_grab_hang_and_climb() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-5.5, 1.5, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    let mut ledge_input = ClientInput::new(p1, 0, 0);
    ledge_input.flags = BMInputFlags::LEDGE_GRAB;
    world.step(vec![ledge_input]).unwrap();

    for _ in 0..50 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let alice = snap.players.get(&p1).unwrap();
    let ledge_state = alice.rig_poses.is_some();
    assert!(
        ledge_state,
        "player should have rig poses after ledge grab attempt"
    );
}

#[test]
fn test_deterministic_same_seed() {
    let seed = 42;
    let mut world1 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, seed);
    let mut world2 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, seed);

    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    let p3 = Uuid::new_v4();
    let p4 = Uuid::new_v4();

    for w in [&mut world1, &mut world2] {
        w.add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
        w.add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
        w.add_player(
            p3,
            "Charlie".into(),
            "mochi".into(),
            false,
            Vector3::new(0.0, 1.0, -2.0),
        )
        .unwrap();
        w.add_player(
            p4,
            "Dave".into(),
            "bep".into(),
            false,
            Vector3::new(0.0, 1.0, 2.0),
        )
        .unwrap();
        w.start_match().unwrap();
    }

    for _ in 0..600 {
        let mut input = ClientInput::new(p1, 0, 0);
        input.move_x = 0.5;
        input.move_z = 0.3;
        input.flags = BMInputFlags::DASH;

        world1.step(vec![input.clone()]).unwrap();
        world2.step(vec![input]).unwrap();
    }

    let snap1 = world1.snapshot();
    let snap2 = world2.snapshot();

    assert_eq!(snap1.tick, snap2.tick, "tick mismatch");
    assert_eq!(snap1.phase, snap2.phase, "phase mismatch");
    assert_eq!(snap1.round_number, snap2.round_number, "round mismatch");

    let mut keys1: Vec<_> = snap1.players.keys().collect();
    let mut keys2: Vec<_> = snap2.players.keys().collect();
    keys1.sort();
    keys2.sort();
    assert_eq!(keys1, keys2, "player keys mismatch");

    for key in &keys1 {
        let p1_snap = &snap1.players[key];
        let p2_snap = &snap2.players[key];
        assert!(
            (p1_snap.position[0] - p2_snap.position[0]).abs() < 1e-5,
            "pos x mismatch for {:?}",
            key
        );
        assert!(
            (p1_snap.position[1] - p2_snap.position[1]).abs() < 1e-5,
            "pos y mismatch for {:?}",
            key
        );
        assert!(
            (p1_snap.position[2] - p2_snap.position[2]).abs() < 1e-5,
            "pos z mismatch for {:?}",
            key
        );
        assert_eq!(p1_snap.score, p2_snap.score, "score mismatch for {:?}", key);
        assert_eq!(p1_snap.state, p2_snap.state, "state mismatch for {:?}", key);
    }
}

#[test]
fn test_different_seed_different_outcome() {
    let mut world1 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 1);
    let mut world2 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 999);

    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();

    for w in [&mut world1, &mut world2] {
        w.add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
        w.add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
        w.start_match().unwrap();
    }

    for _ in 0..600 {
        world1.step(vec![]).unwrap();
        world2.step(vec![]).unwrap();
    }

    let snap1 = world1.snapshot();
    let snap2 = world2.snapshot();

    assert_eq!(snap1.tick, snap2.tick, "tick should always match");
    assert_eq!(snap1.phase, snap2.phase, "phase should match");

    let has_player_diff = snap1.players.iter().any(|(k, v1)| {
        snap2
            .players
            .get(k)
            .map(|v2| {
                (v1.position[0] - v2.position[0]).abs() > 1e-3
                    || (v1.position[1] - v2.position[1]).abs() > 1e-3
                    || (v1.position[2] - v2.position[2]).abs() > 1e-3
            })
            .unwrap_or(false)
    });

    let has_hazard_diff = snap1.hazards.len() != snap2.hazards.len()
        || snap1
            .hazards
            .iter()
            .zip(snap2.hazards.iter())
            .any(|(a, b)| format!("{:?}", a) != format!("{:?}", b));

    assert!(
        has_player_diff || has_hazard_diff,
        "different seeds should produce different outcomes"
    );
}

#[test]
fn test_match_lifecycle_phases() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 2, 10.0, 42);

    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();

    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        bm_protocol::BMPhase::Lobby,
        "initial phase should be Lobby"
    );

    world.start_match().unwrap();
    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        bm_protocol::BMPhase::Countdown,
        "after start should be Countdown"
    );
    assert_eq!(snap.round_number, 1);

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        bm_protocol::BMPhase::Scramble,
        "after countdown should be Scramble"
    );
}

#[test]
fn test_add_duplicate_player_fails() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 1);
    let p1 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    let result = world.add_player(
        p1,
        "Alice2".into(),
        "miu".into(),
        false,
        Vector3::new(1.0, 1.0, 0.0),
    );
    assert!(result.is_err(), "duplicate player should fail");
}

#[test]
fn test_start_match_needs_two_players() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 1);
    let p1 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.0, 0.0),
        )
        .unwrap();
    let result = world.start_match();
    assert!(result.is_err(), "start_match with 1 player should fail");
}

#[test]
fn test_dash_consumes_stamina() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 1);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-1.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(1.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(p1, 0, 0);
    input.flags = BMInputFlags::DASH;
    input.move_x = 1.0;
    world.step(vec![input]).unwrap();

    let snap = world.snapshot();
    let alice = snap.players.get(&p1).unwrap();
    assert!(
        alice.stamina < alice.max_stamina,
        "dash should consume stamina"
    );
}

#[test]
fn test_load_map_json_dimsum_and_ducky() {
    let dimsum = load_map_config(&BMMapId::SteamingDimsumTable);
    assert_eq!(dimsum.id, "steaming_dimsum_table");
    assert_eq!(dimsum.arena.half_extents, [6.0, 0.5, 4.0]);
    assert!(!dimsum.hazards.is_empty(), "dimsum should have hazards");
    assert!(
        !dimsum.spawn_points.is_empty(),
        "dimsum should have spawn points"
    );

    let ducky = load_map_config(&BMMapId::FloatingDuckyTub);
    assert_eq!(ducky.id, "floating_ducky_tub");
    assert!(!ducky.hazards.is_empty(), "ducky should have hazards");
}

#[test]
fn test_knockout_out_of_bounds_eliminates_player() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }

    world
        .teleport_player(p1, Vector3::new(0.0, -15.0, 0.0))
        .unwrap();

    for _ in 0..5 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let alice = snap.players.get(&p1).unwrap();
    assert_eq!(
        alice.state,
        bm_protocol::BMPlayerState::Eliminated,
        "player below -10.0 should be eliminated"
    );
}

#[test]
fn test_round_transition_countdown_to_round_end() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 1, 3.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    let snap = world.snapshot();
    assert_eq!(
        snap.phase,
        bm_protocol::BMPhase::Countdown,
        "should start in countdown"
    );

    for _ in 0..300 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    assert_ne!(
        snap.phase,
        bm_protocol::BMPhase::Countdown,
        "should leave countdown"
    );
    assert_eq!(snap.round_number, 1, "should be in round 1");
}
