//! Slither Arena online multiplayer leaderboards, career progression, and the
//! realtime WebSocket hub (port of `app/routes/slither_arena.py`).
//!
//! Mounts at `/api/slither/*` (the Python router used the `/slither` prefix).

pub mod authority;
pub mod rank;
pub mod repo;
pub mod security;
pub mod ws;

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use core_auth::{extract_session_token, AuthService};
use core_common::EnvConfig;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use repo::MatchSubmission;
pub use security::WsOriginGuard;

/// Shared state for the Slither Arena module.
#[derive(Clone)]
pub struct SlitherState {
    pub pool: PgPool,
    pub hub: Arc<ws::Hub>,
    pub auth: Arc<AuthService>,
    pub cors_origins: Vec<String>,
}

impl SlitherState {
    pub fn new(pool: PgPool) -> Self {
        let cfg = EnvConfig::from_env();
        let auth = Arc::new(AuthService::from_config(&cfg));
        Self::with_security(pool, auth, cfg.cors_origins)
    }

    pub fn with_auth(pool: PgPool, auth: Arc<AuthService>) -> Self {
        let cfg = EnvConfig::from_env();
        Self::with_security(pool, auth, cfg.cors_origins)
    }

    pub fn with_security(pool: PgPool, auth: Arc<AuthService>, cors_origins: Vec<String>) -> Self {
        Self {
            pool,
            hub: Arc::new(ws::Hub::new()),
            auth,
            cors_origins,
        }
    }
}

impl security::HasCorsOrigins for SlitherState {
    fn cors_origins(&self) -> &[String] {
        &self.cors_origins
    }
}

/// Build the Slither Arena router (`/api/slither/*`).
pub fn router(state: SlitherState) -> Router {
    Router::new()
        .route("/api/slither/record", post(submit_match_record))
        .route("/api/slither/leaderboard", get(get_leaderboard))
        .route("/api/slither/career/:player_name", get(get_career))
        .route("/api/slither/online", get(get_online))
        .route("/api/slither/ticket", post(issue_ticket))
        .route("/api/slither/ws/:room_id", get(ws::handle_ws))
        .with_state(state)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": message.into() }))).into_response()
}

// ---------------------------------------------------------------------------
// Schemas
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MatchScoreSubmissionRequest {
    player_id: String,
    match_receipt: String,
    player_name: String,
}

#[derive(Serialize)]
struct MatchSubmissionResponse {
    status: String,
    record_id: String,
    is_new_personal_record: bool,
    rank: rank::RankTier,
    new_unlocked_achievements: Vec<String>,
    total_unlocked_count: usize,
    highest_score: i32,
    total_matches: i32,
}

#[derive(Serialize)]
struct LeaderboardEntry {
    rank: i64,
    player_name: String,
    highest_score: i32,
    highest_kills: i32,
    total_matches: i32,
    rank_tier: String,
    rank_color: String,
    level: i32,
    achievements_count: usize,
    last_played_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct TeamLeaderboardResponse {
    period: String,
    total_players: i64,
    leaderboard: Vec<LeaderboardEntry>,
}

#[derive(Serialize)]
struct PlayerCareerResponse {
    player_name: String,
    highest_score: i32,
    highest_kills: i32,
    max_length: i32,
    total_matches: i32,
    total_kills: i32,
    total_score: i64,
    used_skins: Vec<String>,
    achievements: Value,
    rank: rank::RankTier,
    last_played_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
struct LeaderboardQuery {
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct TicketRequest {
    #[serde(default)]
    room_id: String,
    #[serde(default)]
    skin_id: Option<String>,
    #[serde(default)]
    player_id: Option<String>,
}

#[derive(Serialize)]
struct TicketResponse {
    ticket: String,
    ws_url: String,
    expires_at: i64,
    player_id: String,
    skin_id: String,
}

fn value_to_strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

fn build_match_submission(receipt: authority::DeathReceipt) -> MatchSubmission {
    MatchSubmission {
        player_name: receipt.player_name,
        score: receipt.score,
        kills: receipt.kills,
        max_length: receipt.length,
        skin_id: receipt.skin_id,
        match_duration_seconds: receipt.match_duration_seconds,
        was_top1: receipt.was_top1,
    }
}

async fn submit_match_record(
    State(state): State<SlitherState>,
    Json(payload): Json<MatchScoreSubmissionRequest>,
) -> Response {
    let player_id = payload.player_id.trim();
    let player_name = payload.player_name.trim();
    let receipt_token = payload.match_receipt.trim();

    if player_id.is_empty() || player_name.is_empty() || receipt_token.is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "player_id, player_name and match_receipt are required",
        );
    }

