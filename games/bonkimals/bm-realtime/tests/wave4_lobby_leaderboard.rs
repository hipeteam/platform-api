use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bm_protocol::{
    BMGameMode, BMMapId, ClientMessageType, ConfigureBotsPayload, EmotePayload, RoomSnapshot,
    SelectTeamPayload, ServerMessageType, UpdateConfigPayload, UpdateCustomizationPayload,
};
use bm_realtime::{
    cors,
    http_auth::{build_bm_state, AppState},
    http_routes::build_bm_router,
    ws_dispatch,
};
use core_auth::AuthService;
use std::sync::Arc;
use tokio::sync::mpsc;
use tower::ServiceExt;
use uuid::Uuid;

fn test_state() -> Arc<AppState> {
    let auth = Arc::new(AuthService::from_env());
    build_bm_state(
        auth,
        None,
        cors::parse_allowed_origins("https://hippo.vercel.app"),
    )
}

#[tokio::test]
async fn test_ws_lobby_config_customization_team_bots_and_solo_start() {
    let state = test_state();
    let host_id = Uuid::new_v4();
    let guest_id = Uuid::new_v4();
    let (code, _) = state
        .room_manager
        .create_room(host_id, "Host".into(), "bo".into(), None, false)
        .unwrap();
    state
        .room_manager
        .join_room(&code, guest_id, "Guest".into(), "miu".into(), None, false)
        .unwrap();

    // Non-host cannot update_config or configure_bots
    assert!(state
        .room_manager
        .update_config(
            &code,
            guest_id,
            UpdateConfigPayload {
                mode: Some(BMGameMode::ColorRush),
                ..Default::default()
            }
        )
        .is_err());
    assert!(state
        .room_manager
        .configure_bots(
            &code,
            guest_id,
            ConfigureBotsPayload {
                bot_count: 2,
                bot_difficulty: Some("chaotic".into())
            }
        )
        .is_err());

    // Host updates config & bots; both players customize & pick teams
    state
        .room_manager
        .update_config(
            &code,
            host_id,
            UpdateConfigPayload {
                mode: Some(BMGameMode::GummyCandyRush),
                map_id: Some(BMMapId::BobaMilkTeaFactory),
                max_rounds: Some(4),
                team_mode: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    state
        .room_manager
        .configure_bots(
            &code,
            host_id,
            ConfigureBotsPayload {
                bot_count: 2,
                bot_difficulty: Some("chaotic".into()),
            },
        )
        .unwrap();
    state
        .room_manager
        .update_customization(
            &code,
            guest_id,
            UpdateCustomizationPayload {
                plushie_type: Some("hatde".into()),
                color: Some("#ff88aa".into()),
                accessory: Some("crown".into()),
            },
        )
        .unwrap();
    state
        .room_manager
        .select_team(&code, host_id, SelectTeamPayload { team_id: Some(0) })
        .unwrap();
    state
        .room_manager
        .select_team(&code, guest_id, SelectTeamPayload { team_id: Some(1) })
        .unwrap();
    state.room_manager.set_ready(guest_id, true).unwrap();

    // Verify RoomState payload carries config + customization + teams
    let payload = state
        .room_manager
        .get_room(&code)
        .unwrap()
        .read()
        .build_state_payload();
    assert_eq!(payload["config"]["mode"], "gummy_candy_rush");
    assert_eq!(payload["config"]["team_mode"], true);
    assert_eq!(payload["config"]["bot_count"], 2);
    assert_eq!(payload["config"]["bot_difficulty"], "chaotic");

    // Start game spawns 2 humans + 2 bots with customization & team assignments
    state.room_manager.start_game(host_id).unwrap();
    let room_arc = state.room_manager.get_room(&code).unwrap();
    let snap: RoomSnapshot = {
        let room = room_arc.read();
        room.simulation.as_ref().unwrap().get_snapshot(&code)
    };
    assert_eq!(snap.players.len(), 4);
    assert_eq!(snap.bot_count, 2);
    assert_eq!(snap.bot_difficulty, "chaotic");
    assert!(snap.team_mode);
    assert_eq!(snap.players.iter().filter(|p| p.is_bot).count(), 2);
    let g_snap = snap.players.iter().find(|p| p.id == guest_id).unwrap();
    assert_eq!(g_snap.plushie_type, "hatde");
    assert_eq!(g_snap.color.as_deref(), Some("#ff88aa"));
    assert_eq!(g_snap.accessory, "crown");
    assert_eq!(g_snap.team_id, Some(1));
}

#[tokio::test]
async fn test_solo_human_with_bots_can_start_and_emote_broadcasts() {
    let state = test_state();
    let host_id = Uuid::new_v4();
    let (code, _) = state
        .room_manager
        .create_room(host_id, "Solo".into(), "bo".into(), None, false)
        .unwrap();
    let mut rx = state.room_manager.subscribe_room(&code).unwrap();
    let (direct_tx, _direct_rx) = mpsc::unbounded_channel();
    let mut player_opt = Some(host_id);
    let mut explicit_left = false;

    // Configure 3 bots via WS dispatch
    let bots_msg = serde_json::json!({
        "message_type": ClientMessageType::ConfigureBots,
        "payload": ConfigureBotsPayload {
            bot_count: 3,
            bot_difficulty: Some("normal".into()),
        }
    })
    .to_string();
    ws_dispatch::handle_client_text_message(
        &state,
        &state.room_manager,
        &code,
        None,
        &direct_tx,
        &mut player_opt,
        &mut explicit_left,
        &bots_msg,
    )
    .await;

    // Solo human can start because bot_count == 3 -> 4 total players
    state.room_manager.start_game(host_id).unwrap();
    let snap = state
        .room_manager
        .get_room(&code)
        .unwrap()
        .read()
        .simulation
        .as_ref()
        .unwrap()
        .get_snapshot(&code);
    assert_eq!(snap.players.len(), 4);

    // Emote WS message broadcasts ServerMessageType::EmoteTriggered
    let emote_msg = serde_json::json!({
        "message_type": ClientMessageType::Emote,
        "payload": EmotePayload {
            emote_id: Some("dance".into()),
            emote_index: Some(2),
        }
    })
    .to_string();
    ws_dispatch::handle_client_text_message(
        &state,
        &state.room_manager,
        &code,
        None,
        &direct_tx,
        &mut player_opt,
        &mut explicit_left,
        &emote_msg,
    )
    .await;

    let mut saw_emote = false;
    while let Ok(b) = rx.try_recv() {
        if let bm_realtime::room_types::RoomBroadcast::Text(json_str) = b {
            let v: serde_json::Value = serde_json::from_str(&json_str).unwrap();
            if v["message_type"] == serde_json::to_value(ServerMessageType::EmoteTriggered).unwrap()
            {
                assert_eq!(v["payload"]["emote_index"], 2);
                saw_emote = true;
            }
        }
    }
    assert!(
        saw_emote,
        "Emote must broadcast ServerMessageType::EmoteTriggered"
    );
}

#[tokio::test]
async fn test_leaderboard_route_returns_empty_array_when_db_unconfigured() {
    let state = test_state();
    let router = build_bm_router(state);
    let response = router
        .oneshot(
            Request::builder()
                .uri("/api/bonkimals/leaderboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let parsed: Vec<serde_json::Value> = serde_json::from_slice(&body_bytes).unwrap();
    assert!(
        parsed.is_empty(),
        "must return [] without fake sample data when DB is None"
    );
}
