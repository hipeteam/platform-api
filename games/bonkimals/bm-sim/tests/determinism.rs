use bm_protocol::{BMInputFlags, BMMapId, BMPhase, BMPlayerState, ClientInput, RIG_BONE_COUNT};
use bm_sim::*;
use std::f32::consts::FRAC_PI_2;
use std::time::Instant;
use uuid::Uuid;

fn hash_snapshot(snap: &SimSnapshot) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(&mut h, &snap.tick.to_le_bytes());
    mix(&mut h, &snap.round_number.to_le_bytes());
    for (pid, p) in &snap.players {
        mix(&mut h, pid.as_bytes());
        for v in p.position {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
        for v in p.rotation {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
        for v in p.linear_velocity {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
        for v in p.angular_velocity {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
        mix(&mut h, &p.stamina.to_bits().to_le_bytes());
        mix(&mut h, &p.muscle_strength.to_bits().to_le_bytes());
        mix(&mut h, &p.last_processed_input_seq.to_le_bytes());
        if let Some(ref poses) = p.rig_poses {
            for q in poses {
                for v in q {
                    mix(&mut h, &v.to_bits().to_le_bytes());
                }
            }
        }
    }
    for item in &snap.ground_items {
        mix(&mut h, item.id.as_bytes());
        for v in item.position {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
    }
    for hazard in &snap.hazards {
        mix(&mut h, hazard.id.as_bytes());
        for v in hazard.position {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
        for v in hazard.rotation {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
    }
    for ghost in &snap.ghosts {
        mix(&mut h, ghost.id.as_bytes());
        for v in ghost.position {
            mix(&mut h, &v.to_bits().to_le_bytes());
        }
    }
    h
}

#[test]
fn test_rig12_spawn_and_rig_poses_len_12() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..120 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let alice = snap.players.get(&p1).unwrap();
    assert!(alice.rig_poses.is_some(), "rig_poses should be Some");
    let poses = alice.rig_poses.as_ref().unwrap();
    assert_eq!(
        poses.len(),
        RIG_BONE_COUNT,
        "rig should have 12 canonical poses"
    );
    assert!(
        (alice.muscle_strength - 1.0).abs() < 1e-4,
        "idle player should have muscle_strength=1.0"
    );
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
            Vector3::new(3.0, 1.0, -0.55),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.55),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..120 {
        world.step(vec![]).unwrap();
    }

    let mut input = ClientInput::new(p1, 1, 0);
    input.flags = BMInputFlags::SLAP;
    world.step(vec![input]).unwrap();

    let snap_after_slap = world.snapshot();
    let bob_after_slap = snap_after_slap.players.get(&p2).unwrap();
    assert!(
        bob_after_slap.state == BMPlayerState::Tumbling
            || bob_after_slap.state == BMPlayerState::Recovering,
        "Bob should be tumbling or recovering after slap, got {:?}",
        bob_after_slap.state
    );
    assert!(
        bob_after_slap.muscle_strength <= 0.35,
        "stunned/tumbling player muscle_strength should drop to 0.3 (got {})",
        bob_after_slap.muscle_strength
    );

    for _ in 0..100 {
        world.step(vec![]).unwrap();
    }

    let snap_recovered = world.snapshot();
    let bob_recovered = snap_recovered.players.get(&p2).unwrap();
    assert_ne!(
        bob_recovered.state,
        BMPlayerState::Tumbling,
        "Bob should recover from tumble"
    );
    assert!(
        bob_recovered.muscle_strength > 0.9,
        "Bob muscle_strength should ramp back to 1.0 after 0.8s recovery"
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
            Vector3::new(3.0, 1.0, -0.55),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.55),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..120 {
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
        bob.state == BMPlayerState::Recovering || bob.state == BMPlayerState::Idle,
        "mash should break grab and allow recovery"
    );
}

#[test]
fn test_deterministic_same_seed_600_ticks_state_hash() {
    let seed = 42;
    let mut world1 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, seed);
    let mut world2 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, seed);

    let p1 = Uuid::from_u128(1001);
    let p2 = Uuid::from_u128(1002);
    let p3 = Uuid::from_u128(1003);
    let p4 = Uuid::from_u128(1004);

    for w in [&mut world1, &mut world2] {
        w.add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-3.0, 1.0, -2.0),
        )
        .unwrap();
        w.add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, -2.0),
        )
        .unwrap();
        w.add_player(
            p3,
            "Charlie".into(),
            "mochi".into(),
            false,
            Vector3::new(-3.0, 1.0, 2.0),
        )
        .unwrap();
        w.add_player(
            p4,
            "Dave".into(),
            "bep".into(),
            false,
            Vector3::new(3.0, 1.0, 2.0),
        )
        .unwrap();
        w.start_match().unwrap();
    }

    for seq in 1..=600u32 {
        let mut input = ClientInput::new(p1, seq, seq);
        input.move_x = 0.5;
        input.move_z = 0.3;
        if seq % 90 == 0 {
            input.flags = BMInputFlags::DASH;
        }
        world1.step(vec![input.clone()]).unwrap();
        world2.step(vec![input]).unwrap();
    }

    let snap1 = world1.snapshot();
    let snap2 = world2.snapshot();

    assert_eq!(snap1.tick, 600);
    assert_eq!(
        hash_snapshot(&snap1),
        hash_snapshot(&snap2),
        "600-tick state hash must match bit-for-bit for identical seeds and inputs"
    );
    assert_eq!(snap1.players[&p1].last_processed_input_seq, 600);
}

