use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use bm_protocol::{
    decode_binary_packet, BMGameMode, BMMapId, BMPhase, BMPlayerState, BinaryPacketPayload,
    ClientInput, PlayerSnapshot, PodiumEntry, ServerMessage, ServerMessageType, RIG_BONE_COUNT,
};
use bm_realtime::{
    build_bm_router, build_bm_state, build_sorted_match_player_records, clamp_mash_count, cors,
    sim_event_to_server_message, spawn_room_actor, step_room_supervised, RoomBroadcast,
    RoomManager, RoomManagerConfig, RoomSimulation, RoomState, MAX_MASH_PER_MESSAGE,
};
use bm_sim::SimEvent;
use chrono::Utc;
use core_auth::AuthService;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

#[test]
fn test_create_room_duplicate_player_fails() {
    let mgr = RoomManager::new(RoomManagerConfig::default());
    let p = Uuid::new_v4();
    mgr.create_room(p, "Alice".into(), "bo".into(), None, false)
        .unwrap();
    let result = mgr.create_room(p, "Alice2".into(), "miu".into(), None, false);
    assert!(result.is_err(), "player already in room should fail");
}

#[test]
fn test_room_join_leave_flow() {
    let mgr = RoomManager::new(RoomManagerConfig::default());
    let host = Uuid::new_v4();
    let (code, _) = mgr
        .create_room(host, "Alice".into(), "bo".into(), None, false)
        .unwrap();
    let p2 = Uuid::new_v4();
    mgr.join_room(&code, p2, "Bob".into(), "miu".into(), None, false)
        .unwrap();
    let code_left = mgr.leave_room(p2).unwrap();
    assert_eq!(code_left, code);
}

