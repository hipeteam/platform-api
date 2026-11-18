//! Admin endpoints for user quotas (`/api/ai-hub/user-quotas*`) and shared window normalization.

use crate::admin::{
    audit_global, db_error, fail, require_admin, AiHubAdminState, AuthenticatedAdmin,
};
use crate::repo::{self, UserQuotaWriteInput};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};

pub(crate) fn is_valid_platform_key(key: &str) -> bool {
    (1..=80).contains(&key.len())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub(crate) fn parse_flexible_datetime(
    raw: Option<&str>,
) -> Result<Option<DateTime<Utc>>, &'static str> {
    let Some(s) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(Some(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc)));
        }
    }
    Err("Invalid timestamp format")
}

#[derive(Debug, Deserialize)]
pub struct UserQuotaWindowInput {
    limit_id: Option<String>,
    label: String,
    scope: Option<String>,
    used_percent: Option<f64>,
    remaining_percent: Option<f64>,
    remaining_fraction: Option<f64>,
    #[serde(default = "default_true")]
    usage_known: bool,
    window_duration_minutes: Option<i32>,
    resets_at: Option<String>,
}

fn default_true() -> bool {
    true
}

pub(crate) struct NormalizedWindows {
    pub windows_json: Value,
    pub min_remaining: Option<i32>,
    pub earliest_reset: Option<DateTime<Utc>>,
}

pub(crate) fn normalize_windows(
    windows: &[UserQuotaWindowInput],
) -> Result<NormalizedWindows, &'static str> {
    let mut normalized = Vec::with_capacity(windows.len());
    let mut remaining_values = Vec::new();
    let mut reset_times = Vec::new();

    for w in windows {
        let label = w.label.trim();
        if label.is_empty() || label.len() > 120 {
            return Err("Window label must be 1-120 characters");
        }
        let supplied = [w.used_percent, w.remaining_percent, w.remaining_fraction]
            .into_iter()
            .filter(|v| v.is_some())
            .count();
        if w.usage_known && supplied == 0 {
            return Err("A quota window with known usage must include a percentage or fraction.");
        }
        if !w.usage_known && supplied > 0 {
            return Err(
                "A quota window with unknown usage cannot include a percentage or fraction.",
            );
        }
        if let Some(u) = w.used_percent {
            if !(0.0..=100.0).contains(&u) {
                return Err("used_percent must be between 0 and 100");
            }
        }
        if let Some(r) = w.remaining_percent {
            if !(0.0..=100.0).contains(&r) {
                return Err("remaining_percent must be between 0 and 100");
            }
        }
        if let Some(f) = w.remaining_fraction {
            if !(0.0..=1.0).contains(&f) {
                return Err("remaining_fraction must be between 0 and 1");
            }
        }

        let remaining = if w.usage_known {
            let raw = w
                .remaining_percent
                .or_else(|| w.remaining_fraction.map(|f| f * 100.0))
                .or_else(|| w.used_percent.map(|u| 100.0 - u));
            raw.map(|v| (v * 1000.0).round() / 1000.0)
        } else {
            None
        };
        if let Some(rem) = remaining {
            remaining_values.push(rem);
        }
        let used = remaining.map(|r| ((100.0 - r) * 1000.0).round() / 1000.0);
        let resets_at = parse_flexible_datetime(w.resets_at.as_deref())?;
        if let Some(dt) = resets_at {
            reset_times.push(dt);
        }

        normalized.push(json!({
            "limit_id": w.limit_id,
            "label": label,
            "scope": w.scope,
            "used_percent": used,
            "remaining_percent": remaining,
            "usage_known": w.usage_known,
            "window_duration_minutes": w.window_duration_minutes,
            "resets_at": resets_at.map(|dt| dt.to_rfc3339()),
        }));
    }

    let min_remaining = remaining_values
        .into_iter()
        .reduce(f64::min)
        .map(|v| v.round() as i32);
    let earliest_reset = reset_times.into_iter().min();
    Ok(NormalizedWindows {
        windows_json: Value::Array(normalized),
        min_remaining,
        earliest_reset,
    })
}

#[derive(Debug, Deserialize)]
pub struct UserQuotaListQuery {
    platform_key: Option<String>,
}

pub async fn list_user_quotas(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<UserQuotaListQuery>,
) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    match repo::list_user_quotas(&state.pool, query.platform_key.as_deref()).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct UserQuotaPayload {
    platform_key: String,
    account_name: String,
    user_email: Option<String>,
    #[serde(default = "default_plan_tier")]
    plan_tier: String,
    quota_remaining: Option<i32>,
    quota_limit: Option<i32>,
    #[serde(default = "default_quota_unit")]
    quota_unit: String,
    reset_at: Option<String>,
    #[serde(default)]
    quota_windows: Vec<UserQuotaWindowInput>,
    #[serde(default = "default_tz")]
    timezone: String,
    #[serde(default = "default_active_status")]
    status: String,
    #[serde(default)]
    note: String,
}

fn default_plan_tier() -> String {
    "Free".to_string()
}