    // Consume a server-issued death receipt (the authority WS path). The legacy
    // manager receipt store was never populated in the live path.
    let receipt = match state
        .hub
        .take_receipt(player_id, player_name, receipt_token)
    {
        Some(r) => r,
        None => {
            let status = if state.hub.has_receipt(receipt_token) {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::CONFLICT
            };
            return fail(
                status,
                "Match has no valid server receipt or was already submitted",
            );
        }
    };

    let submission = build_match_submission(receipt);

    let outcome = match repo::submit_match(&state.pool, &submission).await {
        Ok(o) => o,
        Err(e) => {
            tracing::error!("slither submit_match failed: {e}");
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to persist match result",
            );
        }
    };

    let rank = rank::calculate_rank(outcome.highest_score as i64, outcome.total_kills as i64);
    let total_unlocked = outcome
        .achievements
        .as_object()
        .map(|o| o.len())
        .unwrap_or(0);

    (
        StatusCode::CREATED,
        Json(MatchSubmissionResponse {
            status: "success".to_string(),
            record_id: outcome.record_id,
            is_new_personal_record: outcome.is_new_record,
            rank,
            new_unlocked_achievements: outcome.new_achievements,
            total_unlocked_count: total_unlocked,
            highest_score: outcome.highest_score,
            total_matches: outcome.total_matches,
        }),
    )
        .into_response()
}

async fn get_leaderboard(
    State(state): State<SlitherState>,
    Query(q): Query<LeaderboardQuery>,
) -> Response {
    let limit = q.limit.unwrap_or(10).clamp(1, 50);

    let careers = match repo::list_leaderboard(&state.pool, limit).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("slither leaderboard query failed: {e}");
            return fail(StatusCode::INTERNAL_SERVER_ERROR, "Database error");
        }
    };
    let total_players = repo::count_careers(&state.pool).await.unwrap_or(0);

    let leaderboard: Vec<LeaderboardEntry> = careers
        .into_iter()
        .enumerate()
        .map(|(idx, c)| {
            let rank = rank::calculate_rank(c.highest_score as i64, c.total_kills as i64);
            let achievements_count = c.achievements.as_object().map(|o| o.len()).unwrap_or(0);
            LeaderboardEntry {
                rank: (idx + 1) as i64,
                player_name: c.player_name,
                highest_score: c.highest_score,
                highest_kills: c.highest_kills,
                total_matches: c.total_matches,
                rank_tier: rank.tier,
                rank_color: rank.color,
                level: rank.level,
                achievements_count,
                last_played_at: c.last_played_at,
            }
        })
        .collect();

    Json(TeamLeaderboardResponse {
        period: "all".to_string(),
        total_players,
        leaderboard,
    })
    .into_response()
}

async fn get_career(
    State(state): State<SlitherState>,
    Path(player_name): Path<String>,
) -> Response {
    let career = match repo::get_career(&state.pool, player_name.trim()).await {
        Ok(Some(c)) => c,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Player career not found"),
        Err(e) => {
            tracing::error!("slither career query failed: {e}");
            return fail(StatusCode::INTERNAL_SERVER_ERROR, "Database error");
        }
    };

    let rank = rank::calculate_rank(career.highest_score as i64, career.total_kills as i64);
    Json(PlayerCareerResponse {
        player_name: career.player_name,
        highest_score: career.highest_score,
        highest_kills: career.highest_kills,
        max_length: career.max_length,
        total_matches: career.total_matches,
        total_kills: career.total_kills,
        total_score: career.total_score,
        used_skins: value_to_strings(&career.used_skins),
        achievements: career.achievements,
        rank,
        last_played_at: career.last_played_at,
    })
    .into_response()
}

async fn get_online(State(state): State<SlitherState>) -> Response {
    let default_count = state.hub.room_len("default-arena");
    let total_online = state.hub.total_online();
    Json(json!({
        "status": "online",
        "default_arena_count": default_count,
        "total_online": total_online,
    }))
    .into_response()
}

