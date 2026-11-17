use axum::{
    extract::{Query, Path, State, WebSocketUpgrade},
    http::StatusCode,
    response::{IntoResponse, Json},
    routing::{get, post},
    Router,
};
use axum_extra::extract::cookie::{CookieJar};
use futures::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{info};
use uuid::Uuid;

use bm_server::{RoomManager, RoomManagerConfig, RoomConfig, RoomState, PlayerInfo, create_jwt_token, validate_jwt_token};
use bm_protocol::{ClientInput, ClientMessage, ClientMessageType, JoinRoomPayload, ServerMessage, ServerMessageType, RoomSnapshot};

#[derive(Clone)]
pub struct AppState {
    pub room_manager: RoomManager,
    pub jwt_secret: String,
}

#[derive(Debug, serde::Deserialize)]
struct CreateRoomQuery {
    player_name: String,
    plushie_type: String,
    is_guest: bool,
}

#[derive(Debug, serde::Deserialize)]
struct JoinRoomQuery {
    player_name: String,
    plushie_type: String,
    password: Option<String>,
    is_guest: bool,
}

#[derive(Debug, serde::Deserialize)]
struct ReadyQuery {
    ready: bool,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct RoomInfo {
    room_code: String,
    state: RoomState,
    config: RoomConfig,
    players: Vec<PlayerInfoPublic>,
    host_id: Option<Uuid>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct PlayerInfoPublic {
    id: Uuid,
    name: String,
    plushie_type: String,
    is_host: bool,
    is_ready: bool,
    is_guest: bool,
}

impl From<PlayerInfo> for PlayerInfoPublic {
    fn from(p: PlayerInfo) -> Self {
        Self {
            id: p.id,
            name: p.name,
            plushie_type: p.plushie_type,
            is_host: p.is_host,
            is_ready: p.is_ready,
            is_guest: p.is_guest,
        }
    }
}

async fn create_room(
    State(state): State<Arc<AppState>>,
    Query(params): Query<CreateRoomQuery>,
) -> impl IntoResponse {
    let player_id = Uuid::new_v4();
    let config = RoomConfig::default();
    
    match state.room_manager.create_room(player_id, params.player_name, params.plushie_type, Some(config), params.is_guest) {
        Ok((room_code, _)) => {
            let token = create_jwt_token(player_id, &room_code, params.is_guest, state.jwt_secret.as_bytes(), 24).unwrap();
            (StatusCode::OK, Json(serde_json::json!({
                "room_code": room_code,
                "player_id": player_id,
                "token": token,
            }))).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e.to_string()}))).into_response()
    }
}

async fn join_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    Query(params): Query<JoinRoomQuery>,
) -> impl IntoResponse {
    let player_id = Uuid::new_v4();
    
    match state.room_manager.join_room(&room_code, player_id, params.player_name, params.plushie_type, params.password, params.is_guest) {
        Ok(()) => {
            let token = create_jwt_token(player_id, &room_code, params.is_guest, state.jwt_secret.as_bytes(), 24).unwrap();
            (StatusCode::OK, Json(serde_json::json!({
                "room_code": room_code,
                "player_id": player_id,
                "token": token,
            }))).into_response()
        }
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e.to_string()}))).into_response()
    }
}

async fn set_ready(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    Query(params): Query<ReadyQuery>,
    jar: CookieJar,
) -> impl IntoResponse {
    let token = jar.get("auth_token").map(|c| c.value().to_string());
    if token.is_none() {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error": "No auth token"}))).into_response();
    }
    
    let claims = match validate_jwt_token(&token.unwrap(), state.jwt_secret.as_bytes()) {
        Ok(c) => c,
        Err(_) => return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({"error": "Invalid token"}))).into_response(),
    };
    
    let player_id = match Uuid::parse_str(&claims.player_id) {
        Ok(id) => id,
        Err(_) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "Invalid player ID"}))).into_response(),
    };
    
    match state.room_manager.set_ready(player_id, params.ready) {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e.to_string()}))).into_response(),
    }
}

async fn get_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    if let Some(room_arc) = state.room_manager.get_room(&room_code) {
        let room_guard = room_arc.read();
        let players: Vec<PlayerInfoPublic> = room_guard.players.values().cloned().map(Into::into).collect();
        
        (StatusCode::OK, Json(RoomInfo {
            room_code: room_guard.code.clone(),
            state: room_guard.state,
            config: room_guard.config.clone(),
            players,
            host_id: room_guard.host_id,
        })).into_response()
    } else {
        (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Room not found"}))).into_response()
    }
}

