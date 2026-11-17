//! Love Lab Studio: admin-gated experience authoring + public recipient views.
//!
//! Mirrors the Python `app/routes/love_lab.py`:
//! - `POST /api/love-lab/unlock` — admin login (issues a shared session JWT)
//! - `POST /api/love-lab/lock`   — stateless lock (client drops its token)
//! - `GET  /api/love-lab/session`— is the caller an unlocked admin?
//! - `GET/POST/PUT /api/love-lab/experiences[/{id}]` — studio CRUD
//! - `GET  /api/love-lab/public/{slug}` — recipient view (counts a view)
//! - `POST /api/love-lab/public/{slug}/accept` — record acceptance

pub mod repo;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::NaiveDateTime;
use core_auth::{AuthService, SessionClaims};
use core_db::DbPool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use repo::{ExperiencePatch, ExperienceRow, NewExperience};

const LOCKED_MESSAGE: &str = "Love Lab is locked. Please unlock with password first.";
const ADMIN_DENIED: &str = "Admin access required";

/// Shared Love Lab state.
#[derive(Clone)]
pub struct LoveLabState {
    pub db: Arc<DbPool>,
    pub auth: Arc<AuthService>,
}

impl LoveLabState {
    pub fn new(db: Arc<DbPool>, auth: Arc<AuthService>) -> Self {
        Self { db, auth }
    }
}

/// Build the Love Lab router (`/api/love-lab/*`).
pub fn router(state: LoveLabState) -> Router {
    Router::new()
        .route("/api/love-lab/unlock", post(unlock))
        .route("/api/love-lab/lock", post(lock))
        .route("/api/love-lab/session", get(session))
        .route(
            "/api/love-lab/experiences",
            get(list_experiences).post(create_experience),
        )
        .route("/api/love-lab/experiences/:id", put(update_experience))
        .route("/api/love-lab/public/:slug", get(public_experience))
        .route("/api/love-lab/public/:slug/accept", post(public_accept))
        .with_state(state)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": message.into() }))).into_response()
}

fn fmt_naive(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S%.f").to_string()
}

fn extract_token(headers: &HeaderMap) -> Option<&str> {
    if let Some(value) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some((scheme, token)) = value.split_once(' ') {
            if scheme.eq_ignore_ascii_case("bearer") {
                return Some(token.trim());
            }
        }
    }
    if let Some(cookie) = headers.get("cookie").and_then(|v| v.to_str().ok()) {
        for part in cookie.split(';') {
            if let Some(token) = part.trim().strip_prefix("devnexus_love_lab_session=") {
                return Some(token);
            }
        }
    }
    None
}

/// Validate the session and require an admin/owner role.
#[allow(clippy::result_large_err)]
fn require_admin(state: &LoveLabState, headers: &HeaderMap) -> Result<SessionClaims, Response> {
    let token =
        extract_token(headers).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, LOCKED_MESSAGE))?;
    let claims = state
        .auth
        .validate_session_token(token)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, LOCKED_MESSAGE))?;
    let is_admin = claims
        .roles
        .iter()
        .any(|role| role == "admin" || role == "owner");
    if !is_admin {
        return Err(fail(StatusCode::FORBIDDEN, ADMIN_DENIED));
    }
    Ok(claims)
}

// ---------------------------------------------------------------------------
// Schemas
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct UnlockRequest {
    username: Option<String>,
    password: String,
}

#[derive(Serialize)]
struct UnlockResponse {
    authenticated: bool,
    message: String,
    token: Option<String>,
    access_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Serialize)]
struct SessionCheckResponse {
    authenticated: bool,
}

#[derive(Debug, Deserialize)]
struct ExperienceCreatePayload {
    #[serde(rename = "type", alias = "type_", default = "default_type")]
    type_: String,
    #[serde(default = "default_title")]
    title: String,
    #[serde(default = "default_recipient")]
    recipient_name: String,
    #[serde(default)]
    theme_config: Value,
    #[serde(default)]
    content_config: Value,
}

#[derive(Debug, Deserialize)]
struct ExperienceUpdatePayload {
    title: Option<String>,
    recipient_name: Option<String>,
    theme_config: Option<Value>,
    content_config: Option<Value>,
    status: Option<String>,
}

