use bm_protocol::{BMGameMode, BMInputFlags, BMMapId, BMPhase, BMPlayerState, ClientInput};
use bm_sim::{
    compute_knockout_zone, is_cylindrical_knockout_map, load_map_config, BMWorld, SimEvent, Vector3,
};
use uuid::Uuid;

#[test]
fn test_four_knockout_maps_have_cylindrical_config_and_safe_circular_spawns() {
    let maps = [
        BMMapId::SteamingDimsumTable,
        BMMapId::CottonPeaks,
        BMMapId::FloatingDuckyTub,
        BMMapId::BouncyArena,
    ];

    for map_id in maps {
        assert!(
            is_cylindrical_knockout_map(map_id),
            "{:?} must be cylindrical knockout map",
            map_id
        );
        let cfg = load_map_config(&map_id);
        assert!(
            (cfg.arena.half_extents[0] - 5.6).abs() < 1e-4
                && (cfg.arena.half_extents[1] - 0.5).abs() < 1e-4
                && (cfg.arena.half_extents[2] - 5.6).abs() < 1e-4,
            "{:?} half_extents must be [5.6, 0.5, 5.6], got {:?}",
            map_id,
            cfg.arena.half_extents
        );
        assert!(
            cfg.arena.floor_y.abs() < 1e-4,
            "{:?} floor_y must be 0.0, got {}",
            map_id,
            cfg.arena.floor_y
        );
        if map_id == BMMapId::CottonPeaks {
            assert!(
                (cfg.arena.friction - 0.18).abs() < 1e-4,
                "CottonPeaks friction must be 0.18, got {}",
                cfg.arena.friction
            );
        }
        assert!(
            cfg.spawn_points.len() >= 8,
            "{:?} must have at least 8 spawn points",
            map_id
        );
        for (idx, sp) in cfg.spawn_points.iter().enumerate() {
            let r_sq = sp[0] * sp[0] + sp[2] * sp[2];
            assert!(
                r_sq <= 3.4 * 3.4 + 1e-4,
                "{:?} spawn[{}] {:?} has r={:.3} > 3.4",
                map_id,
                idx,
                sp,
                r_sq.sqrt()
            );
            assert!(
                (sp[1] - 1.08).abs() < 1e-4,
                "{:?} spawn[{}] y must be 1.08, got {}",
                map_id,
                idx,
                sp[1]
            );
        }
    }
}

#[test]
fn test_cylindrical_floor_drops_corner_and_supports_inside_radius() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 90.0, 42);
    let p_inside = Uuid::new_v4();
    let p_corner = Uuid::new_v4();

    // r = hypot(3.8, 3.6) = 5.23 < 5.6 -> on cylinder
    world
        .add_player(
            p_inside,
            "Inside".into(),
            "bo".into(),
            true,
            Vector3::new(3.8, 1.08, 3.6),
        )
        .unwrap();
    // r = hypot(4.5, 4.5) = 6.36 > 5.6 -> outside cylinder (would have been on a 5.6x5.6 square!)
    world
        .add_player(
            p_corner,
            "Corner".into(),
            "miu".into(),
            false,
            Vector3::new(4.5, 1.08, 4.5),
        )
        .unwrap();

    for _ in 0..90 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let inside_y = snap.players[&p_inside].position[1];
    let corner_y = snap.players[&p_corner].position[1];

    assert!(
        inside_y > 0.25 && inside_y < 1.25,
        "player inside cylinder (r=5.23) must remain supported on floor_y=0.0, got y={:.4}",
        inside_y
    );
    assert!(
        corner_y < -1.0,
        "player at corner (4.5, 4.5, r=6.36 > 5.6) must fall off cylindrical rim, got y={:.4}",
        corner_y
    );
}

#[test]
fn test_steady_state_resting_pelvis_y_on_floor_zero() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 90.0, 99);
    let p1 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Tester".into(),
            "bo".into(),
            true,
            Vector3::new(2.8, 1.08, 0.0),
        )
        .unwrap();

    for _ in 0..180 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let pelvis_y = snap.players[&p1].position[1];
    println!("MEASURED_RESTING_PELVIS_Y={:.5}", pelvis_y);
    assert!(
        (0.30..=0.55).contains(&pelvis_y),
        "resting pelvis.y on floor_y=0.0 should settle stably around ~0.393m, got {:.4}",
        pelvis_y
    );
}

