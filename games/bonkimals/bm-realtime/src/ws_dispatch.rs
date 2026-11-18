use std::sync::Arc;

use bm_protocol::{
    BMInputFlags, ClientInput, ClientMessage, ClientMessageType, ConfigureBotsPayload,
    EmotePayload, JoinRoomPayload, SelectTeamPayload, ServerMessage, ServerMessageType,
    UpdateConfigPayload, UpdateCustomizationPayload,
};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::http_routes::AppState;
use crate::match_actor::spawn_room_actor;
use crate::room_manager::RoomManager;
use crate::room_types::{RoomBroadcast, RoomError};
use crate::ws_handler::{
    clamp_mash_count, resolve_ws_player_id, send_direct_error, send_direct_msg,
};

pub enum DispatchFlow {
    Continue,
    Break,
}

fn parse_emote_index(payload: &EmotePayload) -> u8 {
    if let Some(idx) = payload.emote_index {
        return idx.clamp(1, 6);
    }
    match payload.emote_id.as_deref() {
        Some("emote_1") | Some("wave") => 1,
        Some("emote_2") | Some("dance") => 2,
        Some("emote_3") | Some("cheer") => 3,
        Some("emote_4") | Some("laugh") => 4,
        Some("emote_5") | Some("bonk") => 5,
        Some("emote_6") | Some("flex") => 6,
        _ => 1,
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn handle_client_text_message(
    state: &Arc<AppState>,
    room_manager: &RoomManager,
    room_code: &str,
    ticket_token: Option<&str>,
    direct_tx: &mpsc::UnboundedSender<RoomBroadcast>,
    player_id: &mut Option<Uuid>,
    explicit_left: &mut bool,
    text: &str,
) -> DispatchFlow {
    let Ok(client_msg) = serde_json::from_str::<ClientMessage>(text) else {
        return DispatchFlow::Continue;
    };

    match client_msg.message_type {
        ClientMessageType::JoinRoom => {
            if player_id.is_none() {
                if let Ok(payload) = serde_json::from_value::<JoinRoomPayload>(client_msg.payload) {
                    let Some(pid) =
                        resolve_ws_player_id(state, ticket_token, room_code, direct_tx).await
                    else {
                        return DispatchFlow::Continue;
                    };
                    *player_id = Some(pid);
                    let joined = match room_manager.join_room(
                        room_code,
                        pid,
                        payload.player_name,
                        payload.plushie_type,
                        None,
                        payload.is_guest,
                    ) {
                        Ok(()) => true,
                        Err(RoomError::AlreadyInRoom) => {
                            room_manager.reconnect_member(room_code, pid).is_ok()
                        }
                        Err(e) => {
                            send_direct_error(direct_tx, &e.to_string(), None);
                            false
                        }
                    };
                    if joined {
                        send_direct_msg(
                            direct_tx,
                            &ServerMessage {
                                message_type: ServerMessageType::Welcome,
                                payload: serde_json::json!({
                                    "player_id": pid,
                                    "room_code": room_code,
                                }),
                            },
                        );
                        room_manager.broadcast_room_state(room_code);
                    }
                }
            }
        }
        ClientMessageType::LeaveRoom => {
            if let Some(pid) = *player_id {
                *explicit_left = true;
                let _ = room_manager.leave_room(pid);
                room_manager.broadcast_room_state(room_code);
                return DispatchFlow::Break;
            }
        }
        ClientMessageType::Input => {
            if let Some(pid) = *player_id {
                if let Ok(mut input) = serde_json::from_value::<ClientInput>(client_msg.payload) {
                    input.player_id = pid;
                    if let Some(room_arc) = room_manager.get_room(room_code) {
                        let mut room = room_arc.write();
                        if let Some(sim) = &mut room.simulation {
                            sim.queue_input(input);
                        }
                    }
                }
            }
        }
        ClientMessageType::Ready => {
            if let Some(pid) = *player_id {
                let ready = client_msg
                    .payload
                    .get("ready")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if room_manager.set_ready(pid, ready).is_ok() {
                    room_manager.broadcast_room_state(room_code);
                }
            }
        }
        ClientMessageType::RequestStart => {
            if let Some(pid) = *player_id {
                match room_manager.start_game(pid) {
                    Ok(()) => {
                        spawn_room_actor(room_code.to_string(), state.clone());
                        room_manager.broadcast_room_state(room_code);
                    }
                    Err(e) => send_direct_error(direct_tx, &e.to_string(), None),
                }
            }
        }
        ClientMessageType::Rematch => {
            if let Some(pid) = *player_id {
                match room_manager.rematch(pid) {
                    Ok(()) => {
                        spawn_room_actor(room_code.to_string(), state.clone());
                        room_manager.broadcast_room_state(room_code);
                    }
                    Err(e) => send_direct_error(direct_tx, &e.to_string(), None),
                }
            }
        }
        ClientMessageType::UseSkill => {
            if let Some(pid) = *player_id {
                let look_yaw = client_msg
                    .payload
                    .get("look_yaw")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let mut input = ClientInput::new(pid, 0, 0);
                input.flags = BMInputFlags::SKILL;
                input.look_yaw = look_yaw;
                if let Some(room_arc) = room_manager.get_room(room_code) {
                    let mut room = room_arc.write();
                    if let Some(sim) = &mut room.simulation {
                        sim.queue_input(input);
                    }
                }
            }
        }
        ClientMessageType::Mash => {
            if let Some(pid) = *player_id {
                let raw = client_msg
                    .payload
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1);
                let capped = clamp_mash_count(raw);
                if let Some(room_arc) = room_manager.get_room(room_code) {
                    let mut room = room_arc.write();
                    if let Some(sim) = &mut room.simulation {
                        for _ in 0..capped {
                            let mut input = ClientInput::new(pid, 0, 0);
                            input.flags = BMInputFlags::MASH;
                            sim.queue_input(input);
                        }
                    }
                }
            }
        }
        ClientMessageType::Haunt => {
            if let Some(pid) = *player_id {
                let target_id = client_msg
                    .payload
                    .get("target_player_id")
                    .and_then(|v| v.as_str())
                    .and_then(|s| Uuid::parse_str(s).ok());
                if let Some(room_arc) = room_manager.get_room(room_code) {
                    let mut room = room_arc.write();
                    if let Some(sim) = &mut room.simulation {
                        sim.queue_haunt(pid, target_id);
                    }
                }
            }
        }
        ClientMessageType::UpdateConfig => {
            if let Some(pid) = *player_id {
                match serde_json::from_value::<UpdateConfigPayload>(client_msg.payload) {
                    Ok(payload) => match room_manager.update_config(room_code, pid, payload) {
                        Ok(()) => room_manager.broadcast_room_state(room_code),
                        Err(e) => send_direct_error(direct_tx, &e.to_string(), None),
                    },
                    Err(e) => send_direct_error(direct_tx, &format!("Invalid config: {e}"), None),
                }
            }
        }
        ClientMessageType::UpdateCustomization => {
            if let Some(pid) = *player_id {
                match serde_json::from_value::<UpdateCustomizationPayload>(client_msg.payload) {
                    Ok(payload) => match room_manager.update_customization(room_code, pid, payload)
                    {
                        Ok(()) => room_manager.broadcast_room_state(room_code),
                        Err(e) => send_direct_error(direct_tx, &e.to_string(), None),
                    },
                    Err(e) => {
                        send_direct_error(direct_tx, &format!("Invalid customization: {e}"), None)
                    }
                }
            }
        }
        ClientMessageType::SelectTeam => {
            if let Some(pid) = *player_id {
                match serde_json::from_value::<SelectTeamPayload>(client_msg.payload) {
                    Ok(payload) => match room_manager.select_team(room_code, pid, payload) {
                        Ok(()) => room_manager.broadcast_room_state(room_code),
                        Err(e) => send_direct_error(direct_tx, &e.to_string(), None),
                    },
                    Err(e) => send_direct_error(direct_tx, &format!("Invalid team: {e}"), None),
                }
            }
        }
        ClientMessageType::ConfigureBots => {
            if let Some(pid) = *player_id {
                match serde_json::from_value::<ConfigureBotsPayload>(client_msg.payload) {
                    Ok(payload) => match room_manager.configure_bots(room_code, pid, payload) {
                        Ok(()) => room_manager.broadcast_room_state(room_code),
                        Err(e) => send_direct_error(direct_tx, &e.to_string(), None),
                    },
                    Err(e) => {
                        send_direct_error(direct_tx, &format!("Invalid bot config: {e}"), None)
                    }
                }
            }
        }
        ClientMessageType::Emote => {
            if let Some(pid) = *player_id {
                let payload =
                    serde_json::from_value::<EmotePayload>(client_msg.payload).unwrap_or_default();
                let emote_idx = parse_emote_index(&payload);
                let emote_id = payload
                    .emote_id
                    .unwrap_or_else(|| format!("emote_{emote_idx}"));
                if let Some(room_arc) = room_manager.get_room(room_code) {
                    let mut room = room_arc.write();
                    if let Some(sim) = &mut room.simulation {
                        let _ = sim.world.trigger_emote(pid, emote_idx);
                    }
                }
                room_manager.broadcast_server_message(
                    room_code,
                    &ServerMessage {
                        message_type: ServerMessageType::EmoteTriggered,
                        payload: serde_json::json!({
                            "player_id": pid,
                            "emote_index": emote_idx,
                            "emote_id": emote_id,
                        }),
                    },
                );
            }
        }
        ClientMessageType::Chat => {}
    }

    DispatchFlow::Continue
}
