use bm_protocol::{BMGameMode, BMMapId, BMPhase, BMPlayerState, ClientInput};
use bm_sim::BMWorld;
use nalgebra::Vector3;
use uuid::Uuid;

#[test]
fn test_spawn_stability_all_active_maps() {
    let maps = [
        BMMapId::SteamingDimsumTable,
        BMMapId::CottonPeaks,
        BMMapId::FloatingDuckyTub,
        BMMapId::BouncyArena,
    ];
    for map_id in maps {
        let mut world =
            BMWorld::new_with_mode(BMGameMode::PlushieKnockout, map_id, 3, 90.0, 42, false);
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        world
            .add_player(
                p1,
                "P1".into(),
                "bo".into(),
                true,
                Vector3::new(-2.5, 1.08, 0.0),
            )
            .unwrap();
        world
            .add_player(
                p2,
                "P2".into(),
                "miu".into(),
                false,
                Vector3::new(2.5, 1.08, 0.0),
            )
            .unwrap();
        world.start_match().unwrap();

        // 182 ticks = full 3.0s countdown + immediate entry into Scramble
        for _ in 0..182 {
            world.step(vec![]).unwrap();
        }

        let snap = world.snapshot();
        assert_eq!(
            snap.phase,
            BMPhase::Scramble,
            "map {:?} should be in Scramble",
            map_id
        );
        for pid in [p1, p2] {
            let p = snap.players.get(&pid).expect("player exists in snapshot");
            assert!(
                !p.is_eliminated && p.state != BMPlayerState::Eliminated,
                "map {:?} eliminated player on idle: state={:?}",
                map_id,
                p.state
            );
            assert_eq!(
                p.dizzy, 0.0,
                "map {:?} self-stunned player on spawn: dizzy={}",
                map_id, p.dizzy
            );
            assert_eq!(
                p.ko_remaining, 0.0,
                "map {:?} self-KO player on spawn: ko={}",
                map_id, p.ko_remaining
            );
            assert!(
                p.position[1] > -1.0,
                "map {:?} player fell off tilted/flat floor: y={}",
                map_id,
                p.position[1]
            );
            // Check upright orientation from pelvis quaternion [x, y, z, w]
            let q = nalgebra::UnitQuaternion::from_quaternion(nalgebra::Quaternion::new(
                p.rotation[3],
                p.rotation[0],
                p.rotation[1],
                p.rotation[2],
            ));
            let up = q.transform_vector(&Vector3::y());
            assert!(
                up.y > 0.80,
                "map {:?} player collapsed on spawn: up.y={:.3}, state={:?}",
                map_id,
                up.y,
                p.state
            );
        }
    }
}

