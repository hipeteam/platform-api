use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json},
    routing::{get, post},
    Router,
};
use std::sync::Arc;
use uuid::Uuid;

use bm_protocol::{BMGameMode, RoomConfig};

pub use crate::http_auth::{
    bearer_bm_player_id, build_bm_state, create_ticket, get_match_result, json_err, map_room_error,
    parse_game_mode, parse_map_id, session_player_id, AppState, CreateRoomQuery, CreateRoomV2Body,
    JoinRoomQuery, LeaveQuery, PlayerInfoPublic, ReadyQuery, RoomInfo,
};
use crate::match_actor::spawn_room_actor;
use crate::ws_handler::handle_socket;

async fn create_room(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<CreateRoomQuery>,
) -> impl IntoResponse {
    let player_id = session_player_id(&headers, &state.auth_service).unwrap_or_else(Uuid::new_v4);
    let is_guest = params.is_guest.unwrap_or(false);
    match state.room_manager.create_room(
        player_id,
        params.player_name.unwrap_or_else(|| "Player".to_string()),
        params.plushie_type.unwrap_or_else(|| "bo".to_string()),
        Some(RoomConfig::default()),
        is_guest,
    ) {
        Ok((room_code, _)) => match state
            .auth_service
            .issue_bm_room_token(player_id, &room_code, is_guest)
        {
            Ok((token, _)) => (
                StatusCode::OK,
                Json(serde_json::json!({ "room_code": room_code, "player_id": player_id, "token": token })),
            )
                .into_response(),
            Err(e) => json_err(StatusCode::INTERNAL_SERVER_ERROR, &format!("Token error: {e}")),
        },
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn create_room_v2(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<CreateRoomV2Body>,
) -> impl IntoResponse {
    let player_id = session_player_id(&headers, &state.auth_service).unwrap_or_else(Uuid::new_v4);
    let mut config = RoomConfig::default();

    if let Some(gt) = &body.game_type {
        match parse_game_mode(gt) {
            Some(mode) => config.mode = mode,
            None => return json_err(StatusCode::BAD_REQUEST, &format!("Unknown game_type: {gt}")),
        }
    }
    if let Some(mp) = body.max_players {
        if !(2..=10).contains(&mp) {
            return json_err(StatusCode::BAD_REQUEST, "max_players must be 2-10");
        }
        config.max_players = mp;
    }
    if let Some(wt) = body.win_target {
        if !(1..=9).contains(&wt) {
            return json_err(StatusCode::BAD_REQUEST, "win_target must be 1-9");
        }
        config.win_target = wt;
    }
    if let Some(map_str) = &body.map_id {
        match parse_map_id(map_str) {
            Some(map) => config.map_id = map,
            None => {
                return json_err(
                    StatusCode::BAD_REQUEST,
                    &format!("Unknown map_id: {map_str}"),
                )
            }
        }
    }

    if let Some(tm) = body.team_mode {
        config.team_mode = tm;
    }
    if config.mode == BMGameMode::GummyCandyRush {
        config.team_mode = true;
    }
    if let Some(bc) = body.bot_count {
        config.bot_count = bc.min(7);
    }
    if let Some(ref diff) = body.bot_difficulty {
        config.bot_difficulty = bm_sim::BotDifficulty::parse(diff).as_str().to_string();
    }

    match state.room_manager.create_room(
        player_id,
        "Player".to_string(),
        "bo".to_string(),
        Some(config.clone()),
        false,
    ) {
        Ok((room_code, _)) => {
            let Ok((jwt, _)) = state
                .auth_service
                .issue_bm_room_token(player_id, &room_code, false)
            else {
                return json_err(StatusCode::INTERNAL_SERVER_ERROR, "Token error");
            };
            let room_id = state
                .room_manager
                .get_room(&room_code)
                .map(|r| r.read().room_id.to_string())
                .unwrap_or_default();
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "room_code": room_code,
                    "room_id": room_id,
                    "host_player_id": player_id.to_string(),
                    "status": "lobby",
                    "player_count": 1,
                    "max_players": config.max_players,
                    "game_type": body.game_type.unwrap_or_else(|| "plushie_knockout".to_string()),
                    "token": jwt,
                })),
            )
                .into_response()
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn join_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
    Query(params): Query<JoinRoomQuery>,
) -> impl IntoResponse {
    let player_id = session_player_id(&headers, &state.auth_service).unwrap_or_else(Uuid::new_v4);
    let is_guest = params.is_guest.unwrap_or(false);
    match state.room_manager.join_room(
        &room_code,
        player_id,
        params.player_name.unwrap_or_else(|| "Player".to_string()),
        params.plushie_type.unwrap_or_else(|| "bo".to_string()),
        params.password,
        is_guest,
    ) {
        Ok(()) => match state
            .auth_service
            .issue_bm_room_token(player_id, &room_code, is_guest)
        {
            Ok((token, _)) => {
                state.room_manager.broadcast_room_state(&room_code);
                (
                    StatusCode::OK,
                    Json(serde_json::json!({ "room_code": room_code, "player_id": player_id, "token": token })),
                )
                    .into_response()
            }
            Err(e) => json_err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Token error: {e}"),
            ),
        },
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn set_ready(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    Query(params): Query<ReadyQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let player_id = match bearer_bm_player_id(&headers, &state.auth_service) {
        Ok(id) => id,
        Err((code, msg)) => return json_err(code, msg),
    };
    match state.room_manager.set_ready(player_id, params.ready) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state
                .room_manager
                .get_room_info(&room_code, Some(player_id))
            {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => json_err(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn get_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    let Some(room_arc) = state.room_manager.get_room(&room_code) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Room not found"})),
        )
            .into_response();
    };
    let room = room_arc.read();
    (
        StatusCode::OK,
        Json(RoomInfo {
            room_code: room.code.clone(),
            state: room.state,
            config: room.config.clone(),
            players: room.players.values().cloned().map(Into::into).collect(),
            host_id: room.host_id,
        }),
    )
        .into_response()
}

async fn list_rooms(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let rooms: Vec<RoomInfo> = state
        .room_manager
        .list_rooms()
        .into_iter()
        .filter_map(|code| state.room_manager.get_room(&code))
        .map(|arc| {
            let room = arc.read();
            RoomInfo {
                room_code: room.code.clone(),
                state: room.state,
                config: room.config.clone(),
                players: room.players.values().cloned().map(Into::into).collect(),
                host_id: room.host_id,
            }
        })
        .collect();
    (StatusCode::OK, Json(rooms)).into_response()
}

async fn leave_room(
    State(state): State<Arc<AppState>>,
    Path(_room_code): Path<String>,
    headers: HeaderMap,
    Query(params): Query<LeaveQuery>,
) -> impl IntoResponse {
    let player_id = if let Some(ref pid) = params.player_id {
        match Uuid::parse_str(pid) {
            Ok(id) => id,
            Err(_) => return json_err(StatusCode::BAD_REQUEST, "Invalid player ID"),
        }
    } else {
        match bearer_bm_player_id(&headers, &state.auth_service) {
            Ok(id) => id,
            Err((code, msg)) => return json_err(code, msg),
        }
    };
    match state.room_manager.leave_room(player_id) {
        Ok(code) => {
            state.room_manager.broadcast_room_state(&code);
            match state.room_manager.get_room_info(&code, Some(player_id)) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => map_room_error(e, "Invalid state transition"),
    }
}

async fn start_match(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let player_id = match bearer_bm_player_id(&headers, &state.auth_service) {
        Ok(id) => id,
        Err((code, msg)) => return json_err(code, msg),
    };
    match state.room_manager.start_game(player_id) {
        Ok(()) => {
            spawn_room_actor(room_code.clone(), state.clone());
            state.room_manager.broadcast_room_state(&room_code);
            match state.room_manager.get_match_status(&room_code) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => map_room_error(e, "Invalid state transition"),
    }
}

async fn rematch_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let player_id = match bearer_bm_player_id(&headers, &state.auth_service) {
        Ok(id) => id,
        Err((code, msg)) => return json_err(code, msg),
    };
    match state.room_manager.rematch(player_id) {
        Ok(()) => {
            spawn_room_actor(room_code.clone(), state.clone());
            state.room_manager.broadcast_room_state(&room_code);
            match state.room_manager.get_match_status(&room_code) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => map_room_error(e, "Match is not finished"),
    }
}

async fn cancel_start_match(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let player_id = match bearer_bm_player_id(&headers, &state.auth_service) {
        Ok(id) => id,
        Err((code, msg)) => return json_err(code, msg),
    };
    match state.room_manager.cancel_start(player_id) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state
                .room_manager
                .get_room_info(&room_code, Some(player_id))
            {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => map_room_error(e, "No countdown in progress"),
    }
}

async fn get_match_status(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
) -> impl IntoResponse {
    match state.room_manager.get_match_status(&room_code) {
        Ok(info) => (StatusCode::OK, Json(info)).into_response(),
        Err(e) => map_room_error(e, "Invalid state transition"),
    }
}

async fn reconnect_room(
    State(state): State<Arc<AppState>>,
    Path(room_code): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let player_id = match bearer_bm_player_id(&headers, &state.auth_service) {
        Ok(id) => id,
        Err((code, msg)) => return json_err(code, msg),
    };
    match state.room_manager.reconnect_member(&room_code, player_id) {
        Ok(()) => {
            state.room_manager.broadcast_room_state(&room_code);
            match state.room_manager.get_match_status(&room_code) {
                Ok(info) => (StatusCode::OK, Json(info)).into_response(),
                Err(_) => {
                    (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
                }
            }
        }
        Err(e) => map_room_error(e, "Invalid state transition"),
    }
}

pub fn build_bm_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/bonkimals/rooms", post(create_room).get(list_rooms))
        .route("/api/bonkimals/rooms/v2", post(create_room_v2))
        .route(
            "/api/bonkimals/leaderboard",
            get(crate::leaderboard::get_leaderboard),
        )
        .route("/api/bonkimals/rooms/:code", get(get_room))
        .route("/api/bonkimals/rooms/:code/join", post(join_room))
        .route("/api/bonkimals/rooms/:code/ready", post(set_ready))
        .route("/api/bonkimals/rooms/:code/leave", post(leave_room))
        .route("/api/bonkimals/rooms/:code/start", post(start_match))
        .route(
            "/api/bonkimals/rooms/:code/start/cancel",
            post(cancel_start_match),
        )
        .route("/api/bonkimals/rooms/:code/rematch", post(rematch_room))
        .route("/api/bonkimals/rooms/:code/match", get(get_match_status))
        .route(
            "/api/bonkimals/rooms/:code/match/result",
            get(get_match_result),
        )
        .route("/api/bonkimals/rooms/:code/reconnect", post(reconnect_room))
        .route("/api/bonkimals/rooms/ticket", post(create_ticket))
        .route("/api/bonkimals/ice-servers", get(get_ice_servers))
        .route("/api/bonkimals/ws/v2", get(handle_socket))
        .with_state(state)
}

#[derive(serde::Serialize, Clone, Debug)]
struct IceServerEntry {
    urls: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    credential: Option<String>,
}

#[derive(Clone, Debug)]
struct CachedTurnCredentials {
    server: IceServerEntry,
    expires_at: std::time::Instant,
}

static DYNAMIC_TURN_CACHE: parking_lot::RwLock<Option<CachedTurnCredentials>> =
    parking_lot::RwLock::new(None);

const DEFAULT_TURN_MONTHLY_LIMIT_GB: f64 = 900.0;
const ESTIMATED_GB_PER_TURN_SESSION: f64 = 0.05;

static TURN_QUOTA_STATE: std::sync::OnceLock<std::sync::Mutex<(u32, f64)>> =
    std::sync::OnceLock::new();

fn current_utc_year_month() -> u32 {
    let now = chrono::Utc::now();
    (now.format("%Y").to_string().parse::<u32>().unwrap_or(2026) * 100)
        + now.format("%m").to_string().parse::<u32>().unwrap_or(1)
}

/// Returns `(allowed, used_gb_estimate, limit_gb)`.
/// Automatically disables TURN when estimated monthly usage reaches `limit_gb` (default 900 GB)
/// to stay safely under Cloudflare Calls' 1,000 GB/month free tier.
fn check_and_record_turn_quota(limit_gb: f64, baseline_used_gb: f64) -> (bool, f64, f64) {
    let ym = current_utc_year_month();
    let mutex = TURN_QUOTA_STATE.get_or_init(|| std::sync::Mutex::new((ym, 0.0)));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    if guard.0 != ym {
        guard.0 = ym;
        guard.1 = 0.0;
    }
    let total_used = guard.1 + baseline_used_gb.max(0.0);
    if total_used >= limit_gb {
        return (false, total_used, limit_gb);
    }
    guard.1 += ESTIMATED_GB_PER_TURN_SESSION;
    (true, total_used + ESTIMATED_GB_PER_TURN_SESSION, limit_gb)
}

fn env_first(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| std::env::var(k).ok().filter(|s| !s.trim().is_empty()))
}

fn parse_ice_urls(raw: &str) -> Vec<String> {
    raw.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').trim())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn parse_ice_entry_from_json(val: &serde_json::Value) -> Result<IceServerEntry, String> {
    let urls = if let Some(arr) = val.get("urls").and_then(|u| u.as_array()) {
        arr.iter()
            .filter_map(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect::<Vec<String>>()
    } else if let Some(s) = val.get("urls").and_then(|u| u.as_str()) {
        parse_ice_urls(s)
    } else {
        Vec::new()
    };

    if urls.is_empty() {
        return Err("No valid URLs found in Cloudflare iceServers entry".to_string());
    }

    let username = val
        .get("username")
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());
    let credential = val
        .get("credential")
        .and_then(|c| c.as_str())
        .map(|s| s.to_string());

    Ok(IceServerEntry {
        urls,
        username,
        credential,
    })
}

/// Fetch ephemeral TURN credentials from Cloudflare Calls API
/// `POST https://rtc.live.cloudflare.com/v1/turn/keys/{key_id}/credentials/generate`
/// Cached in memory for `ttl / 2` to reduce API roundtrips and avoid rate limits.
async fn fetch_cloudflare_dynamic_turn(
    key_id: &str,
    api_token: &str,
    ttl_seconds: u64,
) -> Result<IceServerEntry, String> {
    // 1. Check in-memory cache first
    {
        let cache = DYNAMIC_TURN_CACHE.read();
        if let Some(cached) = &*cache {
            if std::time::Instant::now() < cached.expires_at {
                return Ok(cached.server.clone());
            }
        }
    }

    // 2. Request new credentials from Cloudflare Calls
    let url = format!(
        "https://rtc.live.cloudflare.com/v1/turn/keys/{}/credentials/generate",
        key_id.trim()
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    let res = client
        .post(&url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", api_token.trim()),
        )
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .json(&serde_json::json!({ "ttl": ttl_seconds }))
        .send()
        .await
        .map_err(|e| format!("Cloudflare TURN API request error: {e}"))?;

    if !res.status().is_success() {
        let status = res.status();
        let body = res.text().await.unwrap_or_default();
        return Err(format!("Cloudflare TURN API responded {status}: {body}"));
    }

    let payload: serde_json::Value = res
        .json()
        .await
        .map_err(|e| format!("Failed to parse Cloudflare TURN JSON: {e}"))?;

    let ice_val = payload
        .get("iceServers")
        .ok_or_else(|| "Missing iceServers field in Cloudflare response".to_string())?;

    let entry = if let Some(arr) = ice_val.as_array() {
        let first = arr
            .first()
            .ok_or_else(|| "Empty iceServers array in Cloudflare response".to_string())?;
        parse_ice_entry_from_json(first)?
    } else {
        parse_ice_entry_from_json(ice_val)?
    };

    // Cache valid credentials for half of TTL (e.g. 12 hours)
    let cache_ttl = std::time::Duration::from_secs(ttl_seconds.saturating_div(2).max(60));
    {
        let mut cache = DYNAMIC_TURN_CACHE.write();
        *cache = Some(CachedTurnCredentials {
            server: entry.clone(),
            expires_at: std::time::Instant::now() + cache_ttl,
        });
    }

    tracing::info!(
        username = ?entry.username,
        urls_count = entry.urls.len(),
        "Generated fresh dynamic WebRTC TURN credentials from Cloudflare Calls"
    );

    Ok(entry)
}

/// Phase 8.3: WebRTC STUN/TURN ICE server configuration sourced from common `WEBRTC_*` env vars
/// (with `BONKIMALS_*` fallback), guarded by a < 900 GB/month quota cap.
/// Supports both dynamic Cloudflare Calls credentials generation and static fallback.
async fn get_ice_servers() -> Json<serde_json::Value> {
    let stun_raw = env_first(&["WEBRTC_STUN_URL", "BONKIMALS_STUN_URL"])
        .unwrap_or_else(|| "stun:stun.l.google.com:19302".to_string());
    let stun_urls = parse_ice_urls(&stun_raw);

    let limit_gb = env_first(&[
        "WEBRTC_TURN_MONTHLY_LIMIT_GB",
        "BONKIMALS_TURN_MONTHLY_LIMIT_GB",
    ])
    .and_then(|s| s.trim().parse::<f64>().ok())
    .filter(|v| v.is_finite() && *v > 0.0)
    .unwrap_or(DEFAULT_TURN_MONTHLY_LIMIT_GB);

    let baseline_used_gb = env_first(&["WEBRTC_TURN_USED_GB", "BONKIMALS_TURN_USED_GB"])
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);

    let mut servers = vec![IceServerEntry {
        urls: if stun_urls.is_empty() {
            vec!["stun:stun.l.google.com:19302".to_string()]
        } else {
            stun_urls
        },
        username: None,
        credential: None,
    }];

    let mut turn_enabled = false;
    let mut turn_quota_exceeded = false;
    let mut turn_used_gb_estimate = baseline_used_gb;
    let mut turn_mode = "none";

    let dynamic_key_id = env_first(&["WEBRTC_TURN_KEY_ID", "BONKIMALS_TURN_KEY_ID"]);
    let dynamic_api_token = env_first(&["WEBRTC_TURN_API_TOKEN", "BONKIMALS_TURN_API_TOKEN"]);
    let static_turn_raw = env_first(&["WEBRTC_TURN_URLS", "WEBRTC_TURN_URL", "BONKIMALS_TURN_URL"]);

    let has_turn_configured =
        (dynamic_key_id.is_some() && dynamic_api_token.is_some()) || static_turn_raw.is_some();

    if has_turn_configured {
        let (allowed, used, _) = check_and_record_turn_quota(limit_gb, baseline_used_gb);
        turn_used_gb_estimate = used;

        if allowed {
            let mut dynamic_server: Option<IceServerEntry> = None;

            if let (Some(key_id), Some(api_token)) = (dynamic_key_id, dynamic_api_token) {
                match fetch_cloudflare_dynamic_turn(&key_id, &api_token, 86400).await {
                    Ok(entry) => {
                        dynamic_server = Some(entry);
                        turn_mode = "dynamic";
                    }
                    Err(err) => {
                        tracing::warn!(
                            error = %err,
                            "Failed to generate dynamic TURN credentials, falling back to static config"
                        );
                    }
                }
            }

            if let Some(entry) = dynamic_server {
                servers.push(entry);
                turn_enabled = true;
            } else if let Some(turn_raw) = static_turn_raw {
                let turn_urls = parse_ice_urls(&turn_raw);
                if !turn_urls.is_empty() {
                    servers.push(IceServerEntry {
                        urls: turn_urls,
                        username: env_first(&["WEBRTC_TURN_USERNAME", "BONKIMALS_TURN_USERNAME"]),
                        credential: env_first(&[
                            "WEBRTC_TURN_CREDENTIAL",
                            "BONKIMALS_TURN_CREDENTIAL",
                        ]),
                    });
                    turn_enabled = true;
                    turn_mode = "static";
                }
            }
        } else {
            turn_quota_exceeded = true;
            tracing::warn!(
                used_gb = used,
                limit_gb = limit_gb,
                "WebRTC TURN quota cap reached; falling back to STUN-only"
            );
        }
    }

    Json(serde_json::json!({
        "ice_servers": servers,
        "turn_enabled": turn_enabled,
        "turn_mode": turn_mode,
        "turn_quota_exceeded": turn_quota_exceeded,
        "turn_used_gb_estimate": (turn_used_gb_estimate * 100.0).round() / 100.0,
        "turn_limit_gb": limit_gb,
    }))
}

pub fn build_router(state: Arc<AppState>) -> Router {
    build_bm_router(state)
}

pub fn spawn_background_tasks(state: Arc<AppState>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
        loop {
            interval.tick().await;
            for room_code in state.room_manager.list_rooms() {
                let evicted = state.room_manager.evict_expired_disconnects(&room_code);
                let migrated = state
                    .room_manager
                    .try_migrate_host(&room_code)
                    .unwrap_or(false);
                if !evicted.is_empty() || migrated {
                    state.room_manager.broadcast_room_state(&room_code);
                }
            }
            state.room_manager.cleanup_stale_rooms();
        }
    });
}

