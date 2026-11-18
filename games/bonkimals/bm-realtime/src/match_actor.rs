use bm_protocol::{
    encode_binary_packet, BMPhase, BMPlayerState, BinaryPacketPayload, CompactRoomSnapshot,
    PlayerSnapshot, RoomSnapshot, ServerMessage, ServerMessageType,
};
use bm_sim::SimEvent;
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use crate::http_routes::AppState;
use crate::room_types::RoomState;
pub use crate::simulation::{
    build_sorted_match_player_records, sim_event_to_server_message, sort_players_for_match_result,
    RoomSimulation,
};

struct PersistContext {
    host_id: String,
    game_type: String,
    max_rounds: u32,
    started_at: DateTime<Utc>,
    guest_map: BTreeMap<Uuid, bool>,
    connected_map: BTreeMap<Uuid, bool>,
}

enum StepAction {
    Continue {
        snapshot: Box<RoomSnapshot>,
        events: Vec<SimEvent>,
        just_finished: bool,
        persist_ctx: Option<Box<PersistContext>>,
    },
    Stop,
    Panicked(String),
}

/// Step one simulation tick inside a panic-catching supervisor wrapper.
pub fn step_room_supervised(
    sim: &mut RoomSimulation,
    room_code: &str,
) -> std::result::Result<(RoomSnapshot, Vec<SimEvent>), String> {
    catch_unwind(AssertUnwindSafe(|| {
        let _ = sim.tick();
        let events = sim.drain_events();
        let snapshot = sim.get_snapshot(room_code);
        (snapshot, events)
    }))
    .map_err(|panic_payload| {
        if let Some(s) = panic_payload.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = panic_payload.downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown simulation panic".to_string()
        }
    })
}

/// Spawn an isolated 60Hz actor for `room_code`, broadcasting 20Hz binary snapshots
/// and JSON event/control frames until the match finishes or the room closes.
pub fn spawn_room_actor(room_code: String, state: Arc<AppState>) {
    let Some(room_arc) = state.room_manager.get_room(&room_code) else {
        return;
    };
    {
        let mut room = room_arc.write();
        if room.actor_running {
            return;
        }
        room.actor_running = true;
    }

    tokio::spawn(async move {
        let mut sim_interval = tokio::time::interval(Duration::from_micros(16_667));
        let mut tick_counter: u64 = 0;
        let mut last_acked_seq: BTreeMap<Uuid, u32> = BTreeMap::new();

        loop {
            sim_interval.tick().await;
            let Some(room_arc) = state.room_manager.get_room(&room_code) else {
                break;
            };

            let action = {
                let mut room = room_arc.write();
                if !matches!(
                    room.state,
                    RoomState::Countdown | RoomState::InProgress | RoomState::RoundEnd
                ) {
                    room.actor_running = false;
                    StepAction::Stop
                } else {
                    let step_res = room
                        .simulation
                        .as_mut()
                        .map(|sim| (step_room_supervised(sim, &room_code), sim.started_at));
                    match step_res {
                        Some((Ok((snapshot, events)), started_at)) => {
                            let new_state = match snapshot.phase {
                                BMPhase::Lobby => RoomState::Waiting,
                                BMPhase::Countdown => RoomState::Countdown,
                                BMPhase::Scramble => RoomState::InProgress,
                                BMPhase::RoundEnd => RoomState::RoundEnd,
                                BMPhase::MatchEnd => RoomState::Finished,
                            };
                            let was_finished = room.state == RoomState::Finished;
                            room.state = new_state;
                            let just_finished = !was_finished && new_state == RoomState::Finished;
                            let persist_ctx = if just_finished {
                                Some(Box::new(PersistContext {
                                    host_id: room
                                        .host_id
                                        .map(|h| h.to_string())
                                        .unwrap_or_default(),
                                    game_type: serde_json::to_value(room.config.mode)
                                        .ok()
                                        .and_then(|v| v.as_str().map(str::to_string))
                                        .unwrap_or_else(|| "plushie_knockout".to_string()),
                                    max_rounds: room.config.max_rounds,
                                    started_at,
                                    guest_map: room
                                        .players
                                        .iter()
                                        .map(|(id, p)| (*id, p.is_guest))
                                        .collect(),
                                    connected_map: room
                                        .players
                                        .iter()
                                        .map(|(id, p)| (*id, p.connected))
                                        .collect(),
                                }))
                            } else {
                                None
                            };
                            if new_state == RoomState::Finished {
                                room.actor_running = false;
                            }
                            StepAction::Continue {
                                snapshot: Box::new(snapshot),
                                events,
                                just_finished,
                                persist_ctx,
                            }
                        }
                        Some((Err(err_msg), _)) => {
                            room.state = RoomState::Finished;
                            room.actor_running = false;
                            StepAction::Panicked(err_msg)
                        }
                        None => {
                            room.actor_running = false;
                            StepAction::Stop
                        }
                    }
                }
            };

            match action {
                StepAction::Stop => break,
                StepAction::Panicked(reason) => {
                    tracing::error!(room = %room_code, error = %reason, "Room simulation panic isolated");
                    state.room_manager.broadcast_server_message(
                        &room_code,
                        &ServerMessage {
                            message_type: ServerMessageType::Error,
                            payload: serde_json::json!({
                                "error": "Simulation error",
                                "detail": reason,
                            }),
                        },
                    );
                    break;
                }
                StepAction::Continue {
                    mut snapshot,
                    events,
                    just_finished,
                    persist_ctx,
                } => {
                    for event in &events {
                        let msg = sim_event_to_server_message(event);
                        state
                            .room_manager
                            .broadcast_server_message(&room_code, &msg);
                    }

                    for p in &snapshot.players {
                        let prev = last_acked_seq.get(&p.id).copied().unwrap_or(0);
                        if p.last_processed_input_seq > prev {
                            last_acked_seq.insert(p.id, p.last_processed_input_seq);
                            let ack_msg = ServerMessage {
                                message_type: ServerMessageType::InputAck,
                                payload: serde_json::json!({
                                    "player_id": p.id,
                                    "last_processed_input_seq": p.last_processed_input_seq,
                                    "server_tick": snapshot.tick,
                                }),
                            };
                            state
                                .room_manager
                                .broadcast_server_message(&room_code, &ack_msg);
                            if let Ok(bin) = encode_binary_packet(&BinaryPacketPayload::InputAck {
                                player_id: p.id,
                                last_processed_input_seq: p.last_processed_input_seq,
                                server_tick: snapshot.tick,
                            }) {
                                state.room_manager.broadcast_binary_to_room(&room_code, bin);
                            }
                        }
                    }

                    // 20 Hz binary snapshot broadcast (every 3rd 60 Hz simulation tick).
                    if tick_counter.is_multiple_of(3) {
                        for p in &mut snapshot.players {
                            if matches!(p.state, BMPlayerState::Eliminated | BMPlayerState::Ghost) {
                                p.rig_poses = None;
                            }
                        }
                        let compact = CompactRoomSnapshot::from_snapshot(&snapshot);
                        if let Ok(bin) =
                            encode_binary_packet(&BinaryPacketPayload::Snapshot(compact))
                        {
                            state.room_manager.broadcast_binary_to_room(&room_code, bin);
                        }
                    }

                    if just_finished {
                        if let (Some(db), Some(ctx)) = (state.db.clone(), persist_ctx) {
                            let code = room_code.clone();
                            let sorted_players = sort_players_for_match_result(&snapshot.players);
                            tokio::spawn(async move {
                                persist_finished_match(db, code, sorted_players, *ctx).await;
                            });
                        }
                        break;
                    }

                    tick_counter = tick_counter.wrapping_add(1);
                }
            }
        }
    });
}