fn default_type() -> String {
    "confession".to_string()
}

fn default_title() -> String {
    "Our Little Secret".to_string()
}

fn default_recipient() -> String {
    "My Love".to_string()
}

#[derive(Serialize)]
struct ExperienceSummary {
    id: String,
    #[serde(rename = "type")]
    type_: String,
    title: String,
    slug: String,
    recipient_name: String,
    status: String,
    view_count: i32,
    accepted_at: Option<String>,
    created_at: String,
    updated_at: String,
}

impl From<&ExperienceRow> for ExperienceSummary {
    fn from(row: &ExperienceRow) -> Self {
        Self {
            id: row.id.clone(),
            type_: row.type_.clone(),
            title: row.title.clone(),
            slug: row.slug.clone(),
            recipient_name: row.recipient_name.clone(),
            status: row.status.clone(),
            view_count: row.view_count,
            accepted_at: row.accepted_at.map(fmt_naive),
            created_at: fmt_naive(row.created_at),
            updated_at: fmt_naive(row.updated_at),
        }
    }
}

#[derive(Serialize)]
struct PublicExperienceResponse {
    id: String,
    #[serde(rename = "type")]
    type_: String,
    title: String,
    slug: String,
    recipient_name: String,
    theme_config: Value,
    content_config: Value,
    has_passcode: bool,
    accepted_at: Option<String>,
}

fn default_theme() -> Value {
    json!({
        "palette": "rose_gold",
        "particles": "floating_hearts",
        "font_family": "serif",
    })
}

fn default_content() -> Value {
    json!({
        "question": "Will you be my Valentine?",
        "message": "Every moment with you feels like magic...",
        "yes_text": "YES! A thousand times YES",
        "no_button_behavior": "dodge",
    })
}

fn is_empty_object(value: &Value) -> bool {
    value.as_object().map(|o| o.is_empty()).unwrap_or(true)
}

fn gen_slug() -> String {
    Uuid::new_v4().simple().to_string()[..16].to_string()
}

// ---------------------------------------------------------------------------
// Auth & security endpoints
// ---------------------------------------------------------------------------

async fn unlock(State(state): State<LoveLabState>, Json(body): Json<UnlockRequest>) -> Response {
    let username = body.username.unwrap_or_else(|| "admin".to_string());
    let user = match state.db.find_user_by_identifier(&username).await {
        Ok(Some(user)) => user,
        _ => {
            return fail(
                StatusCode::UNAUTHORIZED,
                "Invalid administrator credentials",
            )
        }
    };
    let valid = user.is_active
        && user.is_admin()
        && AuthService::verify_password(&body.password, &user.password_hash);
    if !valid {
        return fail(
            StatusCode::UNAUTHORIZED,
            "Thông tin xác thực Quản trị viên không chính xác. Quyền truy cập bị từ chối.",
        );
    }
    let roles = vec![user.role.clone()];
    match state.auth.issue_session_token(
        &user.id,
        Some(user.email.as_str()),
        Some(user.display_name.as_str()),
        &roles,
        &[],
    ) {
        Ok((token, expires_in)) => Json(UnlockResponse {
            authenticated: true,
            message: "Mở khóa Xưởng Tình Yêu thành công. Chào mừng Quản trị viên!".to_string(),
            token: Some(token.clone()),
            access_token: Some(token),
            expires_in: Some(expires_in),
        })
        .into_response(),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "Token issuance failed"),
    }
}

async fn lock() -> Response {
    Json(json!({ "authenticated": false, "message": "Love Lab locked." })).into_response()
}

async fn session(State(state): State<LoveLabState>, headers: HeaderMap) -> Response {
    let authenticated = extract_token(&headers)
        .and_then(|token| state.auth.validate_session_token(token).ok())
        .map(|claims| {
            claims
                .roles
                .iter()
                .any(|role| role == "admin" || role == "owner")
        })
        .unwrap_or(false);
    Json(SessionCheckResponse { authenticated }).into_response()
}