#[test]
fn test_host_migration_on_leave() {
    let config = RoomManagerConfig {
        host_migration_grace_seconds: 0,
        ..Default::default()
    };
    let mgr = RoomManager::new(config);
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let (code, _) = mgr
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    mgr.join_room(&code, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();

    mgr.leave_room(host).unwrap();
    mgr.try_migrate_host(&code).unwrap();

    {
        let room = mgr.get_room(&code).unwrap();
        let room = room.read();
        assert_eq!(room.host_id, Some(guest), "guest should be new host");
        assert_eq!(room.state, RoomState::Waiting);
    }
}

#[test]
fn test_rematch_requires_finished_and_host() {
    let mgr = RoomManager::new(RoomManagerConfig::default());
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let (code, _) = mgr
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    mgr.join_room(&code, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();
    mgr.set_ready(host, true).unwrap();
    mgr.set_ready(guest, true).unwrap();
    mgr.start_game(host).unwrap();

    // Not finished yet -> rematch rejected.
    assert!(
        mgr.rematch(host).is_err(),
        "rematch before the match is finished should fail"
    );

    // Force the room into the Finished state (as the tick loop would).
    {
        let room = mgr.get_room(&code).unwrap();
        room.write().state = RoomState::Finished;
    }

    // Only the host may rematch.
    assert!(
        mgr.rematch(guest).is_err(),
        "non-host rematch should be rejected"
    );

    // Host rematch succeeds and re-enters Countdown.
    mgr.rematch(host).unwrap();
    let room = mgr.get_room(&code).unwrap();
    let room = room.read();
    assert_eq!(
        room.state,
        RoomState::Countdown,
        "rematch should re-enter countdown"
    );
}

fn sample_player_snapshot(id: Uuid, name: &str, score: u32, round_wins: u32) -> PlayerSnapshot {
    PlayerSnapshot {
        id,
        name: name.to_string(),
        plushie_type: "bo".to_string(),
        position: [0.0, 1.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        linear_velocity: [0.0; 3],
        angular_velocity: [0.0; 3],
        state: BMPlayerState::Idle,
        stamina: 100.0,
        max_stamina: 100.0,
        score,
        round_wins,
        is_host: false,
        is_eliminated: false,
        rig_poses: None,
        look_yaw: 0.0,
        last_processed_input_seq: 0,
        muscle_strength: 1.0,
        dizzy: 0.0,
        ko_remaining: 0.0,
        grab_left_active: false,
        grab_right_active: false,
        held_item: None,
        team_id: None,
        color: None,
        accessory: "none".to_string(),
        is_bot: false,
    }
}

#[tokio::test]
async fn test_disconnect_marks_offline_and_reconnect_restores_within_15s_grace() {
    let auth = Arc::new(AuthService::from_env());
    let state = build_bm_state(
        auth.clone(),
        None,
        cors::parse_allowed_origins("https://hippo.vercel.app"),
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let (code, _) = state
        .room_manager
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    state
        .room_manager
        .join_room(&code, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();

    // Disconnecting keeps player slot + host during 15s grace.
    state.room_manager.mark_disconnected(&code, host);
    {
        let room = state.room_manager.get_room(&code).unwrap();
        let guard = room.read();
        assert_eq!(guard.host_id, Some(host));
        assert!(!guard.players[&host].connected);
        assert_eq!(guard.players.len(), 2);
    }

    // Reconnect HTTP endpoint with host's room JWT restores connected state.
    let (token, _) = auth.issue_bm_room_token(host, &code, false).unwrap();
    let resp = build_bm_router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/bonkimals/rooms/{code}/reconnect"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    {
        let room = state.room_manager.get_room(&code).unwrap();
        let guard = room.read();
        assert!(guard.players[&host].connected);
        assert_eq!(guard.host_id, Some(host));
    }

    // Once grace expires (simulated via grace=0s), eviction removes host & migrates to guest.
    let mgr_fast = RoomManager::new(RoomManagerConfig {
        host_migration_grace_seconds: 0,
        ..RoomManagerConfig::default()
    });
    let (code2, _) = mgr_fast
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    mgr_fast
        .join_room(&code2, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();
    mgr_fast.mark_disconnected(&code2, host);
    std::thread::sleep(Duration::from_millis(5));
    let evicted = mgr_fast.evict_expired_disconnects(&code2);
    assert_eq!(evicted, vec![host]);
    let room2 = mgr_fast.get_room(&code2).unwrap();
    let guard2 = room2.read();
    assert_eq!(guard2.host_id, Some(guest));
    assert!(guard2.players[&guest].is_host);
}

#[test]
fn test_match_persistence_sorts_by_round_wins_then_score() {
    let p_low_rounds_high_score = Uuid::from_u128(1);
    let p_two_rounds_low_score = Uuid::from_u128(2);
    let p_two_rounds_high_score = Uuid::from_u128(3);

    let players = vec![
        sample_player_snapshot(p_low_rounds_high_score, "Alpha", 900, 1),
        sample_player_snapshot(p_two_rounds_low_score, "Beta", 100, 2),
        sample_player_snapshot(p_two_rounds_high_score, "Gamma", 250, 2),
    ];
    let guest_map = BTreeMap::new();
    let mut connected_map = BTreeMap::new();
    connected_map.insert(p_low_rounds_high_score, false);
    connected_map.insert(p_two_rounds_low_score, true);
    connected_map.insert(p_two_rounds_high_score, true);

    let records = build_sorted_match_player_records(
        "match-1",
        &players,
        &guest_map,
        &connected_map,
        Utc::now(),
    );
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].subject_id, p_two_rounds_high_score.to_string());
    assert_eq!(records[0].placement, 1);
    assert_eq!(records[0].outcome, "win");
    assert_eq!(records[1].subject_id, p_two_rounds_low_score.to_string());
    assert_eq!(records[1].placement, 2);
    assert_eq!(records[1].outcome, "loss");
    assert_eq!(records[2].subject_id, p_low_rounds_high_score.to_string());
    assert_eq!(records[2].placement, 3);
    assert_eq!(records[2].connected_end_state, "disconnected");
}

#[test]
fn test_mash_dos_cap_and_panic_supervisor_isolation() {
    assert_eq!(clamp_mash_count(0), 0);
    assert_eq!(clamp_mash_count(4), 4);
    assert_eq!(clamp_mash_count(MAX_MASH_PER_MESSAGE as u64), 10);
    assert_eq!(clamp_mash_count(99_999), MAX_MASH_PER_MESSAGE);

    let mut sim = RoomSimulation::new(
        BMGameMode::PlushieKnockout,
        BMMapId::VelvetValley,
        3,
        3,
        120.0,
        42,
    );
    let ok = step_room_supervised(&mut sim, "TEST01");
    assert!(ok.is_ok());

    // Simulate an unexpected panic inside a room step closure and verify isolation.
    let mut bad_sim = RoomSimulation::new(
        BMGameMode::PlushieKnockout,
        BMMapId::VelvetValley,
        3,
        3,
        120.0,
        43,
    );
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = step_room_supervised(&mut bad_sim, "TEST02");
        panic!("simulated room tick panic");
    }));
    assert!(panicked.is_err());
    // Sibling room continues stepping normally.
    assert!(step_room_supervised(&mut sim, "TEST01").is_ok());
}