async fn persist_finished_match(
    db: Arc<core_db::DbPool>,
    room_code: String,
    sorted_players: Vec<PlayerSnapshot>,
    ctx: PersistContext,
) {
    let match_id = Uuid::new_v4().to_string();
    let now = Utc::now();
    let duration_ms = (now - ctx.started_at).num_milliseconds().max(0);
    let players_summary: Vec<serde_json::Value> = sorted_players
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            serde_json::json!({
                "placement": idx + 1,
                "player_id": p.id.to_string(),
                "display_name": p.name,
                "score": p.score,
                "round_wins": p.round_wins,
                "is_guest": ctx.guest_map.get(&p.id).copied().unwrap_or(false),
            })
        })
        .collect();

    let record = core_db::MatchRecord {
        id: match_id.clone(),
        room_code: room_code.clone(),
        game_type: ctx.game_type,
        host_subject_id: ctx.host_id,
        status: "FINISHED".to_string(),
        player_count: sorted_players.len() as i32,
        started_at: ctx.started_at,
        ended_at: now,
        duration_ms,
        config_version: "bm-v2".to_string(),
        seed: None,
        result_summary: serde_json::json!({
            "rounds": ctx.max_rounds,
            "player_count": sorted_players.len(),
            "players": players_summary,
        }),
        created_at: now,
    };

    match db.create_match(&record).await {
        Ok(_) => {
            let player_records = build_sorted_match_player_records(
                &match_id,
                &sorted_players,
                &ctx.guest_map,
                &ctx.connected_map,
                now,
            );
            let _ = db.create_match_players(&player_records).await;
            tracing::info!("Match {} persisted for room {}", match_id, room_code);
        }
        Err(e) => {
            tracing::warn!("Failed to persist match for room {}: {}", room_code, e);
        }
    }
}
