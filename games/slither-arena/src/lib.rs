//! Slither Arena online multiplayer leaderboards, career progression, and the
//! realtime WebSocket hub (port of `app/routes/slither_arena.py`).
//!
//! Mounts at `/api/slither/*` (the Python router used the `/slither` prefix).

pub mod authority;
pub mod rank;
pub mod repo;
pub mod ws;

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;

use repo::MatchSubmission;

/// Shared state for the Slither Arena module.
#[derive(Clone)]
pub struct SlitherState {
    pub pool: PgPool,
    pub hub: Arc<ws::Hub>,
}

impl SlitherState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            hub: Arc::new(ws::Hub::new()),
        }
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
    room_id: String,
    #[serde(default)]
    skin_id: Option<String>,
}

#[derive(Serialize)]
struct TicketResponse {
    ticket: String,
    ws_url: String,
    expires_at: i64,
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

    let submission = MatchSubmission {
        player_name: receipt.player_name,
        score: receipt.score,
        kills: receipt.kills,
        max_length: receipt.length,
        skin_id: "gold".to_string(),
        match_duration_seconds: 0,
        was_top1: receipt.was_top1,
    };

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
    Json(body): Json<TicketRequest>,
) -> Response {
    if body.room_id.trim().is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "room_id must be 1-64 characters",
        );
    }
    let ticket = match repo::issue_ticket(
        &state.pool,
        "slither-player",
        body.room_id.trim(),
        body.skin_id.as_deref(),
        300,
    )
    .await
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("slither issue_ticket failed: {e}");
            return fail(StatusCode::INTERNAL_SERVER_ERROR, "Failed to issue ticket");
        }
    };

    Json(TicketResponse {
        ticket: ticket.ticket,
        ws_url: format!("/api/slither/ws/{}", body.room_id.trim()),
        expires_at: ticket.expires_at.timestamp_millis(),
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_from_json_array() {
        assert_eq!(value_to_strings(&json!(["a", "b"])), vec!["a", "b"]);
        assert!(value_to_strings(&json!([])).is_empty());
        assert!(value_to_strings(&json!({})).is_empty());
    }
}