#[test]
fn test_upright_walk_cardinal_direction() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::BouncyArena,
        3,
        90.0,
        7,
        false,
    );
    let p1 = Uuid::from_u128(1);
    let p2 = Uuid::from_u128(2);
    world
        .add_player(
            p1,
            "P1".into(),
            "bo".into(),
            true,
            Vector3::new(-1.5, 1.08, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "P2".into(),
            "miu".into(),
            false,
            Vector3::new(2.5, 1.08, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Advance through 3s countdown
    for _ in 0..190 {
        world.step(vec![]).unwrap();
    }

    let start_x = world.snapshot().players[&p1].position[0];
    for seq in 1..=45u32 {
        let mut inp = ClientInput::new(p1, seq, world.snapshot().tick);
        inp.move_x = 1.0;
        inp.move_z = 0.0;
        world.step(vec![inp]).unwrap();
    }

    let snap = world.snapshot();
    let p = &snap.players[&p1];
    let dx = p.position[0] - start_x;
    let q = nalgebra::UnitQuaternion::from_quaternion(nalgebra::Quaternion::new(
        p.rotation[3],
        p.rotation[0],
        p.rotation[1],
        p.rotation[2],
    ));
    let up = q.transform_vector(&Vector3::y());
    assert!(dx > 1.0, "expected +X walk distance > 1.0m, got {:.3}", dx);
    assert!(
        up.y > 0.70,
        "player tumbled while walking: up.y={:.3}",
        up.y
    );
    assert_eq!(p.dizzy, 0.0, "player should not self-stun while walking");
}

#[test]
fn test_race_to_three_crowns_safety_cap() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::BouncyArena,
        9,
        0.2,
        99,
        false,
    );
    world.set_win_target(3);
    let p1 = Uuid::from_u128(1);
    let p2 = Uuid::from_u128(2);
    world
        .add_player(
            p1,
            "P1".into(),
            "bo".into(),
            true,
            Vector3::new(-1.5, 1.08, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "P2".into(),
            "miu".into(),
            false,
            Vector3::new(1.5, 1.08, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    assert_eq!(world.win_target(), 3);

    // Step through 3 full short rounds (~3s countdown + 0.2s scramble + 3s round_end each = ~6.2s * 3 = 1150 ticks)
    // With 0 wins or < 3 wins each, match must NOT end at round 4!
    for _ in 0..1200 {
        world.step(vec![]).unwrap();
    }
    let snap = world.snapshot();
    let max_wins = snap
        .players
        .values()
        .map(|p| p.round_wins)
        .max()
        .unwrap_or(0);
    if max_wins < 3 {
        assert_ne!(
            snap.phase,
            BMPhase::MatchEnd,
            "match ended early at round {} with max_wins={} < win_target=3",
            snap.round_number,
            max_wins
        );
    }
}

#[test]
fn test_solo_practice_allows_single_player_and_does_not_end_immediately() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::BouncyArena,
        3,
        90.0,
        12,
        false,
    );
    let p1 = Uuid::from_u128(1);
    world
        .add_player(
            p1,
            "Solo".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.08, 0.0),
        )
        .unwrap();
    world.set_solo_practice(true);
    world.start_match().unwrap();

    for _ in 0..240 {
        world.step(vec![]).unwrap();
    }
    let snap = world.snapshot();
    assert_eq!(snap.phase, BMPhase::Scramble);
    assert_eq!(snap.players.len(), 1);
    assert!(!snap.players[&p1].is_eliminated);
}

#[test]
fn test_floating_ducky_tub_solo_does_not_water_knockout_on_floor() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::FloatingDuckyTub,
        3,
        90.0,
        42,
        false,
    );
    let p1 = Uuid::from_u128(1);
    world
        .add_player(
            p1,
            "Solo".into(),
            "bo".into(),
            true,
            Vector3::new(-3.25, 1.08, 0.0),
        )
        .unwrap();
    world.set_solo_practice(true);
    world.start_match().unwrap();

    // Step 6 seconds (3s countdown + 3s scramble through wave_surge & tilt_platform)
    for _ in 0..360 {
        world.step(vec![]).unwrap();
    }
    let snap = world.snapshot();
    let p = &snap.players[&p1];
    assert!(
        !p.is_eliminated,
        "player standing on tilted FloatingDuckyTub floor must not be water-knocked out: pos={:?}, state={:?}",
        p.position,
        p.state
    );
    assert_eq!(snap.phase, BMPhase::Scramble);
}

#[test]
fn test_jump_raises_y_on_bouncy_arena() {
    use bm_protocol::BMInputFlags;
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::BouncyArena,
        3,
        90.0,
        7,
        false,
    );
    let p1 = Uuid::from_u128(1);
    world
        .add_player(
            p1,
            "Solo".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.08, 0.0),
        )
        .unwrap();
    world.set_solo_practice(true);
    world.start_match().unwrap();

    for _ in 0..190 {
        world.step(vec![]).unwrap();
    }
    let start_y = world.snapshot().players[&p1].position[1];
    let mut max_y = start_y;
    for seq in 1..=30u32 {
        let mut inp = ClientInput::new(p1, seq, world.snapshot().tick);
        inp.flags = BMInputFlags::JUMP;
        world.step(vec![inp]).unwrap();
        let y = world.snapshot().players[&p1].position[1];
        if y > max_y {
            max_y = y;
        }
    }
    assert!(
        max_y - start_y > 0.25,
        "jump must raise player y: start_y={start_y:.3}, max_y={max_y:.3}"
    );
}