async fn list_rooms(
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    let room_codes = state.room_manager.list_rooms();
    let mut rooms = Vec::new();
    
    for room_code in room_codes {
        if let Some(room_arc) = state.room_manager.get_room(&room_code) {
            let room = room_arc.read();
            let players: Vec<PlayerInfoPublic> = room.players.values().cloned().map(Into::into).collect();
            rooms.push(RoomInfo {
                room_code: room.code.clone(),
                state: room.state,
                config: room.config.clone(),
                players,
                host_id: room.host_id,
            });
        }
    }
    (StatusCode::OK, Json(rooms)).into_response()
}

async fn handle_socket(socket: WebSocketUpgrade, Path(room_code): Path<String>, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    socket.on_upgrade(move |ws| handle_websocket(ws, room_code, state))
}

async fn handle_websocket(ws: axum::extract::ws::WebSocket, room_code: String, state: Arc<AppState>) {
    let (mut ws_sender, mut ws_receiver) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<(String, ServerMessage)>();
    let room_code_clone = room_code.clone();
    
    let send_task = tokio::spawn(async move {
        while let Some((target_room, msg)) = rx.recv().await {
            if target_room == room_code_clone {
                if let Ok(text) = serde_json::to_string(&msg) {
                    let _ = ws_sender.send(axum::extract::ws::Message::Text(text.into())).await;
                }
            }
        }
    });
    
    let room_manager = state.room_manager.clone();
    let room_code_for_recv = room_code.clone();
    let mut player_id: Option<Uuid> = None;
    
    while let Some(msg) = ws_receiver.next().await {
        match msg {
            Ok(axum::extract::ws::Message::Text(text)) => {
                if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(&text) {
                    match client_msg.message_type {
                        ClientMessageType::JoinRoom => {
                            if let Ok(payload) = serde_json::from_value::<JoinRoomPayload>(client_msg.payload) {
                                let pid = Uuid::new_v4();
                                player_id = Some(pid);
                                let _ = room_manager.join_room(&room_code, pid, payload.player_name, payload.plushie_type, None, payload.is_guest);
                            }
                        }
                        ClientMessageType::Input => {
                            if let Some(pid) = player_id {
                                if let Ok(input) = serde_json::from_value::<ClientInput>(client_msg.payload) {
                                    if let Some(room_arc) = room_manager.get_room(&room_code) {
                                        let mut room = room_arc.write();
                                        if let Some(sim) = &mut room.simulation {
                                            sim.queue_input(input);
                                        }
                                    }
                                }
                            }
                        }
                        ClientMessageType::Ready => {
                            if let Some(pid) = player_id {
                                let ready = client_msg.payload.get("ready").and_then(|v| v.as_bool()).unwrap_or(false);
                                let _ = room_manager.set_ready(pid, ready);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(axum::extract::ws::Message::Close(_)) => break,
            Err(_) => break,
            _ => {}
        }
    }
    
    if let Some(pid) = player_id {
        let _ = room_manager.leave_room(pid);
    }
    
    send_task.abort();
}

async fn tick_simulation(state: Arc<AppState>) {
    let mut interval = tokio::time::interval(tokio::time::Duration::from_millis(33));
    loop {
        interval.tick().await;
        
        let room_codes = state.room_manager.list_rooms();
        
        for room_code in room_codes {
            if let Some(room_arc) = state.room_manager.get_room(&room_code) {
                let mut room = room_arc.write();
                if room.state == RoomState::InProgress {
                    if let Some(sim) = &mut room.simulation {
                        let _ = sim.tick();
                        
                        let snapshot = sim.get_snapshot(&room_code);
                        let server_msg = ServerMessage {
                            message_type: ServerMessageType::Snapshot,
                            payload: serde_json::to_value(snapshot).unwrap_or_default(),
                        };
                        
                        for (_, player) in &room.players {
                            // In a real implementation, send to each player's WebSocket
                        }
                    }
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    
    let jwt_secret = std::env::var("JWT_SECRET").unwrap_or_else(|_| "dev-secret-change-in-production".to_string());
    
    let room_manager = RoomManager::new(RoomManagerConfig::default());
    
    let state = Arc::new(AppState {
        room_manager,
        jwt_secret,
    });
    
    let state_tick = state.clone();
    tokio::spawn(async move {
        tick_simulation(state_tick).await;
    });
    
    let app = Router::new()
        .route("/api/rooms", post(create_room).get(list_rooms))
        .route("/api/rooms/:code", get(get_room))
        .route("/api/rooms/:code/join", post(join_room))
        .route("/api/rooms/:code/ready", post(set_ready))
        .route("/ws/:code", get(handle_socket))
        .with_state(state);
    
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await?;
    info!("Server listening on {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    
    Ok(())
}