#[test]
fn test_different_seed_different_outcome() {
    let mut world1 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 1);
    let mut world2 = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 999);

    let p1 = Uuid::from_u128(1);
    let p2 = Uuid::from_u128(2);

    for w in [&mut world1, &mut world2] {
        w.add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
        w.add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
        w.start_match().unwrap();
    }

    #[cfg(debug_assertions)]
    let ticks = 120;
    #[cfg(not(debug_assertions))]
    let ticks = 600;

    for _ in 0..ticks {
        world1.step(vec![]).unwrap();
        world2.step(vec![]).unwrap();
    }

    assert_ne!(
        hash_snapshot(&world1.snapshot()),
        hash_snapshot(&world2.snapshot()),
        "different seeds must produce different hashes"
    );
}

#[test]
fn test_snapshot_restore_world_fidelity() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 77);
    let p1 = Uuid::from_u128(11);
    let p2 = Uuid::from_u128(22);
    let p3 = Uuid::from_u128(33);
    world
        .add_player(
            p1,
            "Alice".into(),
            "bo".into(),
            true,
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p3,
            "Ghost".into(),
            "com".into(),
            false,
            Vector3::new(0.0, -15.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }
    world.spawn_ground_item(
        Uuid::from_u128(999),
        "toy_hammer".into(),
        Vector3::new(2.5, 1.0, 1.0),
    );
    for seq in 13..=15 {
        let mut mv = ClientInput::new(p1, seq, 200 + (seq - 13));
        mv.move_x = 1.0;
        mv.look_yaw = 1.1;
        world.step(vec![mv]).unwrap();
    }

    let pre_snap = world.snapshot();
    assert!(!pre_snap.ghosts.is_empty(), "ghost should exist");
    assert!(!pre_snap.ground_items.is_empty(), "item should exist");
    assert!(!pre_snap.hazards.is_empty(), "hazards should exist");
    assert!(
        pre_snap.players[&p1].linear_velocity[0].abs() > 0.5,
        "player velocity must be non-zero before snapshot"
    );

    let bytes = world.serialize_world().unwrap();
    let mut restored = BMWorld::restore_world(&bytes).unwrap();
    let post_snap = restored.snapshot();

    assert_eq!(hash_snapshot(&pre_snap), hash_snapshot(&post_snap));
    assert_eq!(
        post_snap.players[&p1].rig_poses.as_ref().map(Vec::len),
        Some(RIG_BONE_COUNT)
    );
    assert_eq!(post_snap.players[&p1].last_processed_input_seq, 15);
    assert_eq!(post_snap.hazards.len(), pre_snap.hazards.len());
    assert_eq!(post_snap.ground_items.len(), pre_snap.ground_items.len());
    assert_eq!(post_snap.ghosts.len(), pre_snap.ghosts.len());

    // Step both worlds 120 more ticks and assert identical determinism after restore.
    for _ in 0..120 {
        world.step(vec![]).unwrap();
        restored.step(vec![]).unwrap();
    }
    assert_eq!(
        hash_snapshot(&world.snapshot()),
        hash_snapshot(&restored.snapshot()),
        "restored world must stay deterministic with original world"
    );
}