#[tokio::test]
async fn test_actor_20hz_binary_snapshot_and_all_server_events() {
    let state = build_bm_state(
        Arc::new(AuthService::from_env()),
        None,
        cors::parse_allowed_origins("https://hippo.vercel.app"),
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let (code, _) = state
        .room_manager
        .create_room(host, "Host".into(), "bo".into(), None, false)
        .unwrap();
    state
        .room_manager
        .join_room(&code, guest, "Guest".into(), "miu".into(), None, false)
        .unwrap();
    state.room_manager.set_ready(host, true).unwrap();
    state.room_manager.set_ready(guest, true).unwrap();
    state.room_manager.start_game(host).unwrap();

    let mut rx = state.room_manager.subscribe_room(&code).unwrap();
    {
        let room = state.room_manager.get_room(&code).unwrap();
        let mut guard = room.write();
        if let Some(ref mut sim) = guard.simulation {
            sim.queue_input(ClientInput::new(host, 42, 1));
        }
    }
    spawn_room_actor(code.clone(), state.clone());

    let mut saw_binary_snapshot = false;
    let mut saw_input_ack_text = false;
    let mut saw_input_ack_binary = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline
        && !(saw_binary_snapshot && saw_input_ack_text && saw_input_ack_binary)
    {
        if let Ok(Ok(msg)) = tokio::time::timeout(Duration::from_millis(250), rx.recv()).await {
            match msg {
                RoomBroadcast::Binary(bytes) => {
                    let pkt = decode_binary_packet(&bytes).unwrap();
                    match pkt.payload {
                        BinaryPacketPayload::Snapshot(compact) => {
                            assert_eq!(compact.room_code, code);
                            assert_eq!(compact.players.len(), 2);
                            for p in &compact.players {
                                let poses = p
                                    .rig_poses
                                    .as_ref()
                                    .expect("active players have 12 rig poses");
                                assert_eq!(poses.len(), RIG_BONE_COUNT);
                            }
                            saw_binary_snapshot = true;
                        }
                        BinaryPacketPayload::InputAck {
                            player_id,
                            last_processed_input_seq,
                            ..
                        } => {
                            if player_id == host && last_processed_input_seq == 42 {
                                saw_input_ack_binary = true;
                            }
                        }
                        BinaryPacketPayload::Input(_) | BinaryPacketPayload::DeltaSnapshot(_) => {}
                    }
                }
                RoomBroadcast::Text(txt) => {
                    if let Ok(srv) = serde_json::from_str::<ServerMessage>(&txt) {
                        if srv.message_type == ServerMessageType::InputAck
                            && srv.payload["last_processed_input_seq"].as_u64() == Some(42)
                        {
                            saw_input_ack_text = true;
                        }
                    }
                }
            }
        }
    }
    assert!(
        saw_binary_snapshot,
        "20Hz actor must emit binary Snapshot packets"
    );
    assert!(saw_input_ack_text, "actor must emit JSON InputAck events");
    assert!(
        saw_input_ack_binary,
        "actor must emit binary InputAck packets"
    );

    // Stop actor cleanly by finishing room state.
    if let Some(room) = state.room_manager.get_room(&code) {
        room.write().state = RoomState::Finished;
    }

    // Verify all SimEvent variants map to their matching ServerMessageType.
    let p_id = Uuid::new_v4();
    let item_id = Uuid::new_v4();
    let ghost_id = Uuid::new_v4();
    let podium = vec![PodiumEntry {
        player_id: p_id,
        name: "P1".into(),
        plushie_type: "bo".into(),
        placement: 1,
        round_wins: 1,
        score: 100,
        is_host: true,
        is_eliminated: false,
    }];
    let mappings = [
        (
            SimEvent::PhaseChange {
                from: BMPhase::Countdown,
                to: BMPhase::Scramble,
                round_number: 1,
            },
            ServerMessageType::PhaseChange,
        ),
        (
            SimEvent::RoundEnd {
                round_number: 1,
                winner_id: Some(p_id),
                podium: podium.clone(),
            },
            ServerMessageType::RoundEnd,
        ),
        (
            SimEvent::MatchEnd {
                winner_id: Some(p_id),
                podium,
            },
            ServerMessageType::MatchEnd,
        ),
        (
            SimEvent::ChaosCard {
                id: "ice_floor".into(),
                name: "Ice Floor".into(),
                duration: 15.0,
            },
            ServerMessageType::ChaosCard,
        ),
        (
            SimEvent::SkillTriggered {
                player_id: p_id,
                plushie_type: "bo".into(),
                position: [0.0; 3],
                look_yaw: 0.0,
            },
            ServerMessageType::SkillTriggered,
        ),
        (
            SimEvent::ItemSpawned {
                item_id,
                item_type: "banana".into(),
                position: [0.0; 3],
            },
            ServerMessageType::ItemSpawned,
        ),
        (
            SimEvent::ItemPickedUp {
                item_id,
                item_type: "banana".into(),
                player_id: p_id,
            },
            ServerMessageType::ItemPickedUp,
        ),
        (
            SimEvent::ItemUsed {
                item_id,
                item_type: "banana".into(),
                player_id: Some(p_id),
                position: [0.0; 3],
            },
            ServerMessageType::ItemUsed,
        ),
        (
            SimEvent::GhostHaunt {
                ghost_id,
                player_id: p_id,
                target_player_id: None,
                position: [0.0; 3],
            },
            ServerMessageType::GhostHaunt,
        ),
    ];
    for (ev, expected) in &mappings {
        let msg = sim_event_to_server_message(ev);
        assert_eq!(msg.message_type, *expected);
    }
}
