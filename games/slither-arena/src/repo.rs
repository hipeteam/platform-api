//! sqlx repository for Slither Arena: score records, careers, and WS tickets.

use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CareerRow {
    pub player_name: String,
    pub highest_score: i32,
    pub highest_kills: i32,
    pub max_length: i32,
    pub total_matches: i32,
    pub total_kills: i32,
    pub total_score: i64,
    pub used_skins: Value,
    pub achievements: Value,
    pub last_played_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct TicketRow {
    pub id: String,
    pub ticket: String,
    pub player_id: String,
    pub room_id: String,
    pub skin_id: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub used: bool,
    pub created_at: DateTime<Utc>,
}

/// Validated match submission (already verified against a server receipt).
#[derive(Debug, Clone)]
pub struct MatchSubmission {
    pub player_name: String,
    pub score: i32,
    pub kills: i32,
    pub max_length: i32,
    pub skin_id: String,
    pub match_duration_seconds: i32,
    pub was_top1: bool,
}

#[derive(Debug, Clone)]
pub struct SubmitOutcome {
    pub record_id: String,
    pub is_new_record: bool,
    pub highest_score: i32,
    pub highest_kills: i32,
    pub total_matches: i32,
    pub total_kills: i32,
    pub total_score: i64,
    pub max_length: i32,
    pub used_skins: Vec<String>,
    pub achievements: Value,
    pub new_achievements: Vec<String>,
}

pub async fn get_career(
    pool: &PgPool,
    player_name: &str,
) -> Result<Option<CareerRow>, sqlx::Error> {
    sqlx::query_as::<_, CareerRow>("SELECT * FROM slither_player_careers WHERE player_name = $1")
        .bind(player_name.trim())
        .fetch_optional(pool)
        .await
}

pub async fn list_leaderboard(pool: &PgPool, limit: i64) -> Result<Vec<CareerRow>, sqlx::Error> {
    sqlx::query_as::<_, CareerRow>(
        "SELECT * FROM slither_player_careers \
         ORDER BY highest_score DESC, highest_kills DESC, total_matches DESC LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn count_careers(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM slither_player_careers")
        .fetch_one(pool)
        .await
}

/// Persist an audit record + update the player career atomically.
pub async fn submit_match(
    pool: &PgPool,
    sub: &MatchSubmission,
) -> Result<SubmitOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let now = Utc::now();
    let record_id = Uuid::new_v4().to_string();

    sqlx::query(
        "INSERT INTO slither_score_records \
         (id, player_name, score, kills, max_length, skin_id, match_duration_seconds, was_top1, created_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(&record_id)
    .bind(&sub.player_name)
    .bind(sub.score)
    .bind(sub.kills)
    .bind(sub.max_length)
    .bind(&sub.skin_id)
    .bind(sub.match_duration_seconds)
    .bind(sub.was_top1)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    let existing = sqlx::query_as::<_, CareerRow>(
        "SELECT * FROM slither_player_careers WHERE player_name = $1 FOR UPDATE",
    )
    .bind(&sub.player_name)
    .fetch_optional(&mut *tx)
    .await?;

    let (
        is_new_record,
        highest_score,
        highest_kills,
        max_length,
        total_matches,
        total_kills,
        total_score,
        used_skins,
        mut achievements,
    ) = match existing {
        None => {
            sqlx::query(
                "INSERT INTO slither_player_careers \
                 (player_name, highest_score, highest_kills, max_length, total_matches, \
                  total_kills, total_score, used_skins, achievements, last_played_at, created_at) \
                 VALUES ($1,$2,$3,$4,1,$5,$6,$7,$8,$9,$9)",
            )
            .bind(&sub.player_name)
            .bind(sub.score)
            .bind(sub.kills)
            .bind(sub.max_length)
            .bind(sub.kills)
            .bind(sub.score as i64)
            .bind(json!([sub.skin_id]))
            .bind(json!({}))
            .bind(now)
            .execute(&mut *tx)
            .await?;
            (
                true,
                sub.score,
                sub.kills,
                sub.max_length,
                1,
                sub.kills,
                sub.score as i64,
                vec![sub.skin_id.clone()],
                json!({}),
            )
        }
        Some(c) => {
            let mut skins: Vec<String> = c
                .used_skins
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            if !skins.iter().any(|s| s == &sub.skin_id) {
                skins.push(sub.skin_id.clone());
            }
            sqlx::query(
                "UPDATE slither_player_careers SET \
                 highest_score=$2, highest_kills=$3, max_length=$4, total_matches=$5, \
                 total_kills=$6, total_score=$7, used_skins=$8, achievements=$9, last_played_at=$10 \
                 WHERE player_name=$1",
            )
            .bind(&sub.player_name)
            .bind(sub.score.max(c.highest_score))
            .bind(sub.kills.max(c.highest_kills))
            .bind(sub.max_length.max(c.max_length))
            .bind(c.total_matches + 1)
            .bind(c.total_kills + sub.kills)
            .bind(c.total_score + sub.score as i64)
            .bind(json!(skins))
            .bind(&c.achievements)
            .bind(now)
            .execute(&mut *tx)
            .await?;
            (
                sub.score > c.highest_score,
                sub.score.max(c.highest_score),
                sub.kills.max(c.highest_kills),
                sub.max_length.max(c.max_length),
                c.total_matches + 1,
                c.total_kills + sub.kills,
                c.total_score + sub.score as i64,
                skins,
                c.achievements,
            )
        }
    };

    let new_achievements =
        apply_achievements(&mut achievements, sub, total_matches, used_skins.len());

    sqlx::query("UPDATE slither_player_careers SET achievements = $2 WHERE player_name = $1")
        .bind(&sub.player_name)
        .bind(&achievements)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(SubmitOutcome {
        record_id,
        is_new_record,
        highest_score,
        highest_kills,
        total_matches,
        total_kills,
        total_score,
        max_length,
        used_skins,
        achievements,
        new_achievements,
    })
}

pub(crate) fn apply_achievements(
    achievements: &mut Value,
    sub: &MatchSubmission,
    total_matches: i32,
    used_skins_count: usize,
) -> Vec<String> {
    if !achievements.is_object() {
        *achievements = json!({});
    }
    let obj = achievements.as_object_mut().unwrap();
    let mut unlocked = Vec::new();

    let unlock =
        |id: &str, title: &str, obj: &mut serde_json::Map<String, Value>, out: &mut Vec<String>| {
            if !obj.contains_key(id) {
                obj.insert(id.to_string(), json!(true));
                out.push(title.to_string());
            }
        };

    if sub.kills >= 1 {
        unlock("first_kill", "Phát Súng Đầu Tiên", obj, &mut unlocked);
    }
    if sub.kills >= 3 {
        unlock("slayer", "Chiến Thần Đồ Tể", obj, &mut unlocked);
    }
    if sub.max_length >= 35 {
        unlock("giant_snake", "Người Khổng Lồ", obj, &mut unlocked);
    }
    if sub.score >= 2000 {
        unlock("score_2000", "Cột Mốc 2,000 Điểm", obj, &mut unlocked);
    }
    if sub.was_top1 {
        unlock("arena_king", "Vua Đấu Trường", obj, &mut unlocked);
    }
    if sub.score >= 500 {
        unlock("speed_boost", "Bão Táp Bứt Tốc", obj, &mut unlocked);
    }
    if total_matches >= 5 {
        unlock("veteran", "Chiến Binh Bền Bỉ", obj, &mut unlocked);
    }
    if used_skins_count >= 4 {
        unlock("fashionista", "Bộ Sưu Tập Đỉnh Cao", obj, &mut unlocked);
    }

    unlocked
}

// ---------------------------------------------------------------------------
// Tickets
// ---------------------------------------------------------------------------

pub async fn issue_ticket(
    pool: &PgPool,
    player_id: &str,
    room_id: &str,
    skin_id: Option<&str>,
    ttl_seconds: i64,
) -> Result<TicketRow, sqlx::Error> {
    let id = Uuid::new_v4().to_string();
    // 64 hex chars, mirroring Python secrets.token_hex(32).
    let ticket = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let now = Utc::now();
    let expires_at = now + chrono::Duration::seconds(ttl_seconds);
    sqlx::query_as::<_, TicketRow>(
        "INSERT INTO slither_tickets \
         (id, ticket, player_id, room_id, skin_id, expires_at, used, created_at) \
         VALUES ($1,$2,$3,$4,$5,$6,FALSE,$7) RETURNING *",
    )
    .bind(&id)
    .bind(&ticket)
    .bind(player_id)
    .bind(room_id)
    .bind(skin_id)
    .bind(expires_at)
    .bind(now)
    .fetch_one(pool)
    .await
}

/// Validate and consume a single-use ticket. Returns the row when valid.
pub async fn consume_ticket(
    pool: &PgPool,
    ticket_value: &str,
) -> Result<Option<TicketRow>, sqlx::Error> {
    let ticket = sqlx::query_as::<_, TicketRow>("SELECT * FROM slither_tickets WHERE ticket = $1")
        .bind(ticket_value)
        .fetch_optional(pool)
        .await?;

    let ticket = match ticket {
        Some(t) => t,
        None => return Ok(None),
    };
    let now = Utc::now();
    if ticket.used || now > ticket.expires_at {
        return Ok(None);
    }
    // Mark used (single-use) — guarded by the unique row.
    let affected =
        sqlx::query("UPDATE slither_tickets SET used = TRUE WHERE id = $1 AND used = FALSE")
            .bind(&ticket.id)
            .execute(pool)
            .await?
            .rows_affected();
    if affected == 0 {
        return Ok(None);
    }
    Ok(Some(ticket))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocks_in_python_order() {
        let mut ach = json!({});
        let sub = MatchSubmission {
            player_name: "A".into(),
            score: 2500,
            kills: 3,
            max_length: 40,
            skin_id: "gold".into(),
            match_duration_seconds: 100,
            was_top1: true,
        };
        let unlocked = apply_achievements(&mut ach, &sub, 5, 4);
        assert_eq!(
            unlocked,
            vec![
                "Phát Súng Đầu Tiên",
                "Chiến Thần Đồ Tể",
                "Người Khổng Lồ",
                "Cột Mốc 2,000 Điểm",
                "Vua Đấu Trường",
                "Bão Táp Bứt Tốc",
                "Chiến Binh Bền Bỉ",
                "Bộ Sưu Tập Đỉnh Cao",
            ]
        );
    }

    #[test]
    fn no_duplicate_unlocks() {
        let mut ach = json!({ "first_kill": true });
        let sub = MatchSubmission {
            player_name: "A".into(),
            score: 0,
            kills: 1,
            max_length: 16,
            skin_id: "gold".into(),
            match_duration_seconds: 0,
            was_top1: false,
        };
        let unlocked = apply_achievements(&mut ach, &sub, 1, 1);
        assert!(unlocked.is_empty());
    }
}