#[test]
fn test_reconcile_player_state_preserves_velocity() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 5);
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

    world
        .reconcile_player_state(
            p1,
            [2.0, 1.5, -1.0],
            [0.0, 0.0, 0.0, 1.0],
            [4.5, 1.25, -2.5],
            [0.1, 0.5, -0.2],
            BMPlayerState::Running,
            72.0,
            100.0,
            0.85,
            1.4,
            99,
        )
        .unwrap();

    let snap = world.snapshot();
    let p = &snap.players[&p1];
    assert!((p.position[0] - 2.0).abs() < 1e-4);
    assert!(
        (p.linear_velocity[0] - 4.5).abs() < 1e-4,
        "velocity must not be zeroed"
    );
    assert!((p.linear_velocity[1] - 1.25).abs() < 1e-4);
    assert!((p.angular_velocity[1] - 0.5).abs() < 1e-4);
    assert!((p.muscle_strength - 0.85).abs() < 1e-4);
    assert_eq!(p.last_processed_input_seq, 99);
}

#[test]
fn test_update_grounded_airborne_vs_grounded() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 1);
    let p_air = Uuid::new_v4();
    let p_ground = Uuid::new_v4();
    world
        .add_player(
            p_air,
            "Air".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 4.5, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p_ground,
            "Ground".into(),
            "miu".into(),
            false,
            Vector3::new(2.0, 1.0, 0.0),
        )
        .unwrap();

    world.step(vec![]).unwrap();
    assert_eq!(
        world.is_player_grounded(p_air),
        Some(false),
        "airborne 12-body rig must NOT hit its own head/limb colliders"
    );

    for _ in 0..120 {
        world.step(vec![]).unwrap();
    }
    assert_eq!(
        world.is_player_grounded(p_ground),
        Some(true),
        "settled player on arena floor must be grounded"
    );
}

#[test]
fn test_ledge_grab_reach_hang_and_climb_onto_arena() {
    // Test climbing onto -X wall (facing +X) AND +X wall (facing -X) to prove non-hardcoded normal.
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 11);
    let p_west = Uuid::new_v4();
    let p_east = Uuid::new_v4();
    // VelvetValley half_extents = [6.5, 0.5, 4.5], floor_y = 0.0 -> walls at x = ±6.5.
    world
        .add_player(
            p_west,
            "West".into(),
            "bo".into(),
            true,
            Vector3::new(-6.95, -0.40, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p_east,
            "East".into(),
            "miu".into(),
            false,
            Vector3::new(6.95, -0.40, 0.0),
        )
        .unwrap();

    let mut grab_west = ClientInput::new(p_west, 1, 0);
    grab_west.look_yaw = FRAC_PI_2; // +X
    grab_west.flags = BMInputFlags::LEDGE_GRAB;

    let mut grab_east = ClientInput::new(p_east, 1, 0);
    grab_east.look_yaw = -FRAC_PI_2; // -X
    grab_east.flags = BMInputFlags::LEDGE_GRAB;

    world.step(vec![grab_west, grab_east]).unwrap();

    assert_eq!(
        world.snapshot().players[&p_west].state,
        BMPlayerState::LedgeHanging,
        "west player should enter LedgeHanging via 2-stage detection"
    );
    assert_eq!(
        world.snapshot().players[&p_east].state,
        BMPlayerState::LedgeHanging,
        "east player should enter LedgeHanging via 2-stage detection"
    );

    let mut saw_climbing = false;
    for _ in 0..90 {
        world.step(vec![]).unwrap();
        let st = world.snapshot().players[&p_west].state;
        if st == BMPlayerState::LedgeClimbing {
            saw_climbing = true;
        }
    }
    assert!(
        saw_climbing,
        "player should transition through LedgeClimbing"
    );

    let snap = world.snapshot();
    let west = &snap.players[&p_west];
    let east = &snap.players[&p_east];
    assert!(
        west.position[0] > -6.2 && west.position[1] > 0.30,
        "west player must climb onto arena (+X, +Y), got pos={:?}",
        west.position
    );
    assert!(
        east.position[0] < 6.2 && east.position[1] > 0.30,
        "east player must climb onto arena (-X, +Y), got pos={:?}",
        east.position
    );
}

