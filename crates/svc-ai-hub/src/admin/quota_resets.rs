//! Admin endpoints for platform quota resets (`/platform-quota-resets` & `/quota-resets`).

use crate::admin::user_quotas::{is_valid_platform_key, parse_flexible_datetime};
use crate::admin::{
    audit_global, db_error, fail, require_admin, AiHubAdminState, AuthenticatedAdmin,
};
use crate::repo;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

pub async fn list_quota_resets(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    match repo::list_platform_quota_resets(&state.pool).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct PlatformQuotaResetPayload {
    #[serde(default)]
    platform_key: String,
    platform_name: String,
    reset_at: Option<String>,
    #[serde(default = "default_tz")]
    timezone: String,
    #[serde(default)]
    note: String,
}

fn default_tz() -> String {
    "Asia/Ho_Chi_Minh".to_string()
}

pub async fn create_quota_reset(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<PlatformQuotaResetPayload>,
) -> Response {
    let key = body.platform_key.trim().to_ascii_lowercase();
    if !is_valid_platform_key(&key) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid platform_key");
    }
    let name = body.platform_name.trim();
    if name.is_empty() || name.len() > 120 {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid platform_name");
    }
    let reset_at = match parse_flexible_datetime(body.reset_at.as_deref()) {
        Ok(dt) => dt,
        Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
    };
    match repo::create_platform_quota_reset(
        &state.pool,
        &key,
        name,
        reset_at,
        body.timezone.trim(),
        &body.note,
    )
    .await
    {
        Ok(row) => {
            audit_global(
                &state.pool,
                &claims,
                "PLATFORM_QUOTA_RESET_CREATED",
                "platform_quota_reset",
                Some(row.platform_key.clone()),
                json!({ "platform_name": row.platform_name }),
            )
            .await;
            (StatusCode::CREATED, Json(row)).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Platform quota reset already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn upsert_quota_reset(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path(platform_key): Path<String>,
    Json(body): Json<PlatformQuotaResetPayload>,
) -> Response {
    let path_key = platform_key.trim().to_ascii_lowercase();
    if !is_valid_platform_key(&path_key) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid platform_key");
    }
    if !body.platform_key.trim().is_empty() && body.platform_key.trim() != path_key {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Platform key mismatch");
    }
    let name = body.platform_name.trim();
    if name.is_empty() || name.len() > 120 {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid platform_name");
    }
    let reset_at = match parse_flexible_datetime(body.reset_at.as_deref()) {
        Ok(dt) => dt,
        Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
    };
    match repo::upsert_platform_quota_reset(
        &state.pool,
        &path_key,
        name,
        reset_at,
        body.timezone.trim(),
        &body.note,
    )
    .await
    {
        Ok(row) => {
            audit_global(
                &state.pool,
                &claims,
                "PLATFORM_QUOTA_RESET_UPDATED",
                "platform_quota_reset",
                Some(row.platform_key.clone()),
                json!({ "platform_name": row.platform_name }),
            )
            .await;
            Json(row).into_response()
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_quota_reset(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(key_or_id): Path<String>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match repo::delete_platform_quota_reset(&state.pool, &key_or_id).await {
        Ok(true) => {
            audit_global(
                &state.pool,
                &claims,
                "PLATFORM_QUOTA_RESET_DELETED",
                "platform_quota_reset",
                Some(key_or_id),
                json!({}),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Platform quota reset not found"),
        Err(err) => db_error(err),
    }
}
