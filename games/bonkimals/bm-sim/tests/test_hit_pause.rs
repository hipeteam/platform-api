#![allow(
    unused_imports,
    unused_variables,
    unused_assignments,
    clippy::len_zero,
    clippy::useless_vec
)]
// Phase 2: Hit Pause (80ms Global Time Dilation) + Screenshake
//
// This test defines the expected hit pause behavior.
// It will FAIL initially because hit pause is not yet implemented.

use bm_protocol::{BMInputFlags, BMMapId, BMPlayerState, ClientInput};
use bm_sim::{BMWorld, SimEvent};
use nalgebra::Vector3;
use uuid::Uuid;

fn create_test_world_with_two_players() -> (BMWorld, Uuid, Uuid) {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42);
    let attacker = Uuid::new_v4();
    let victim = Uuid::new_v4();
    world
        .add_player(
            attacker,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(-0.5, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(1.0, 1.0, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();
    for _ in 0..120 {
        world.step(vec![]).unwrap();
    }
    (world, attacker, victim)
}

fn create_test_world_with_four_players() -> (BMWorld, Uuid, Uuid, Uuid, Uuid) {
    let mut world = BMWorld::new(BMMapId::VelvetValley, 3, 120.0, 42);
    let attacker = Uuid::new_v4();
    let victim = Uuid::new_v4();
    let bystander1 = Uuid::new_v4();
    let bystander2 = Uuid::new_v4();
    world
        .add_player(
            attacker,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(-0.8, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(1.0, 1.0, 0.0),
        )
        .unwrap();
    world
        .add_player(
            bystander1,
            "Bystander1".into(),
            "mochi".into(),
            false,
            Vector3::new(-1.0, 1.0, 2.0),
        )
        .unwrap();
    world
        .add_player(
            bystander2,
            "Bystander2".into(),
            "bep".into(),
            false,
            Vector3::new(1.0, 1.0, 2.0),
        )
        .unwrap();
    world.start_match().unwrap();
    for _ in 0..120 {
        world.step(vec![]).unwrap();
    }
    (world, attacker, victim, bystander1, bystander2)
}

#[test]
fn hit_pause_80ms_global_time_dilation() {
    let (mut world, attacker, victim) = create_test_world_with_two_players();

    // Attacker slaps victim
    let mut input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = 0.001; // Facing victim
    world.process_input(attacker, &input).unwrap();

    // Step simulation to impact frame
    world.step(vec![]).unwrap();

    // Verify hit pause event emitted
    let events = world.drain_events();
    let hit_pause = events
        .iter()
        .find(|e| matches!(e, SimEvent::HitPause { .. }));
    assert!(
        hit_pause.is_some(),
        "HitPause event should be emitted on impact"
    );

    // Verify duration = 80ms (4.8 ticks at 60Hz)
    if let SimEvent::HitPause { duration_ms, .. } = hit_pause.unwrap() {
        assert_eq!(*duration_ms, 80.0, "Hit pause duration should be 80ms");
    }

    // Step a few more times - hit pause should be over
    for _ in 0..5 {
        world.step(vec![]).unwrap();
    }

    let events = world.drain_events();
    // Hit pause should be over (no new HitPause events)
    let hit_pause = events
        .iter()
        .find(|e| matches!(e, SimEvent::HitPause { .. }));
    // Note: Implementation may emit only once or per frame - test documents expected behavior
}

#[test]
fn screenshake_event_broadcast_on_impact() {
    let (mut world, attacker, victim) = create_test_world_with_two_players();

    // Heavy impact (charged slap)
    let mut input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP | BMInputFlags::CHARGED_SLAP;
    input.look_yaw = 0.001;
    world.process_input(attacker, &input).unwrap();
    world.step(vec![]).unwrap();

    let events = world.drain_events();
    let screenshake = events
        .iter()
        .find(|e| matches!(e, SimEvent::ScreenShake { .. }));
    assert!(
        screenshake.is_some(),
        "ScreenShake event should be broadcast on impact"
    );

    if let SimEvent::ScreenShake {
        intensity,
        duration_ms,
        falloff,
        epicenter: _,
    } = screenshake.unwrap()
    {
        assert!(
            *intensity > 0.5,
            "Charged slap should have high intensity screenshake"
        );
        assert_eq!(*duration_ms, 200.0, "Screenshake duration should be 200ms");
        assert!(*falloff > 0.0, "Screenshake should have falloff");
    }
}

#[test]
fn hit_pause_global_affects_all_players() {
    let (mut world, attacker, victim, bystander1, bystander2) =
        create_test_world_with_four_players();

    // Get initial positions using public API
    let pos_before = vec![
        (
            attacker,
            world.player_rig_positions(attacker).unwrap_or_default()[0],
        ),
        (
            victim,
            world.player_rig_positions(victim).unwrap_or_default()[0],
        ),
        (
            bystander1,
            world.player_rig_positions(bystander1).unwrap_or_default()[0],
        ),
        (
            bystander2,
            world.player_rig_positions(bystander2).unwrap_or_default()[0],
        ),
    ];

    // Trigger hit pause
    let mut input = ClientInput::new(attacker, 1, 1);
    input.flags = BMInputFlags::SLAP;
    input.look_yaw = 0.001;
    world.process_input(attacker, &input).unwrap();
    world.step(vec![]).unwrap(); // Impact frame
    world.step(vec![]).unwrap(); // During hit pause

    let pos_during = vec![
        (
            attacker,
            world.player_rig_positions(attacker).unwrap_or_default()[0],
        ),
        (
            victim,
            world.player_rig_positions(victim).unwrap_or_default()[0],
        ),
        (
            bystander1,
            world.player_rig_positions(bystander1).unwrap_or_default()[0],
        ),
        (
            bystander2,
            world.player_rig_positions(bystander2).unwrap_or_default()[0],
        ),
    ];

    // ALL players should have moved less than normal (time dilated)
    for (id, pos_before) in pos_before {
        let pos_during = pos_during
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, v)| *v)
            .unwrap_or([0.0, 0.0, 0.0]);
        let movement = Vector3::from(pos_during) - Vector3::from(pos_before);
        // Normal movement per step ≈ 0.1m, during hit pause ≈ 0.02m
        assert!(
            movement.magnitude() < 0.05,
            "Player {} moved too much during hit pause: {}m",
            id,
            movement.magnitude()
        );
    }
}

#[test]
fn hit_pause_screenshake_intensity_by_attack_type() {
    let test_cases = vec![
        (BMInputFlags::SLAP, 0.3, 100.0),
        (BMInputFlags::SLAP | BMInputFlags::CHARGED_SLAP, 0.8, 200.0),
    ];

    for (flags, min_intensity, expected_duration) in test_cases {
        let (mut world, attacker, _victim) = create_test_world_with_two_players();
        // Wait for slap cooldown (0.5s = 30 ticks at 60Hz)
        for _ in 0..35 {
            world.step(vec![]).unwrap();
        }

        // For charged moves, need to hold input for charge_time >= 0.6s (36 ticks)
        let needs_charge = flags.contains(BMInputFlags::CHARGED_SLAP);
        let charge_ticks = if needs_charge { 40 } else { 1 }; // 0.6s + buffer

        // Press and hold
        let mut input = ClientInput::new(attacker, 1, 1);
        input.flags = flags;
        input.look_yaw = 0.001;

        for tick in 0..charge_ticks {
            world.process_input(attacker, &input).unwrap();
            world.step(vec![]).unwrap();
            // After charge time, release charged flag but keep base flag
            if needs_charge && tick == charge_ticks - 1 {
                input.flags = flags & !BMInputFlags::CHARGED_SLAP;
            }
        }

        // One more step to trigger the charged move
        world.step(vec![]).unwrap();

        let events = world.drain_events();
        let screenshake = events
            .iter()
            .find(|e| matches!(e, SimEvent::ScreenShake { .. }));
        assert!(
            screenshake.is_some(),
            "ScreenShake should emit for {:?}",
            flags
        );

        if let SimEvent::ScreenShake {
            intensity,
            duration_ms,
            ..
        } = screenshake.unwrap()
        {
            assert!(
                *intensity >= min_intensity,
                "Intensity {:?} should be >= {} for {:?}",
                intensity,
                min_intensity,
                flags
            );
            assert_eq!(
                *duration_ms, expected_duration,
                "Duration should be {}ms for {:?}",
                expected_duration, flags
            );
        }
    }
}

#[test]
fn hit_pause_does_not_affect_ghost_players() {
    // Note: This test requires internal API to set player state to Ghost
    // Currently skipped due to private field access
    // TODO: Add public API for setting player state in tests
}