#[test]
fn test_sudden_death_shrinks_cylinder_collider_and_drops_rim_player() {
    let z_full = compute_knockout_zone(
        BMMapId::SteamingDimsumTable,
        [5.6, 0.5, 5.6],
        0.0,
        90.0,
        45.0,
    );
    assert!((z_full.max_x - 5.6).abs() < 1e-4);
    assert!((z_full.max_z - 5.6).abs() < 1e-4);

    let z_end = compute_knockout_zone(
        BMMapId::SteamingDimsumTable,
        [5.6, 0.5, 5.6],
        0.0,
        90.0,
        0.0,
    );
    assert!((z_end.max_x - 2.2).abs() < 1e-4);
    assert!((z_end.max_z - 2.2).abs() < 1e-4);

    // Run a short 12s round so Sudden Death (final 4s) shrinks cylinder from 5.6 down to 2.2.
    let mut world = BMWorld::new(BMMapId::BouncyArena, 3, 12.0, 77);
    let p_center = Uuid::new_v4();
    let p_rim = Uuid::new_v4();
    world
        .add_player(
            p_center,
            "Center".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.08, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p_rim,
            "Rim".into(),
            "miu".into(),
            false,
            Vector3::new(4.3, 1.08, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Advance past 3s countdown (185 ticks)
    for _ in 0..185 {
        world.step(vec![]).unwrap();
    }
    assert_eq!(world.snapshot().phase, BMPhase::Scramble);

    // Move p_rim to x=4.3 (supported at r=5.6, falls off once shrunk < 4.0)
    world
        .teleport_player(p_rim, Vector3::new(4.3, 1.08, 0.0))
        .unwrap();
    world
        .teleport_player(p_center, Vector3::new(0.0, 1.08, 0.0))
        .unwrap();

    // Advance 11.5s into Sudden Death (690 ticks)
    for _ in 0..690 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let kz = snap.knockout_zone.as_ref().unwrap();
    let shrink_threshold = if snap.phase == BMPhase::Scramble {
        3.0
    } else {
        4.0
    };
    assert!(
        kz.max_x < shrink_threshold,
        "knockout zone should shrink below {:.1}m, got {:.3} (phase={:?})",
        shrink_threshold,
        kz.max_x,
        snap.phase
    );
    let rim_player = &snap.players[&p_rim];
    assert!(
        rim_player.position[1] < -0.5 || rim_player.state == BMPlayerState::Eliminated,
        "rim player at x=4.3 must fall off shrinking cylinder (y={:.3}, state={:?})",
        rim_player.position[1],
        rim_player.state
    );
}

#[test]
fn test_no_automatic_chaos_cards_in_plushie_knockout() {
    let mut world = BMWorld::new_with_mode(
        BMGameMode::PlushieKnockout,
        BMMapId::SteamingDimsumTable,
        3,
        90.0,
        123,
        false,
    );
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "A".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.08, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "B".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.08, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Advance 3s countdown + 35s scramble (past the old 25s chaos card timer)
    for _ in 0..(38 * 60) {
        world.step(vec![]).unwrap();
    }
    let events = world.drain_events();
    let had_chaos_event = events
        .iter()
        .any(|e| matches!(e, SimEvent::ChaosCard { .. }));
    assert!(
        !had_chaos_event,
        "PlushieKnockout must NOT emit automatic random ChaosCard events"
    );
    assert!(
        world.snapshot().active_chaos_card.is_none(),
        "PlushieKnockout must NOT activate random ChaosCard"
    );
}

#[test]
fn test_committed_dropkick_whiff_tumbles_attacker() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 90.0, 55);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(-2.8, 1.08, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Far".into(),
            "miu".into(),
            false,
            Vector3::new(2.8, 1.08, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    for _ in 0..190 {
        world.step(vec![]).unwrap();
    }

    let mut inp = ClientInput::new(p1, 1, 190);
    inp.look_yaw = std::f32::consts::FRAC_PI_2;
    inp.flags = BMInputFlags::DROPKICK;
    world.step(vec![inp]).unwrap();

    let snap = world.snapshot();
    assert_eq!(
        snap.players[&p1].state,
        BMPlayerState::Tumbling,
        "whiffed Dropkick must leave attacker briefly Tumbling"
    );
}
