use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};

use crate::http_auth::AppState;

#[derive(Debug, Default, Deserialize)]
pub struct LeaderboardQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeaderboardEntry {
    pub subject_id: String,
    pub display_name: String,
    pub wins: i64,
    pub matches_played: i64,
    pub total_score: i64,
    pub best_score: i64,
    pub rank: usize,
}

#[derive(Debug, sqlx::FromRow)]
struct LeaderboardRow {
    subject_id: String,
    display_name: String,
    wins: i64,
    matches_played: i64,
    total_score: i64,
    best_score: i64,
}

const LEADERBOARD_SQL: &str = r#"
SELECT
    COALESCE(bmp.subject_id, bmp.display_name_snapshot) AS subject_id,
    MAX(bmp.display_name_snapshot) AS display_name,
    COUNT(*) FILTER (WHERE bmp.placement = 1 OR bmp.outcome = 'win') AS wins,
    COUNT(*) AS matches_played,
    COALESCE(SUM(bmp.score), 0)::bigint AS total_score,
    COALESCE(MAX(bmp.score), 0)::bigint AS best_score
FROM bonkimals_match_players bmp
INNER JOIN bonkimals_matches bm ON bm.id = bmp.match_id
WHERE bm.game_type = 'bonkimals'
  AND COALESCE((bmp.stats->>'is_bot')::boolean, false) = false
GROUP BY COALESCE(bmp.subject_id, bmp.display_name_snapshot)
ORDER BY wins DESC, total_score DESC, matches_played ASC, display_name ASC
LIMIT $1
"#;

pub async fn get_leaderboard(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LeaderboardQuery>,
) -> impl IntoResponse {
    let Some(db) = state.db.as_ref() else {
        return (StatusCode::OK, Json(Vec::<LeaderboardEntry>::new())).into_response();
    };

    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    match sqlx::query_as::<_, LeaderboardRow>(LEADERBOARD_SQL)
        .bind(limit)
        .fetch_all(db.pool())
        .await
    {
        Ok(rows) => {
            let entries: Vec<LeaderboardEntry> = rows
                .into_iter()
                .enumerate()
                .map(|(idx, r)| LeaderboardEntry {
                    subject_id: r.subject_id,
                    display_name: r.display_name,
                    wins: r.wins,
                    matches_played: r.matches_played,
                    total_score: r.total_score,
                    best_score: r.best_score,
                    rank: idx + 1,
                })
                .collect();
            (StatusCode::OK, Json(entries)).into_response()
        }
        Err(err) => {
            tracing::warn!(error = %err, "Failed to query bonkimals leaderboard");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Failed to query leaderboard" })),
            )
                .into_response()
        }
    }
}