/// Begin graceful shutdown for Bonkimals realtime: stop accepting new rooms,
/// notify connected clients, and wait for rooms to drain up to `timeout`.
pub async fn graceful_shutdown(state: Arc<AppState>, timeout: std::time::Duration) {
    state.room_manager.begin_shutdown();
    let drain_seconds = timeout.as_secs().max(1);
    state
        .room_manager
        .broadcast_server_restarting(drain_seconds);
    tracing::info!(
        drain_seconds,
        active_rooms = state.room_manager.active_room_count(),
        "Bonkimals graceful shutdown started"
    );

    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if state.room_manager.is_drained() {
            tracing::info!("Bonkimals rooms drained before shutdown deadline");
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            let remaining = state.room_manager.active_room_count();
            tracing::warn!(
                remaining,
                "Bonkimals shutdown drain timeout reached; closing remaining rooms"
            );
            state.room_manager.close_all_rooms();
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
}

#[cfg(test)]
mod turn_quota_tests {
    use super::{
        check_and_record_turn_quota, parse_ice_entry_from_json, parse_ice_urls,
        CachedTurnCredentials, IceServerEntry, DYNAMIC_TURN_CACHE,
    };

    #[test]
    fn turn_quota_blocks_when_usage_reaches_900gb_cap() {
        let (allowed_under, used_under, limit) = check_and_record_turn_quota(900.0, 100.0);
        assert!(allowed_under);
        assert!(used_under > 100.0);
        assert_eq!(limit, 900.0);

        let (allowed_over, used_over, _) = check_and_record_turn_quota(900.0, 900.0);
        assert!(!allowed_over, "TURN must be disabled at or above 900 GB");
        assert!(used_over >= 900.0);
    }

    #[test]
    fn parse_ice_urls_accepts_comma_separated_and_json_array() {
        let csv = parse_ice_urls(
            "turn:turn.cloudflare.com:3478?transport=udp, turn:turn.cloudflare.com:3478?transport=tcp",
        );
        assert_eq!(csv.len(), 2);
        assert_eq!(csv[0], "turn:turn.cloudflare.com:3478?transport=udp");

        let arr = parse_ice_urls(r#"["turn:a.example:3478", "turns:b.example:5349"]"#);
        assert_eq!(arr, vec!["turn:a.example:3478", "turns:b.example:5349"]);
    }

    #[test]
    fn parse_ice_entry_from_json_supports_cloudflare_shape() {
        let json_obj = serde_json::json!({
            "urls": [
                "stun:stun.cloudflare.com:3478",
                "turn:turn.cloudflare.com:3478?transport=udp",
                "turns:turn.cloudflare.com:5349?transport=tcp"
            ],
            "username": "dynamic-user-123",
            "credential": "dynamic-credential-abc"
        });

        let entry = parse_ice_entry_from_json(&json_obj).expect("must parse successfully");
        assert_eq!(entry.urls.len(), 3);
        assert_eq!(entry.username.as_deref(), Some("dynamic-user-123"));
        assert_eq!(entry.credential.as_deref(), Some("dynamic-credential-abc"));
    }

    #[test]
    fn parse_ice_entry_from_json_supports_comma_separated_urls() {
        let json_obj = serde_json::json!({
            "urls": "turn:turn1.example.com:3478, turn:turn2.example.com:3478",
            "username": "user",
            "credential": "pass"
        });

        let entry = parse_ice_entry_from_json(&json_obj).expect("must parse comma-separated urls");
        assert_eq!(entry.urls.len(), 2);
        assert_eq!(entry.urls[0], "turn:turn1.example.com:3478");
        assert_eq!(entry.urls[1], "turn:turn2.example.com:3478");
    }

    #[test]
    fn cached_turn_credentials_stores_and_expires() {
        let server = IceServerEntry {
            urls: vec!["turn:test.cloudflare.com:3478".to_string()],
            username: Some("cached-user".to_string()),
            credential: Some("cached-cred".to_string()),
        };

        // Write an expired entry
        {
            let mut cache = DYNAMIC_TURN_CACHE.write();
            *cache = Some(CachedTurnCredentials {
                server: server.clone(),
                expires_at: std::time::Instant::now() - std::time::Duration::from_secs(10),
            });
        }

        // Must report expired
        {
            let cache = DYNAMIC_TURN_CACHE.read();
            let is_valid = cache
                .as_ref()
                .map(|c| c.expires_at > std::time::Instant::now())
                .unwrap_or(false);
            assert!(
                !is_valid,
                "Expired cache entry should not be considered valid"
            );
        }

        // Write a valid future entry
        {
            let mut cache = DYNAMIC_TURN_CACHE.write();
            *cache = Some(CachedTurnCredentials {
                server,
                expires_at: std::time::Instant::now() + std::time::Duration::from_secs(3600),
            });
        }

        // Must report valid
        {
            let cache = DYNAMIC_TURN_CACHE.read();
            let is_valid = cache
                .as_ref()
                .map(|c| c.expires_at > std::time::Instant::now())
                .unwrap_or(false);
            assert!(is_valid, "Fresh cache entry should be valid");
        }
    }
}