#[test]
fn test_remove_player_zero_leaked_bodies() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 7);
    let base_bodies = world.rigid_body_count();
    let base_colliders = world.collider_count();
    let base_joints = world.impulse_joint_count();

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
    assert_eq!(world.rigid_body_count(), base_bodies + RIG_BONE_COUNT);
    assert_eq!(world.collider_count(), base_colliders + RIG_BONE_COUNT);
    assert_eq!(world.impulse_joint_count(), base_joints + 27);

    world.remove_player(p1).unwrap();
    assert_eq!(
        world.rigid_body_count(),
        base_bodies,
        "remove_player must leak 0 rigid bodies"
    );
    assert_eq!(
        world.collider_count(),
        base_colliders,
        "remove_player must leak 0 colliders"
    );
    assert_eq!(
        world.impulse_joint_count(),
        base_joints,
        "remove_player must leak 0 joints"
    );
}

#[test]
fn test_all_12_maps_have_8_to_10_well_spaced_spawns() {
    let maps = [
        BMMapId::SteamingDimsumTable,
        BMMapId::FloatingDuckyTub,
        BMMapId::GummySpringBox,
        BMMapId::TetCandyTray,
        BMMapId::BobaMilkTeaFactory,
        BMMapId::ToyTrainStation,
        BMMapId::VelvetValley,
        BMMapId::SweetCanyon,
        BMMapId::MarshmallowMaze,
        BMMapId::GummyPlains,
        BMMapId::CottonPeaks,
        BMMapId::BouncyArena,
    ];
    for map_id in maps {
        let cfg = load_map_config(&map_id);
        assert!(
            (8..=10).contains(&cfg.spawn_points.len()),
            "map {:?} must have 8-10 spawn points, got {}",
            map_id,
            cfg.spawn_points.len()
        );
        for i in 0..cfg.spawn_points.len() {
            for j in (i + 1)..cfg.spawn_points.len() {
                let a = Vector3::from(cfg.spawn_points[i]);
                let b = Vector3::from(cfg.spawn_points[j]);
                let dist = (a - b).magnitude();
                assert!(
                    dist >= 2.0,
                    "map {:?} spawn {i} and {j} too close: {dist:.2}m",
                    map_id
                );
            }
        }
    }
}

#[test]
fn test_start_match_and_reset_round_unstack_and_teleport_cohesively() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 12);
    let mut ids = Vec::new();
    for i in 0..8 {
        let id = Uuid::from_u128(100 + i as u128);
        world
            .add_player(
                id,
                format!("P{i}"),
                "bo".into(),
                i == 0,
                Vector3::new(0.0, 1.0, 0.0), // deliberately stacked!
            )
            .unwrap();
        ids.push(id);
    }
    world.start_match().unwrap();

    let snap = world.snapshot();
    for i in 0..ids.len() {
        for j in (i + 1)..ids.len() {
            let a = Vector3::from(snap.players[&ids[i]].position);
            let b = Vector3::from(snap.players[&ids[j]].position);
            assert!(
                (a - b).magnitude() >= 2.0,
                "start_match must unstack players: p{i}={a:?}, p{j}={b:?}"
            );
        }
        // Verify all 12 rig bodies stayed cohesive relative to pelvis!
        let pelvis = Vector3::from(snap.players[&ids[i]].position);
        let bone_positions = world.player_rig_positions(ids[i]).unwrap();
        for (b_idx, b_pos) in bone_positions.iter().enumerate() {
            let delta = Vector3::from(*b_pos) - pelvis - REST_OFFSETS[b_idx];
            assert!(
                delta.magnitude() < 1e-4,
                "bone {b_idx} out of cohesive offset after start_match"
            );
        }
    }

    // Perturb positions & reset_round -> verify cohesive teleport + zero velocity.
    world
        .teleport_player(ids[0], Vector3::new(1.0, 5.0, 1.0))
        .unwrap();
    world.step(vec![]).unwrap();
    world.reset_round();
    let after = world.snapshot();
    for id in &ids {
        let p = &after.players[id];
        assert_eq!(p.linear_velocity, [0.0, 0.0, 0.0]);
        assert_eq!(p.angular_velocity, [0.0, 0.0, 0.0]);
        let pelvis = Vector3::from(p.position);
        let bone_positions = world.player_rig_positions(*id).unwrap();
        for (b_idx, b_pos) in bone_positions.iter().enumerate() {
            let delta = Vector3::from(*b_pos) - pelvis - REST_OFFSETS[b_idx];
            assert!(
                delta.magnitude() < 1e-4,
                "bone {b_idx} out of cohesive offset after reset_round"
            );
        }
    }
}