async fn issue_ticket(
    State(state): State<SlitherState>,
    headers: HeaderMap,
    Json(body): Json<TicketRequest>,
) -> Response {
    let room_id = body.room_id.trim();
    if room_id.is_empty()
        || room_id.len() > 64
        || room_id
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '?')
    {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "room_id must be 1-64 characters",
        );
    }

    let player_id = match extract_session_token(&headers) {
        Some(token) => match state.auth.validate_session_token(&token) {
            Ok(claims) => claims.sub,
            Err(_) => {
                return fail(StatusCode::UNAUTHORIZED, "Invalid authentication token");
            }
        },
        None => match body.player_id.as_deref().map(str::trim).filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && !s.chars().any(|c| c.is_whitespace() || c.is_control())
        }) {
            Some(guest_id) => guest_id.to_string(),
            None => {
                return fail(
                    StatusCode::UNAUTHORIZED,
                    "Authenticated session or explicit guest player_id is required",
                );
            }
        },
    };

    let skin_id = body
        .skin_id
        .as_deref()
        .map(authority::normalize_skin_id)
        .unwrap_or_else(|| "gold".to_string());

    let (ticket, expires_at) = match security::sign_slither_ticket(
        &state.auth,
        &player_id,
        room_id,
        &skin_id,
        security::SLITHER_TICKET_TTL_SECS,
    ) {
        Ok(pair) => pair,
        Err(e) => {
            tracing::error!("slither issue_ticket failed: {e}");
            return fail(
                StatusCode::SERVICE_UNAVAILABLE,
                "Failed to sign realtime ticket",
            );
        }
    };

    Json(TicketResponse {
        ticket,
        ws_url: format!("/api/slither/ws/{room_id}"),
        expires_at,
        player_id,
        skin_id,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::{header, Request};
    use sqlx::postgres::PgPoolOptions;
    use tokio::sync::mpsc::unbounded_channel;
    use tower::ServiceExt;

    fn test_state() -> SlitherState {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unconfigured:unconfigured@127.0.0.1:1/unconfigured")
            .expect("valid lazy URL");
        let auth = Arc::new(AuthService::new(
            "slither-test-jwt-secret-minimum-32bytes!",
            "slither-test-ticket-secret-min-32bytes!",
        ));
        let cors = vec!["https://arena.devnexus.example".to_string()];
        SlitherState::with_security(pool, auth, cors)
    }

    #[test]
    fn strings_from_json_array() {
        assert_eq!(value_to_strings(&json!(["a", "b"])), vec!["a", "b"]);
        assert!(value_to_strings(&json!([])).is_empty());
        assert!(value_to_strings(&json!({})).is_empty());
    }

    #[tokio::test]
    async fn real_skin_duration_and_top1_flow_into_match_submission_and_achievements() {
        let state = test_state();
        let (tx1, _rx1) = unbounded_channel();
        let (tx2, _rx2) = unbounded_channel();
        state
            .hub
            .register_with_lock("vip-room", "p1", "Viper", "obsidian_viper", true, tx1);
        state
            .hub
            .register_with_lock("vip-room", "p2", "Rival", "emerald", false, tx2);

        state.hub.advance_clock(3.0);
        let _ = state.hub.process_snapshot(
            "vip-room",
            "p1",
            &json!({ "x": 1000.0, "y": 1000.0, "score": 820, "skinId": "gold" }),
        );
        let _ = state.hub.process_snapshot(
            "vip-room",
            "p2",
            &json!({ "x": 1500.0, "y": 1500.0, "score": 410 }),
        );

        state.hub.advance_clock(12.0);
        let events = state.hub.process_snapshot(
            "vip-room",
            "p1",
            &json!({ "x": 5.0, "y": 1000.0, "score": 820, "skinId": "gold" }),
        );
        assert_eq!(events.len(), 1);
        let token = &events[0].receipt;
        let receipt = state
            .hub
            .take_receipt("p1", "Viper", token)
            .expect("valid receipt");

        let submission = build_match_submission(receipt);
        assert_eq!(submission.skin_id, "obsidian_viper");
        assert!((14..=16).contains(&submission.match_duration_seconds));
        assert!(submission.was_top1);

        let mut achievements = json!({});
        let unlocked = repo::apply_achievements(&mut achievements, &submission, 1, 1);
        assert!(
            unlocked.contains(&"Vua Đấu Trường".to_string()),
            "arena_king must unlock when was_top1 is true: {unlocked:?}"
        );
        assert_eq!(achievements["arena_king"], json!(true));
    }

    #[tokio::test]
    async fn ticket_endpoint_binds_authenticated_user_and_explicit_guest_or_rejects_anon() {
        let state = test_state();
        let app = router(state.clone());

        // 1. Anonymous without session or guest player_id -> 401
        let anon_req = Request::builder()
            .method("POST")
            .uri("/api/slither/ticket")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"room_id":"arena-9","skin_id":"dragon_fire"}"#,
            ))
            .expect("req");
        let resp = app.clone().oneshot(anon_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

        // 2. Explicit guest session -> 200 signed scoped ticket
        let guest_req = Request::builder()
            .method("POST")
            .uri("/api/slither/ticket")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                r#"{"room_id":"arena-9","player_id":"guest-77","skin_id":"neon_cyber"}"#,
            ))
            .expect("req");
        let resp = app.clone().oneshot(guest_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 16 * 1024).await.expect("body");
        let guest_json: Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(guest_json["ws_url"], "/api/slither/ws/arena-9");
        assert_eq!(guest_json["player_id"], "guest-77");
        assert_eq!(guest_json["skin_id"], "neon_cyber");
        let verified_guest = security::validate_slither_ticket(
            &state.auth,
            guest_json["ticket"].as_str().expect("ticket"),
            "arena-9",
        )
        .expect("guest ticket verifies");
        assert_eq!(verified_guest.player_id, "guest-77");
        assert_eq!(verified_guest.skin_id, "neon_cyber");

        // 3. Authenticated Bearer JWT -> overrides/ignores missing player_id & binds claims.sub
        let (jwt, _) = state
            .auth
            .issue_session_token("auth-user-42", None, None, &[], &["user".to_string()])
            .expect("jwt");
        let auth_req = Request::builder()
            .method("POST")
            .uri("/api/slither/ticket")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, format!("Bearer {jwt}"))
            .body(Body::from(
                r#"{"room_id":"arena-9","skin_id":"obsidian_viper"}"#,
            ))
            .expect("req");
        let resp = app.oneshot(auth_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 16 * 1024).await.expect("body");
        let auth_json: Value = serde_json::from_slice(&bytes).expect("json");
        assert_eq!(auth_json["ws_url"], "/api/slither/ws/arena-9");
        let verified_user = security::validate_slither_ticket(
            &state.auth,
            auth_json["ticket"].as_str().expect("ticket"),
            "arena-9",
        )
        .expect("user ticket verifies");
        assert_eq!(verified_user.player_id, "auth-user-42");
        assert_eq!(verified_user.skin_id, "obsidian_viper");
    }

    #[tokio::test]
    async fn ws_upgrade_rejects_bad_origin_tampered_and_wrong_room_tickets() {
        let state = test_state();
        let app = router(state.clone());
        let (ticket, _) =
            security::sign_slither_ticket(&state.auth, "player-1", "arena-vip", "dragon_fire", 300)
                .expect("ticket");

        // 1. Disallowed browser Origin -> 403
        let bad_origin = Request::builder()
            .uri(format!("/api/slither/ws/arena-vip?ticket={ticket}"))
            .header(header::ORIGIN, "https://evil.example.net")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(bad_origin).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 2. Neither ticket nor guest player_id -> 401
        let missing = Request::builder()
            .uri("/api/slither/ws/arena-vip")
            .header(header::ORIGIN, "https://arena.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(missing).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

        // 3. Tampered ticket -> 403
        let mut tampered = ticket.clone();
        let last = if tampered.ends_with('x') { 'y' } else { 'x' };
        tampered.pop();
        tampered.push(last);
        let tampered_req = Request::builder()
            .uri(format!("/api/slither/ws/arena-vip?ticket={tampered}"))
            .header(header::ORIGIN, "https://arena.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(tampered_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 4. Ticket scoped to "arena-vip" used on "other-room" -> 403
        let wrong_room = Request::builder()
            .uri(format!("/api/slither/ws/other-room?ticket={ticket}"))
            .header(header::ORIGIN, "https://arena.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(wrong_room).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 5. Regular login JWT rejected as WS ticket -> 403
        let (plain_jwt, _) = state
            .auth
            .issue_session_token("player-1", None, None, &[], &["user".to_string()])
            .expect("jwt");
        let jwt_req = Request::builder()
            .uri(format!("/api/slither/ws/arena-vip?ticket={plain_jwt}"))
            .header(header::ORIGIN, "https://arena.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(jwt_req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 6. Valid signed ticket + allowed Origin clears auth & hits WS upgrade check
        let valid_req = Request::builder()
            .uri(format!("/api/slither/ws/arena-vip?ticket={ticket}"))
            .header(header::ORIGIN, "https://arena.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.clone().oneshot(valid_req).await.expect("resp");
        assert!(
            matches!(
                resp.status(),
                StatusCode::BAD_REQUEST | StatusCode::UPGRADE_REQUIRED
            ),
            "expected WS handshake requirement after passing auth, got {}",
            resp.status()
        );

        // 7. Explicit guest fallback (no ticket) + allowed Origin also clears auth gate
        let guest_ws = Request::builder()
            .uri("/api/slither/ws/arena-vip?player_id=guest-1&skin_id=gold")
            .header(header::ORIGIN, "https://arena.devnexus.example")
            .body(Body::empty())
            .expect("req");
        let resp = app.oneshot(guest_ws).await.expect("resp");
        assert!(
            matches!(
                resp.status(),
                StatusCode::BAD_REQUEST | StatusCode::UPGRADE_REQUIRED
            ),
            "expected WS handshake requirement for guest fallback, got {}",
            resp.status()
        );
    }
}
