use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Row};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("Connection error: {0}")]
    Connection(#[from] sqlx::Error),
    #[error("Migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("Database not configured")]
    NotConfigured,
    #[error("User not found")]
    UserNotFound,
    #[error("Room not found")]
    RoomNotFound,
    #[error("Conflict: {0}")]
    Conflict(String),
}

pub type DbResult<T> = Result<T, DbError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub email: String,
    pub display_name: String,
    pub password_hash: String,
    pub role: String,
    pub is_active: bool,
    pub starter_claimed: bool,
    pub password_must_change: bool,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl User {
    pub fn is_admin(&self) -> bool {
        matches!(self.role.as_str(), "admin" | "owner")
    }

    pub fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            id: row.get("id"),
            username: row.get("username"),
            email: row.get("email"),
            display_name: row.get("display_name"),
            password_hash: row.get("password_hash"),
            role: row.get("role"),
            is_active: row.get("is_active"),
            starter_claimed: row.get("starter_claimed"),
            password_must_change: row.get("password_must_change"),
            last_login_at: row.get("last_login_at"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BonkimalsTicketNonce {
    pub nonce: String,
    pub room_id: String,
    pub subject_id: String,
    pub expires_at: DateTime<Utc>,
    pub consumed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchRecord {
    pub id: String,
    pub room_code: String,
    pub game_type: String,
    pub host_subject_id: String,
    pub status: String,
    pub player_count: i32,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_ms: i64,
    pub config_version: String,
    pub seed: Option<String>,
    pub result_summary: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchPlayerRecord {
    pub id: String,
    pub match_id: String,
    pub subject_id: String,
    pub display_name_snapshot: String,
    pub is_guest: bool,
    pub score: i32,
    pub placement: i32,
    pub outcome: String,
    pub safe_rounds: i32,
    pub stats: Option<serde_json::Value>,
    pub connected_end_state: String,
    pub created_at: DateTime<Utc>,
}

pub struct DbPool {
    pool: PgPool,
}

impl DbPool {
    /// Supabase Free caps a pooler endpoint at a handful of connections, and
    /// Render Free cannot afford a large pool either: clamp every request
    /// into 5..=8 connections.
    pub(crate) fn effective_max_connections(requested: u32) -> u32 {
        requested.clamp(5, 8)
    }

    pub async fn new(database_url: &str, max_connections: u32) -> DbResult<Self> {
        let connect_opts: PgConnectOptions = database_url.parse()?;
        let pool = PgPoolOptions::new()
            .max_connections(Self::effective_max_connections(max_connections))
            .acquire_timeout(Duration::from_secs(10))
            .connect_with(connect_opts.statement_cache_capacity(0))
            .await?;
        Ok(Self { pool })
    }

    pub fn from_url(database_url: &str) -> DbResult<Self> {
        let connect_opts: PgConnectOptions = database_url.parse()?;
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(10))
            .connect_lazy_with(connect_opts.statement_cache_capacity(0));
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn health_check(&self) -> DbResult<()> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Apply the Rust `migrations/` set (idempotent, `IF NOT EXISTS`).
    ///
    /// Safe to run against a database already migrated by Alembic during the
    /// Strangler-Fig transition: the SQL is guarded so existing tables/indexes
    /// are left untouched.
    pub async fn run_migrations(&self) -> DbResult<()> {
        sqlx::migrate!("../../migrations").run(&self.pool).await?;
        Ok(())
    }

    pub async fn find_user_by_identifier(&self, identifier: &str) -> DbResult<Option<User>> {
        let norm = identifier.trim().to_lowercase();
        let row = sqlx::query(
            "SELECT id, username, email, display_name, password_hash, role, is_active, starter_claimed, password_must_change, last_login_at, created_at, updated_at FROM users WHERE username = $1 OR email = $1 LIMIT 1",
        )
        .bind(&norm)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| User::from_row(&r)))
    }

    pub async fn find_user_by_id(&self, user_id: &str) -> DbResult<Option<User>> {
        let row = sqlx::query(
            "SELECT id, username, email, display_name, password_hash, role, is_active, starter_claimed, password_must_change, last_login_at, created_at, updated_at FROM users WHERE id = $1 LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| User::from_row(&r)))
    }

    pub async fn update_last_login(&self, user_id: &str) -> DbResult<()> {
        sqlx::query("UPDATE users SET last_login_at = NOW() WHERE id = $1")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Insert a new user and return the persisted row.
    ///
    /// Uniqueness violations (duplicate username/email) surface as
    /// [`DbError::Conflict`] so callers can map them to HTTP 409.
    pub async fn create_user(
        &self,
        id: &str,
        username: &str,
        email: &str,
        display_name: &str,
        password_hash: &str,
        role: &str,
    ) -> DbResult<User> {
        let row = sqlx::query(
            "INSERT INTO users (id, username, email, display_name, password_hash, role, is_active, starter_claimed, password_must_change, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, TRUE, FALSE, FALSE, NOW(), NOW()) \
             RETURNING id, username, email, display_name, password_hash, role, is_active, starter_claimed, password_must_change, last_login_at, created_at, updated_at",
        )
        .bind(id)
        .bind(username)
        .bind(email)
        .bind(display_name)
        .bind(password_hash)
        .bind(role)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| match e {
            // 23505 = unique_violation (constraint-name agnostic).
            sqlx::Error::Database(ref db_err) if db_err.code().as_deref() == Some("23505") => {
                DbError::Conflict("Username or email already exists".to_string())
            }
            other => DbError::Connection(other),
        })?;

        Ok(User::from_row(&row))
    }

    pub async fn issue_ticket(
        &self,
        nonce: &str,
        room_id: &str,
        subject_id: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()> {
        sqlx::query(
            "INSERT INTO bonkimals_ticket_nonces (nonce, room_id, subject_id, expires_at, created_at) VALUES ($1, $2, $3, $4, NOW())",
        )
        .bind(nonce)
        .bind(room_id)
        .bind(subject_id)
        .bind(expires_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn consume_ticket(
        &self,
        nonce: &str,
        room_id: &str,
        subject_id: &str,
        now: DateTime<Utc>,
    ) -> DbResult<bool> {
        let result = sqlx::query(
            "UPDATE bonkimals_ticket_nonces SET consumed_at = $4 WHERE nonce = $1 AND room_id = $2 AND subject_id = $3 AND consumed_at IS NULL AND expires_at > $4",
        )
        .bind(nonce)
        .bind(room_id)
        .bind(subject_id)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected() == 1)
    }

    pub async fn cleanup_expired_nonces(&self, cutoff: DateTime<Utc>) -> DbResult<u64> {
        let result = sqlx::query("DELETE FROM bonkimals_ticket_nonces WHERE expires_at < $1")
            .bind(cutoff)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected())
    }

    pub async fn create_match(&self, record: &MatchRecord) -> DbResult<String> {
        sqlx::query(
            "INSERT INTO bonkimals_matches (id, room_code, game_type, host_subject_id, status, player_count, started_at, ended_at, duration_ms, config_version, seed, result_summary, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) ON CONFLICT (id) DO NOTHING",
        )
        .bind(&record.id)
        .bind(&record.room_code)
        .bind(&record.game_type)
        .bind(&record.host_subject_id)
        .bind(&record.status)
        .bind(record.player_count)
        .bind(record.started_at)
        .bind(record.ended_at)
        .bind(record.duration_ms)
        .bind(&record.config_version)
        .bind(&record.seed)
        .bind(&record.result_summary)
        .bind(record.created_at)
        .execute(&self.pool)
        .await?;

        Ok(record.id.clone())
    }

    pub async fn create_match_players(&self, players: &[MatchPlayerRecord]) -> DbResult<()> {
        for p in players {
            sqlx::query(
                "INSERT INTO bonkimals_match_players (id, match_id, subject_id, display_name_snapshot, is_guest, score, placement, outcome, safe_rounds, stats, connected_end_state, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) ON CONFLICT (id) DO NOTHING",
            )
            .bind(&p.id)
            .bind(&p.match_id)
            .bind(&p.subject_id)
            .bind(&p.display_name_snapshot)
            .bind(p.is_guest)
            .bind(p.score)
            .bind(p.placement)
            .bind(&p.outcome)
            .bind(p.safe_rounds)
            .bind(&p.stats)
            .bind(&p.connected_end_state)
            .bind(p.created_at)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    pub async fn get_match(&self, match_id: &str) -> DbResult<Option<MatchRecord>> {
        let row = sqlx::query(
            "SELECT id, room_code, game_type, host_subject_id, status, player_count, started_at, ended_at, duration_ms, config_version, seed, result_summary, created_at FROM bonkimals_matches WHERE id = $1",
        )
        .bind(match_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| MatchRecord {
            id: r.get("id"),
            room_code: r.get("room_code"),
            game_type: r.get("game_type"),
            host_subject_id: r.get("host_subject_id"),
            status: r.get("status"),
            player_count: r.get("player_count"),
            started_at: r.get("started_at"),
            ended_at: r.get("ended_at"),
            duration_ms: r.get("duration_ms"),
            config_version: r.get("config_version"),
            seed: r.get("seed"),
            result_summary: r.get("result_summary"),
            created_at: r.get("created_at"),
        }))
    }

    pub async fn get_match_players(&self, match_id: &str) -> DbResult<Vec<MatchPlayerRecord>> {
        let rows = sqlx::query(
            "SELECT id, match_id, subject_id, display_name_snapshot, is_guest, score, placement, outcome, safe_rounds, stats, connected_end_state, created_at FROM bonkimals_match_players WHERE match_id = $1 ORDER BY placement ASC",
        )
        .bind(match_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| MatchPlayerRecord {
                id: r.get("id"),
                match_id: r.get("match_id"),
                subject_id: r.get("subject_id"),
                display_name_snapshot: r.get("display_name_snapshot"),
                is_guest: r.get("is_guest"),
                score: r.get("score"),
                placement: r.get("placement"),
                outcome: r.get("outcome"),
                safe_rounds: r.get("safe_rounds"),
                stats: r.get("stats"),
                connected_end_state: r.get("connected_end_state"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn find_match_by_room_code(&self, room_code: &str) -> DbResult<Option<MatchRecord>> {
        let row = sqlx::query(
            "SELECT id, room_code, game_type, host_subject_id, status, player_count, started_at, ended_at, duration_ms, config_version, seed, result_summary, created_at FROM bonkimals_matches WHERE room_code = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(room_code)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| MatchRecord {
            id: r.get("id"),
            room_code: r.get("room_code"),
            game_type: r.get("game_type"),
            host_subject_id: r.get("host_subject_id"),
            status: r.get("status"),
            player_count: r.get("player_count"),
            started_at: r.get("started_at"),
            ended_at: r.get("ended_at"),
            duration_ms: r.get("duration_ms"),
            config_version: r.get("config_version"),
            seed: r.get("seed"),
            result_summary: r.get("result_summary"),
            created_at: r.get("created_at"),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Migration plan §1.2 (Supabase Free): the pool must never exceed the
    /// pooler limit nor drop below a usable minimum.
    #[test]
    fn pool_size_is_clamped_to_the_supabase_free_window() {
        assert_eq!(DbPool::effective_max_connections(0), 5);
        assert_eq!(DbPool::effective_max_connections(1), 5);
        assert_eq!(DbPool::effective_max_connections(5), 5);
        assert_eq!(DbPool::effective_max_connections(6), 6);
        assert_eq!(DbPool::effective_max_connections(8), 8);
        assert_eq!(DbPool::effective_max_connections(50), 8);
    }

    /// The lazy constructor is what `bin/platform-api` uses against the
    /// IPv4 Supabase pooler: fixed size, short acquire timeout, and no
    /// eager connection (the pooler may be asleep).
    ///
    /// Runs inside a Tokio runtime because `sqlx` lazy pools spawn their
    /// maintenance task on the current runtime at construction time.
    #[tokio::test]
    async fn lazy_pool_uses_pooler_safe_defaults_without_connecting() {
        let db = DbPool::from_url(
            "postgres://user:password@db.example.supabase.com:6543/postgres?sslmode=require",
        )
        .expect("pooler URL parses");

        let options = db.pool().options();
        assert_eq!(options.get_max_connections(), 5);
        assert_eq!(options.get_acquire_timeout(), Duration::from_secs(10));
        assert_eq!(
            db.pool().size(),
            0,
            "a lazy pool must not open connections before the first request"
        );
    }
}