#[test]
fn test_giant_plushies_scales_without_off_map_launch() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 3);
    let p1 = Uuid::new_v4();
    // Near arena edge (6.5 x 4.5): old `pos * 1.5` would launch to x=8.25, z=5.4 off-map!
    world
        .add_player(
            p1,
            "Edge".into(),
            "bo".into(),
            true,
            Vector3::new(5.5, 1.0, 3.6),
        )
        .unwrap();
    for _ in 0..60 {
        world.step(vec![]).unwrap();
    }
    let before = world.snapshot().players[&p1].position;

    world.apply_chaos_card(ChaosCardEffect {
        id: "giant_plushies".into(),
        name: "Giant Plushies".into(),
        duration: 1.0,
        effect_type: ChaosEffectType::GiantPlushies,
    });

    let right_after = world.snapshot().players[&p1].position;
    assert!(
        (right_after[0] - before[0]).abs() < 0.1 && (right_after[2] - before[2]).abs() < 0.1,
        "GiantPlushies must NOT multiply world (x, z) * 1.5 (before={before:?}, after={right_after:?})"
    );

    for _ in 0..80 {
        world.step(vec![]).unwrap();
    }
    assert_ne!(
        world.snapshot().players[&p1].state,
        BMPlayerState::Eliminated,
        "GiantPlushies must keep player safely on arena"
    );
}

#[test]
fn test_ice_floor_restores_per_map_friction() {
    let mut world = BMWorld::new(BMMapId::GummySpringBox, 3, 120.0, 9);
    let expected_friction = load_map_config(&BMMapId::GummySpringBox).arena.friction;
    assert!((expected_friction - 0.3).abs() < 1e-4);
    assert!((world.arena_floor_friction().unwrap() - expected_friction).abs() < 1e-4);

    world.apply_chaos_card(ChaosCardEffect {
        id: "ice_floor".into(),
        name: "Ice Floor".into(),
        duration: 0.5,
        effect_type: ChaosEffectType::IceFloor,
    });
    assert!((world.arena_floor_friction().unwrap() - 0.01).abs() < 1e-4);

    for _ in 0..40 {
        world.step(vec![]).unwrap();
    }
    assert!(
        (world.arena_floor_friction().unwrap() - expected_friction).abs() < 1e-4,
        "IceFloor expiry must restore per-map friction {expected_friction} (got {})",
        world.arena_floor_friction().unwrap()
    );
}

#[test]
fn test_bomb_rain_fuses_countdown_and_explode() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 17);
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

    world.apply_chaos_card(ChaosCardEffect {
        id: "bomb_rain".into(),
        name: "Bomb Rain".into(),
        duration: 5.0,
        effect_type: ChaosEffectType::BombRain,
    });
    assert_eq!(world.snapshot().ground_items.len(), 5);

    for _ in 0..150 {
        world.step(vec![]).unwrap();
    }
    assert!(
        world.snapshot().ground_items.is_empty(),
        "all BombRain bombs must count down fuse and explode"
    );
}

#[test]
fn test_ghost_movement_and_haunt() {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 21);
    let p1 = Uuid::new_v4();
    let p2 = Uuid::new_v4();
    world
        .add_player(
            p1,
            "GhostPlayer".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, -15.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(1.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    world.step(vec![]).unwrap();
    let _ = world.drain_events();

    let start_pos = world.snapshot().ghosts[0].position;
    let mut move_haunt = ClientInput::new(p1, 1, 1);
    move_haunt.move_x = 1.0;
    move_haunt.flags = BMInputFlags::JUMP | BMInputFlags::HAUNT;
    world.step(vec![move_haunt]).unwrap();
    for _ in 0..10 {
        world.step(vec![]).unwrap();
    }

    let snap = world.snapshot();
    let end_pos = snap.ghosts[0].position;
    assert!(
        end_pos[0] > start_pos[0] + 0.3 && end_pos[1] > start_pos[1] + 0.1,
        "ghost must move freely in 3D/2D (start={start_pos:?}, end={end_pos:?})"
    );
    assert!(
        !snap.ground_items.is_empty(),
        "ghost haunt must spawn a banana trap"
    );
    let events = world.drain_events();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, SimEvent::GhostHaunt { .. })),
        "SimEvent::GhostHaunt must be emitted"
    );
}