// ---------------------------------------------------------------------------
// Studio endpoints
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ExperienceListQuery {
    #[serde(default = "default_limit")]
    limit: i64,
}

fn default_limit() -> i64 {
    100
}

async fn list_experiences(
    State(state): State<LoveLabState>,
    headers: HeaderMap,
    Query(query): Query<ExperienceListQuery>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    let limit = query.limit.clamp(1, 500);
    match repo::list(state.db.pool(), limit).await {
        Ok(rows) => {
            Json(rows.iter().map(ExperienceSummary::from).collect::<Vec<_>>()).into_response()
        }
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

async fn create_experience(
    State(state): State<LoveLabState>,
    headers: HeaderMap,
    Json(body): Json<ExperienceCreatePayload>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let id = Uuid::new_v4().to_string();
    let slug = gen_slug();
    let theme_config = if is_empty_object(&body.theme_config) {
        default_theme()
    } else {
        body.theme_config
    };
    let content_config = if is_empty_object(&body.content_config) {
        default_content()
    } else {
        body.content_config
    };
    let owner_id = if claims.sub == "admin" {
        None
    } else {
        Some(claims.sub.as_str())
    };
    let input = NewExperience {
        id: &id,
        owner_id,
        type_: &body.type_,
        title: &body.title,
        slug: &slug,
        recipient_name: &body.recipient_name,
        theme_config: &theme_config,
        content_config: &content_config,
    };
    match repo::create(state.db.pool(), &input).await {
        Ok(row) => (StatusCode::CREATED, Json(ExperienceSummary::from(&row))).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

async fn update_experience(
    State(state): State<LoveLabState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<ExperienceUpdatePayload>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    let patch = ExperiencePatch {
        title: body.title,
        recipient_name: body.recipient_name,
        theme_config: body.theme_config,
        content_config: body.content_config,
        status: body.status,
    };
    match repo::update(state.db.pool(), &id, &patch).await {
        Ok(Some(row)) => Json(ExperienceSummary::from(&row)).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "Experience not found"),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

// ---------------------------------------------------------------------------
// Public recipient endpoints
// ---------------------------------------------------------------------------

async fn public_experience(
    State(state): State<LoveLabState>,
    Path(slug): Path<String>,
) -> Response {
    let row = match repo::get_by_slug(state.db.pool(), &slug).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return fail(
                StatusCode::NOT_FOUND,
                "Experience not found or link has expired.",
            )
        }
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db error: {err}"),
            )
        }
    };
    // Count the view (best-effort; response does not expose the count).
    let _ = repo::increment_views(state.db.pool(), &row.id).await;
    Json(PublicExperienceResponse {
        id: row.id,
        type_: row.type_,
        title: row.title,
        slug: row.slug,
        recipient_name: row.recipient_name,
        theme_config: row.theme_config,
        content_config: row.content_config,
        has_passcode: row.recipient_passcode_hash.is_some(),
        accepted_at: row.accepted_at.map(fmt_naive),
    })
    .into_response()
}

async fn public_accept(State(state): State<LoveLabState>, Path(slug): Path<String>) -> Response {
    match repo::accept(state.db.pool(), &slug).await {
        Ok(Some(_)) => {
            Json(json!({ "success": true, "message": "Celebration recorded!" })).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Experience not found"),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn formats_naive_timestamp_like_python_isoformat() {
        let dt = NaiveDate::from_ymd_opt(2026, 1, 2)
            .unwrap()
            .and_hms_opt(3, 4, 5)
            .unwrap();
        assert_eq!(fmt_naive(dt), "2026-01-02T03:04:05");
    }

    #[test]
    fn slug_is_unguessable_and_correct_length() {
        let a = gen_slug();
        let b = gen_slug();
        assert_eq!(a.len(), 16);
        assert_ne!(a, b);
    }

    #[test]
    fn default_configs_are_non_empty() {
        assert!(default_theme().get("palette").is_some());
        assert!(default_content().get("question").is_some());
    }

    #[test]
    fn empty_object_detection() {
        assert!(is_empty_object(&json!({})));
        assert!(!is_empty_object(&json!({ "a": 1 })));
    }
}