fn default_quota_unit() -> String {
    "requests".to_string()
}

fn default_tz() -> String {
    "Asia/Ho_Chi_Minh".to_string()
}

fn default_active_status() -> String {
    "ACTIVE".to_string()
}

pub async fn create_user_quota(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<UserQuotaPayload>,
) -> Response {
    let platform_key = body.platform_key.trim().to_ascii_lowercase();
    let account_name = body.account_name.trim();
    if !is_valid_platform_key(&platform_key) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid platform_key");
    }
    if account_name.is_empty() || account_name.len() > 120 {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid account_name");
    }
    let parsed_reset = match parse_flexible_datetime(body.reset_at.as_deref()) {
        Ok(dt) => dt,
        Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
    };

    let (quota_remaining, quota_limit, quota_unit, reset_at, windows_json) =
        if !body.quota_windows.is_empty() {
            let norm = match normalize_windows(&body.quota_windows) {
                Ok(n) => n,
                Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
            };
            (
                norm.min_remaining,
                Some(100),
                "%".to_string(),
                norm.earliest_reset.or(parsed_reset),
                Some(norm.windows_json),
            )
        } else {
            let reset = parsed_reset.unwrap_or_else(|| {
                let days = repo::default_reset_step_days(&platform_key, &body.plan_tier);
                Utc::now() + Duration::days(days)
            });
            (
                body.quota_remaining,
                body.quota_limit,
                body.quota_unit.clone(),
                Some(reset),
                None,
            )
        };

    let input = UserQuotaWriteInput {
        platform_key: &platform_key,
        account_name,
        user_email: body.user_email.as_deref().map(str::trim),
        plan_tier: body.plan_tier.trim(),
        quota_remaining,
        quota_limit,
        quota_unit: quota_unit.trim(),
        reset_at,
        timezone: body.timezone.trim(),
        status: body.status.trim(),
        note: &body.note,
        quota_windows_json: windows_json,
    };

    match repo::create_user_quota(&state.pool, &input).await {
        Ok(row) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_QUOTA_CREATED",
                "user_quota",
                Some(row.id.to_string()),
                json!({ "platform_key": row.platform_key, "account_name": row.account_name }),
            )
            .await;
            (StatusCode::CREATED, Json(row)).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => fail(
            StatusCode::CONFLICT,
            format!("Quota record for {platform_key}/{account_name} already exists."),
        ),
        Err(err) => db_error(err),
    }
}

pub async fn update_user_quota(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path(quota_id): Path<i32>,
    Json(body): Json<UserQuotaPayload>,
) -> Response {
    let platform_key = body.platform_key.trim().to_ascii_lowercase();
    let account_name = body.account_name.trim();
    if !is_valid_platform_key(&platform_key) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid platform_key");
    }
    if account_name.is_empty() || account_name.len() > 120 {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid account_name");
    }
    let parsed_reset = match parse_flexible_datetime(body.reset_at.as_deref()) {
        Ok(dt) => dt,
        Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
    };

    let (quota_remaining, quota_limit, quota_unit, reset_at, windows_json) =
        if !body.quota_windows.is_empty() {
            let norm = match normalize_windows(&body.quota_windows) {
                Ok(n) => n,
                Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
            };
            (
                norm.min_remaining,
                Some(100),
                "%".to_string(),
                norm.earliest_reset.or(parsed_reset),
                Some(norm.windows_json),
            )
        } else {
            (
                body.quota_remaining,
                body.quota_limit,
                body.quota_unit.clone(),
                parsed_reset,
                None,
            )
        };

    let input = UserQuotaWriteInput {
        platform_key: &platform_key,
        account_name,
        user_email: body.user_email.as_deref().map(str::trim),
        plan_tier: body.plan_tier.trim(),
        quota_remaining,
        quota_limit,
        quota_unit: quota_unit.trim(),
        reset_at,
        timezone: body.timezone.trim(),
        status: body.status.trim(),
        note: &body.note,
        quota_windows_json: windows_json,
    };

    match repo::update_user_quota(&state.pool, quota_id, &input).await {
        Ok(Some(row)) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_QUOTA_UPDATED",
                "user_quota",
                Some(row.id.to_string()),
                json!({ "platform_key": row.platform_key, "account_name": row.account_name }),
            )
            .await;
            Json(row).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "User quota record not found."),
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Quota record already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_user_quota(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(quota_id): Path<i32>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match repo::delete_user_quota(&state.pool, quota_id).await {
        Ok(true) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_QUOTA_DELETED",
                "user_quota",
                Some(quota_id.to_string()),
                json!({}),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "User quota record not found."),
        Err(err) => db_error(err),
    }
}

pub async fn rollover_user_quotas(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    match repo::rollover_user_quota_resets(&state.pool).await {
        Ok((updated_count, evaluated_at)) => Json(json!({
            "ok": true,
            "updated_count": updated_count,
            "evaluated_at": evaluated_at.to_rfc3339(),
        }))
        .into_response(),
        Err(err) => db_error(err),
    }
}