#[test]
fn test_moving_lid_and_tilt_platform_are_kinematic_solid() {
    let dimsum = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 1);
    let (lid_kin, lid_sensor) = dimsum.hazard_physics_info("moving_lid").unwrap();
    assert!(lid_kin, "moving_lid must be kinematic_position_based");
    assert!(
        !lid_sensor,
        "moving_lid must be a solid collider, not sensor"
    );

    let ducky = BMWorld::new(BMMapId::FloatingDuckyTub, 3, 120.0, 1);
    let (tilt_kin, tilt_sensor) = ducky.hazard_physics_info("tilt_platform").unwrap();
    assert!(tilt_kin, "tilt_platform must be kinematic_position_based");
    assert!(
        !tilt_sensor,
        "tilt_platform must be a solid collider, not sensor"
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
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();

    assert_eq!(world.snapshot().phase, BMPhase::Lobby);
    world.start_match().unwrap();
    assert_eq!(world.snapshot().phase, BMPhase::Countdown);

    // Countdown is 3.0s at 60Hz (180 ticks); allow a small margin for float rounding.
    for _ in 0..190 {
        world.step(vec![]).unwrap();
    }
    assert_eq!(world.snapshot().phase, BMPhase::Scramble);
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
    assert!(world
        .add_player(
            p1,
            "Alice2".into(),
            "miu".into(),
            false,
            Vector3::new(1.0, 1.0, 0.0)
        )
        .is_err());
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
    assert!(world.start_match().is_err());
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
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    for _ in 0..200 {
        world.step(vec![]).unwrap();
    }
    let mut input = ClientInput::new(p1, 1, 0);
    input.flags = BMInputFlags::DASH;
    input.move_x = 1.0;
    world.step(vec![input]).unwrap();
    let alice = &world.snapshot().players[&p1];
    assert!(alice.stamina < alice.max_stamina);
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
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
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
    assert_eq!(
        world.snapshot().players[&p1].state,
        BMPlayerState::Eliminated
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
            Vector3::new(-3.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            p2,
            "Bob".into(),
            "miu".into(),
            false,
            Vector3::new(3.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    for _ in 0..300 {
        world.step(vec![]).unwrap();
    }
    let snap = world.snapshot();
    assert_ne!(snap.phase, BMPhase::Countdown);
    assert_eq!(snap.round_number, 1);
}

#[test]
fn step_8p_performance_budget() {
    let mut world = BMWorld::new(BMMapId::SteamingDimsumTable, 3, 120.0, 42);
    let mut ids = Vec::new();
    for i in 0..8 {
        let id = Uuid::from_u128(500 + i as u128);
        world
            .add_player(
                id,
                format!("Bot{i}"),
                "bo".into(),
                i == 0,
                Vector3::new(0.0, 1.0, 0.0),
            )
            .unwrap();
        ids.push(id);
    }
    world.start_match().unwrap();

    #[cfg(debug_assertions)]
    let (warmup, ticks) = (10, 30);
    #[cfg(not(debug_assertions))]
    let (warmup, ticks) = (30, 180);

    for _ in 0..warmup {
        world.step(vec![]).unwrap();
    }

    let start = Instant::now();
    for t in 0..ticks {
        let inputs: Vec<ClientInput> = ids
            .iter()
            .enumerate()
            .map(|(i, &pid)| {
                let mut inp = ClientInput::new(pid, (t + 1) as u32, t as u32);
                let ang = (t as f32 * 0.05) + i as f32;
                inp.move_x = ang.cos() * 0.7;
                inp.move_z = ang.sin() * 0.7;
                inp
            })
            .collect();
        world.step(inputs).unwrap();
    }
    let elapsed = start.elapsed();
    let avg_ms = elapsed.as_secs_f64() * 1000.0 / ticks as f64;
    println!(
        "step_8p_performance_budget: {ticks} ticks, total={elapsed:?}, avg={avg_ms:.3} ms/tick"
    );

    #[cfg(not(debug_assertions))]
    assert!(
        avg_ms < 2.5,
        "release 8p 12-bone active ragdoll step exceeded 2.5 ms/tick budget: {avg_ms:.3} ms"
    );
    #[cfg(debug_assertions)]
    assert!(
        avg_ms < 250.0,
        "debug 8p 12-bone active ragdoll step exceeded bounded debug budget: {avg_ms:.3} ms"
    );
}
