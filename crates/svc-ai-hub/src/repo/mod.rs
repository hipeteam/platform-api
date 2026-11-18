//! Typed `sqlx` repository for the AI Hub control-plane and gateway tables.

pub mod accounts;
pub mod combos;
pub mod gateway;
pub mod platform_resets;
pub mod providers;
pub mod quota_agents;
pub mod roles;
pub mod user_quotas;
pub mod users;
pub mod workspace_members;
pub mod workspaces;

pub use accounts::*;
pub use combos::*;
pub use gateway::*;
pub use platform_resets::*;
pub use providers::*;
pub use quota_agents::*;
pub use roles::*;
pub use user_quotas::*;
pub use users::*;
pub use workspace_members::*;
pub use workspaces::*;

use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, Row};

/// Decode a Postgres `JSON` or `JSONB` column into `serde_json::Value`.
pub fn decode_json_value(row: &PgRow, col: &str, default: Value) -> Value {
    row.try_get::<Option<Json<Value>>, _>(col)
        .ok()
        .flatten()
        .map(|j| j.0)
        .unwrap_or(default)
}

/// Decode a Postgres `JSON` or `JSONB` array column into `Vec<String>`.
pub fn decode_string_array(row: &PgRow, col: &str) -> Vec<String> {
    let val = decode_json_value(row, col, Value::Array(Vec::new()));
    val.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a `sqlx` error is a PostgreSQL unique-violation (SQLSTATE 23505).
pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

/// Whether a `sqlx` error is a PostgreSQL foreign-key violation (SQLSTATE 23503).
pub fn is_foreign_key_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some("23503"))
}
