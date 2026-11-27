use bm_protocol::{BMGameMode, BMInputFlags, BMMapId, ClientInput, RIG_BONE_COUNT};
use bm_sim::{
    game_mode_from_wasm_index, BMWorld, BotDifficulty, SimEvent, Vector3, WasmStepResult,
};
use uuid::Uuid;

#[test]
fn test_wasm_mode_index_covers_all_modes() {
    assert_eq!(game_mode_from_wasm_index(0), BMGameMode::PlushieKnockout);
    assert_eq!(game_mode_from_wasm_index(1), BMGameMode::ColorRush);
    assert_eq!(game_mode_from_wasm_index(2), BMGameMode::GummyCandyRush);
    assert_eq!(game_mode_from_wasm_index(3), BMGameMode::PartyCup);
    assert_eq!(
        game_mode_from_wasm_index(u8::MAX),
        BMGameMode::PlushieKnockout
    );
}

#[test]
fn test_local_match_with_bots_runs_and_emits_events() {
    let mut world = BMWorld::new_with_mode(
        game_mode_from_wasm_index(0),
        BMMapId::SteamingDimsumTable,
        3,
        60.0,
        12345,
        false,
    );

    let player_id = Uuid::new_v4();
    let bot_ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];

    world
        .add_player(
            player_id,
            "Player".into(),
            "bo".into(),
            true,
            Vector3::new(-2.0, 1.2, 0.0),
        )
        .unwrap();

    for (idx, &bot_id) in bot_ids.iter().enumerate() {
        let angle = (idx as f32 + 1.0) * std::f32::consts::FRAC_PI_2;
        world
            .add_bot(
                bot_id,
                format!("Bot {}", idx + 1),
                "miu".into(),
                BotDifficulty::parse("medium"),
                Vector3::new(angle.cos() * 2.2, 1.2, angle.sin() * 2.2),
            )
            .unwrap();
    }

    world.start_match().unwrap();
    let initial_events = world.drain_events();
    assert!(
        !initial_events.is_empty(),
        "start_match must emit initial PhaseChange event"
    );

    let initial_bot_positions: Vec<[f32; 3]> = {
        let snap = world.snapshot();
        bot_ids.iter().map(|id| snap.players[id].position).collect()
    };

    for tick in 1..=240u32 {
        let mut input = ClientInput::new(player_id, tick, tick);
        input.move_x = 1.0;
        input.flags = BMInputFlags::MOVE_RIGHT;
        if tick % 20 == 0 {
            input.flags |= BMInputFlags::SLAP;
        }
        world.step(vec![input]).unwrap();
    }

    let snap = world.snapshot();

    // At least one bot must have moved autonomously once Scramble begins
    let any_bot_moved = bot_ids.iter().enumerate().any(|(i, id)| {
        let cur = snap.players[id].position;
        let init = initial_bot_positions[i];
        let dx = cur[0] - init[0];
        let dz = cur[2] - init[2];
        (dx * dx + dz * dz).sqrt() > 0.25
    });
    assert!(
        any_bot_moved,
        "bots must move autonomously during 240 ticks (Countdown + Scramble)"
    );

    // Verify 12 valid normalized quaternions for player and all active bots
    for id in std::iter::once(player_id).chain(bot_ids.iter().copied()) {
        let ps = &snap.players[&id];
        if let Some(rig_poses) = &ps.rig_poses {
            assert_eq!(
                rig_poses.len(),
                RIG_BONE_COUNT,
                "rig_poses must have 12 quaternions"
            );
            for (bone_i, q) in rig_poses.iter().enumerate() {
                assert!(
                    q.iter().all(|v| v.is_finite()),
                    "bone {bone_i} quaternion must be finite"
                );
                let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                assert!(
                    (norm - 1.0).abs() < 1e-3,
                    "bone {bone_i} quaternion must be unit length (norm={norm})"
                );
            }
        }
    }
}

#[test]
fn test_step_with_events_envelope_serializes_snapshot_and_events() {
    let mut world = BMWorld::new_with_mode(
        game_mode_from_wasm_index(0),
        BMMapId::BouncyArena,
        3,
        60.0,
        99,
        false,
    );
    let attacker = Uuid::new_v4();
    let victim = Uuid::new_v4();

    world
        .add_player(
            attacker,
            "Attacker".into(),
            "bo".into(),
            true,
            Vector3::new(0.0, 1.2, 0.0),
        )
        .unwrap();
    world
        .add_player(
            victim,
            "Victim".into(),
            "miu".into(),
            false,
            Vector3::new(0.85, 1.2, 0.0),
        )
        .unwrap();
    world.start_match().unwrap();

    // Drain initial phase change so we capture step events cleanly
    let mut collected_events: Vec<SimEvent> = world.drain_events();

    for tick in 1..=45u32 {
        let mut inp = ClientInput::new(attacker, tick, tick);
        inp.look_yaw = std::f32::consts::FRAC_PI_2;
        inp.move_x = 0.5;
        inp.flags = BMInputFlags::MOVE_RIGHT;
        if tick == 20 || tick == 35 {
            inp.flags |= BMInputFlags::SLAP;
        }
        world.step(vec![inp]).unwrap();
        collected_events.extend(world.drain_events());
    }

    let envelope = WasmStepResult {
        snapshot: world.snapshot(),
        events: collected_events,
    };
    let json = serde_json::to_string(&envelope).expect("WasmStepResult must serialize");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");

    assert!(
        parsed.get("snapshot").is_some(),
        "envelope must have snapshot"
    );
    assert!(parsed.get("events").is_some(), "envelope must have events");
    assert!(
        parsed["events"].is_array(),
        "events field must be a JSON array"
    );
    assert!(
        !parsed["events"].as_array().unwrap().is_empty(),
        "events array should contain emitted SimEvents"
    );
}
