//! Love Lab Studio: admin-gated experience authoring + public recipient views.
//!
//! Mounts at `/api/love-lab/*`:
//! - `POST /api/love-lab/unlock` — admin login (rate-limited, sets isolated `devnexus_love_lab_session` cookie + JSON token)
//! - `POST /api/love-lab/lock`   — clears `devnexus_love_lab_session` cookie
//! - `GET  /api/love-lab/session`— checks Bearer or `devnexus_love_lab_session` (never `devnexus_session`)
//! - `GET/POST /api/love-lab/experiences` — studio list & create (supports `recipient_passcode`)
//! - `GET/PUT/DELETE /api/love-lab/experiences/{id}` — studio detail, update, creator/admin delete
//! - `GET  /api/love-lab/public/{slug}` — recipient view (redacts `content_config` when passcode-locked & unverified)
//! - `POST /api/love-lab/public/{slug}/verify` — verifies recipient passcode & sets signed passcode cookie
//! - `POST /api/love-lab/public/{slug}/accept` — record acceptance

pub mod repo;

use axum::{
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine;
use chrono::{NaiveDateTime, Utc};
use core_auth::{hash_password, hash_token_sha256, AuthService, LoginRateLimiter, SessionClaims};
use core_common::{constant_time_eq, extract_client_ip, is_trusted_proxy, EnvConfig};
use core_db::DbPool;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use uuid::Uuid;

use repo::{ExperiencePatch, ExperienceRow, LoveLabStore, OwnedNewExperience};

type HmacSha256 = Hmac<Sha256>;

const LOCKED_MESSAGE: &str = "Love Lab is locked. Please unlock with password first.";
const ADMIN_DENIED: &str = "Admin access required";
pub const LOVE_LAB_SESSION_COOKIE: &str = "devnexus_love_lab_session";
const LOVE_LAB_COOKIE_PATH: &str = "/api/love-lab";
pub const PASSCODE_COOKIE_NAME: &str = "devnexus_love_lab_passcode";
pub const PASSCODE_HEADER_NAME: &str = "x-love-lab-passcode-token";
const PASSCODE_TOKEN_TTL_SECS: i64 = 24 * 3600;

fn derive_passcode_secret(raw: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(b"love-lab-passcode-v1:");
    hasher.update(raw.as_bytes());
    hasher.finalize().to_vec()
}

/// Shared Love Lab state.
#[derive(Clone)]
pub struct LoveLabState {
    pub db: Arc<DbPool>,
    pub auth: Arc<AuthService>,
    store: Arc<dyn LoveLabStore>,
    pub unlock_limiter: Arc<LoginRateLimiter>,
    pub verify_limiter: Arc<LoginRateLimiter>,
    pub trusted_proxies: Vec<String>,
    pub secure_cookies: bool,
    passcode_secret: Arc<Vec<u8>>,
}

impl LoveLabState {
    pub fn new(db: Arc<DbPool>, auth: Arc<AuthService>) -> Self {
        let cfg = EnvConfig::from_env();
        let passcode_raw = std::env::var("LOVE_LAB_PASSCODE_SECRET")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cfg.jwt_secret.clone());
        let store: Arc<dyn LoveLabStore> = db.clone();
        Self {
            db,
            auth,
            store,
            unlock_limiter: Arc::new(LoginRateLimiter::default()),
            verify_limiter: Arc::new(LoginRateLimiter::default()),
            trusted_proxies: cfg.trusted_proxies.clone(),
            secure_cookies: cfg.is_production(),
            passcode_secret: Arc::new(derive_passcode_secret(&passcode_raw)),
        }
    }

    pub fn with_secure_cookies(mut self, secure: bool) -> Self {
        self.secure_cookies = secure;
        self
    }

    pub fn with_trusted_proxies(mut self, trusted_proxies: Vec<String>) -> Self {
        self.trusted_proxies = trusted_proxies;
        self
    }

    pub fn with_unlock_limiter(mut self, limiter: Arc<LoginRateLimiter>) -> Self {
        self.unlock_limiter = limiter;
        self
    }

    pub fn with_verify_limiter(mut self, limiter: Arc<LoginRateLimiter>) -> Self {
        self.verify_limiter = limiter;
        self
    }

    pub fn with_passcode_secret(mut self, secret: impl Into<Vec<u8>>) -> Self {
        self.passcode_secret = Arc::new(secret.into());
        self
    }

    pub fn with_store(
        db: Arc<DbPool>,
        auth: Arc<AuthService>,
        store: Arc<dyn LoveLabStore>,
    ) -> Self {
        let mut state = Self::new(db, auth);
        state.store = store;
        state
    }
}

/// Optional TCP peer IP extractor that never fails inside `Router::oneshot` tests.
struct OptionalPeerIp(Option<String>);

#[axum::async_trait]
impl<S: Send + Sync> axum::extract::FromRequestParts<S> for OptionalPeerIp {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip().to_string());
        Ok(Self(ip))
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
        .route(
            "/api/love-lab/experiences/:id",
            get(get_experience)
                .put(update_experience)
                .delete(delete_experience),
        )
        .route("/api/love-lab/public/:slug", get(public_experience))
        .route("/api/love-lab/public/:slug/verify", post(public_verify))
        .route("/api/love-lab/public/:slug/accept", post(public_accept))
        .with_state(state)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": message.into() }))).into_response()
}

fn rate_limited_response(retry_after: u64, message: &str) -> Response {
    let mut resp = fail(StatusCode::TOO_MANY_REQUESTS, message);
    if let Ok(val) = HeaderValue::from_str(&retry_after.to_string()) {
        resp.headers_mut().insert(header::RETRY_AFTER, val);
    }
    resp
}

fn fmt_naive(dt: NaiveDateTime) -> String {
    dt.format("%Y-%m-%dT%H:%M:%S%.f").to_string()
}

fn is_admin_role(role: &str) -> bool {
    matches!(
        role.to_ascii_lowercase().as_str(),
        "admin" | "owner" | "super_admin"
    )
}

fn client_ip(state: &LoveLabState, headers: &HeaderMap, peer_ip: Option<&str>) -> String {
    let xff = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
    let xri = headers.get("x-real-ip").and_then(|v| v.to_str().ok());
    extract_client_ip(xff, xri, peer_ip, &state.trusted_proxies)
}

fn use_secure_cookie(state: &LoveLabState, headers: &HeaderMap, peer_ip: Option<&str>) -> bool {
    if state.secure_cookies {
        return true;
    }
    let from_trusted_proxy = match peer_ip {
        Some(ip) => is_trusted_proxy(ip, &state.trusted_proxies),
        None => !state.trusted_proxies.is_empty(),
    };
    if !from_trusted_proxy {
        return false;
    }
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|proto| {
            proto
                .split(',')
                .next()
                .map(str::trim)
                .is_some_and(|p| p.eq_ignore_ascii_case("https"))
        })
}

fn attach_cookie(resp: &mut Response, cookie_value: &str) {
    if let Ok(header_val) = HeaderValue::from_str(cookie_value) {
        resp.headers_mut().append(header::SET_COOKIE, header_val);
    }
}

fn build_love_lab_session_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    if secure {
        format!(
            "{LOVE_LAB_SESSION_COOKIE}={token}; HttpOnly; Secure; SameSite=None; Path={LOVE_LAB_COOKIE_PATH}; Max-Age={max_age_secs}"
        )
    } else {
        format!(
            "{LOVE_LAB_SESSION_COOKIE}={token}; HttpOnly; SameSite=Lax; Path={LOVE_LAB_COOKIE_PATH}; Max-Age={max_age_secs}"
        )
    }
}

fn build_clear_love_lab_session_cookie(secure: bool) -> String {
    if secure {
        format!(
            "{LOVE_LAB_SESSION_COOKIE}=; Max-Age=0; Path={LOVE_LAB_COOKIE_PATH}; HttpOnly; Secure; SameSite=None"
        )
    } else {
        format!(
            "{LOVE_LAB_SESSION_COOKIE}=; Max-Age=0; Path={LOVE_LAB_COOKIE_PATH}; HttpOnly; SameSite=Lax"
        )
    }
}

fn build_passcode_cookie(slug: &str, token: &str, max_age_secs: i64, secure: bool) -> String {
    let path = format!("{LOVE_LAB_COOKIE_PATH}/public/{slug}");
    if secure {
        format!(
            "{PASSCODE_COOKIE_NAME}={token}; HttpOnly; Secure; SameSite=None; Path={path}; Max-Age={max_age_secs}"
        )
    } else {
        format!(
            "{PASSCODE_COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path={path}; Max-Age={max_age_secs}"
        )
    }
}

/// Extract the Love Lab session token from `Authorization: Bearer <token>` or
/// ONLY the isolated `devnexus_love_lab_session` cookie (never `devnexus_session`).
fn extract_token(headers: &HeaderMap) -> Option<&str> {
    if let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some((scheme, token)) = value.split_once(' ') {
            if scheme.eq_ignore_ascii_case("bearer") {
                let trimmed = token.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }
    if let Some(cookie) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie.split(';') {
            if let Some((name, raw_val)) = part.trim().split_once('=') {
                if name.trim() == LOVE_LAB_SESSION_COOKIE {
                    let val = raw_val.trim().trim_matches('"');
                    if !val.is_empty() {
                        return Some(val);
                    }
                }
            }
        }
    }
    None
}

#[allow(clippy::result_large_err)]
fn require_authenticated(
    state: &LoveLabState,
    headers: &HeaderMap,
) -> Result<SessionClaims, Response> {
    let token =
        extract_token(headers).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, LOCKED_MESSAGE))?;
    state
        .auth
        .validate_session_token(token)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, LOCKED_MESSAGE))
}

/// Validate the session and require an admin/owner/super_admin role.
#[allow(clippy::result_large_err)]
fn require_admin(state: &LoveLabState, headers: &HeaderMap) -> Result<SessionClaims, Response> {
    let claims = require_authenticated(state, headers)?;
    if !claims.roles.iter().any(|role| is_admin_role(role)) {
        return Err(fail(StatusCode::FORBIDDEN, ADMIN_DENIED));
    }
    Ok(claims)
}

// ---------------------------------------------------------------------------
// Signed recipient passcode tokens
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct PasscodeTokenClaims {
    slug: String,
    pw_tag: String,
    exp: i64,
}

fn passcode_hash_tag(hash: &str) -> String {
    hash_token_sha256(hash)[..32].to_string()
}

fn sign_passcode_token(state: &LoveLabState, slug: &str, passcode_hash: &str) -> Option<String> {
    let claims = PasscodeTokenClaims {
        slug: slug.to_string(),
        pw_tag: passcode_hash_tag(passcode_hash),
        exp: Utc::now().timestamp() + PASSCODE_TOKEN_TTL_SECS,
    };
    let payload_bytes = serde_json::to_vec(&claims).ok()?;
    let body = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload_bytes);
    let mut mac = HmacSha256::new_from_slice(&state.passcode_secret).ok()?;
    mac.update(body.as_bytes());
    let sig = mac.finalize().into_bytes();
    let sig_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sig);
    Some(format!("{body}.{sig_b64}"))
}

fn verify_passcode_token(
    state: &LoveLabState,
    token: &str,
    expected_slug: &str,
    expected_hash: &str,
) -> bool {
    let Some((body, sig_b64)) = token.split_once('.') else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(&state.passcode_secret) else {
        return false;
    };
    mac.update(body.as_bytes());
    let expected_sig = mac.finalize().into_bytes();
    let Ok(provided_sig) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(sig_b64) else {
        return false;
    };
    if !constant_time_eq(expected_sig.as_slice(), provided_sig.as_slice()) {
        return false;
    }
    let Ok(payload_bytes) = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(body) else {
        return false;
    };
    let Ok(claims) = serde_json::from_slice::<PasscodeTokenClaims>(&payload_bytes) else {
        return false;
    };
    if claims.exp <= Utc::now().timestamp() {
        return false;
    }
    if claims.slug != expected_slug {
        return false;
    }
    let expected_tag = passcode_hash_tag(expected_hash);
    constant_time_eq(claims.pw_tag.as_bytes(), expected_tag.as_bytes())
}

fn has_valid_passcode_token(
    state: &LoveLabState,
    headers: &HeaderMap,
    slug: &str,
    passcode_hash: &str,
) -> bool {
    if let Some(header_tok) = headers
        .get(PASSCODE_HEADER_NAME)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if verify_passcode_token(state, header_tok, slug, passcode_hash) {
            return true;
        }
    }

    if let Some(cookie) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie.split(';') {
            if let Some((name, raw_val)) = part.trim().split_once('=') {
                if name.trim() == PASSCODE_COOKIE_NAME {
                    let val = raw_val.trim().trim_matches('"');
                    if !val.is_empty() && verify_passcode_token(state, val, slug, passcode_hash) {
                        return true;
                    }
                }
            }
        }
    }
    false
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
struct PasscodeVerifyRequest {
    passcode: String,
}

#[derive(Debug, Default)]
enum PasscodeUpdate {
    #[default]
    Unchanged,
    Clear,
    Set(String),
}

fn deserialize_passcode_update<'de, D>(deserializer: D) -> Result<PasscodeUpdate, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<String>::deserialize(deserializer)?;
    Ok(match opt {
        None => PasscodeUpdate::Clear,
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                PasscodeUpdate::Clear
            } else {
                PasscodeUpdate::Set(trimmed.to_string())
            }
        }
    })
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
    #[serde(default)]
    recipient_passcode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ExperienceUpdatePayload {
    title: Option<String>,
    recipient_name: Option<String>,
    theme_config: Option<Value>,
    content_config: Option<Value>,
    status: Option<String>,
    #[serde(default, deserialize_with = "deserialize_passcode_update")]
    recipient_passcode: PasscodeUpdate,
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
    has_passcode: bool,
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
            has_passcode: row.recipient_passcode_hash.is_some(),
            view_count: row.view_count,
            accepted_at: row.accepted_at.map(fmt_naive),
            created_at: fmt_naive(row.created_at),
            updated_at: fmt_naive(row.updated_at),
        }
    }
}

#[derive(Serialize)]
struct ExperienceDetailResponse {
    id: String,
    #[serde(rename = "type")]
    type_: String,
    title: String,
    slug: String,
    recipient_name: String,
    status: String,
    theme_config: Value,
    content_config: Value,
    has_passcode: bool,
    view_count: i32,
    accepted_at: Option<String>,
    created_at: String,
    updated_at: String,
}

impl From<&ExperienceRow> for ExperienceDetailResponse {
    fn from(row: &ExperienceRow) -> Self {
        Self {
            id: row.id.clone(),
            type_: row.type_.clone(),
            title: row.title.clone(),
            slug: row.slug.clone(),
            recipient_name: row.recipient_name.clone(),
            status: row.status.clone(),
            theme_config: row.theme_config.clone(),
            content_config: row.content_config.clone(),
            has_passcode: row.recipient_passcode_hash.is_some(),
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

async fn unlock(
    State(state): State<LoveLabState>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
    Json(body): Json<UnlockRequest>,
) -> Response {
    let ip = client_ip(&state, &headers, peer_ip.as_deref());
    let rate_key = format!("unlock:{ip}");
    if let Some(retry_after) = state.unlock_limiter.check(&rate_key) {
        return rate_limited_response(
            retry_after,
            "Too many unlock attempts. Please try again later.",
        );
    }

    let username = body
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("admin");

    let user = match state.store.find_user_by_identifier(username).await {
        Ok(Some(user)) => user,
        Ok(None) => {
            state.unlock_limiter.record_failure(&rate_key);
            return fail(
                StatusCode::UNAUTHORIZED,
                "Invalid administrator credentials",
            );
        }
        Err(err) => {
            tracing::error!("Love Lab unlock user lookup failed: {err}");
            return fail(
                StatusCode::SERVICE_UNAVAILABLE,
                "Authentication service temporarily unavailable",
            );
        }
    };

    let valid = user.is_active
        && is_admin_role(&user.role)
        && AuthService::verify_password(&body.password, &user.password_hash);
    if !valid {
        state.unlock_limiter.record_failure(&rate_key);
        return fail(
            StatusCode::UNAUTHORIZED,
            "Thông tin xác thực Quản trị viên không chính xác. Quyền truy cập bị từ chối.",
        );
    }

    state.unlock_limiter.reset(&rate_key);
    let roles = vec![user.role.clone()];
    let (token, expires_in) = match state.auth.issue_session_token(
        &user.id,
        Some(user.email.as_str()),
        Some(user.display_name.as_str()),
        &roles,
        &[],
    ) {
        Ok(pair) => pair,
        Err(_) => return fail(StatusCode::INTERNAL_SERVER_ERROR, "Token issuance failed"),
    };

    let secure = use_secure_cookie(&state, &headers, peer_ip.as_deref());
    let cookie = build_love_lab_session_cookie(&token, expires_in, secure);
    let mut resp = Json(UnlockResponse {
        authenticated: true,
        message: "Mở khóa Xưởng Tình Yêu thành công. Chào mừng Quản trị viên!".to_string(),
        token: Some(token.clone()),
        access_token: Some(token),
        expires_in: Some(expires_in),
    })
    .into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn lock(
    State(state): State<LoveLabState>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
) -> Response {
    let secure = use_secure_cookie(&state, &headers, peer_ip.as_deref());
    let cookie = build_clear_love_lab_session_cookie(secure);
    let mut resp =
        Json(json!({ "authenticated": false, "message": "Love Lab locked." })).into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn session(State(state): State<LoveLabState>, headers: HeaderMap) -> Response {
    let authenticated = extract_token(&headers)
        .and_then(|token| state.auth.validate_session_token(token).ok())
        .map(|claims| claims.roles.iter().any(|role| is_admin_role(role)))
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
    match state.store.list_experiences(limit).await {
        Ok(rows) => {
            Json(rows.iter().map(ExperienceSummary::from).collect::<Vec<_>>()).into_response()
        }
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

async fn get_experience(
    State(state): State<LoveLabState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    match state.store.get_experience_by_id(&id).await {
        Ok(Some(row)) => Json(ExperienceDetailResponse::from(&row)).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "Experience not found"),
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
        Some(claims.sub)
    };
    let recipient_passcode_hash = body
        .recipient_passcode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(hash_password);

    let input = OwnedNewExperience {
        id,
        owner_id,
        type_: body.type_,
        title: body.title,
        slug,
        recipient_name: body.recipient_name,
        theme_config,
        content_config,
        recipient_passcode_hash,
    };
    match state.store.create_experience(&input).await {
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
    let recipient_passcode_hash = match body.recipient_passcode {
        PasscodeUpdate::Unchanged => None,
        PasscodeUpdate::Clear => Some(None),
        PasscodeUpdate::Set(raw) => Some(Some(hash_password(&raw))),
    };
    let patch = ExperiencePatch {
        title: body.title,
        recipient_name: body.recipient_name,
        theme_config: body.theme_config,
        content_config: body.content_config,
        status: body.status,
        recipient_passcode_hash,
    };
    match state.store.update_experience(&id, &patch).await {
        Ok(Some(row)) => Json(ExperienceSummary::from(&row)).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "Experience not found"),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

async fn delete_experience(
    State(state): State<LoveLabState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let claims = match require_authenticated(&state, &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    let is_admin = claims.roles.iter().any(|role| is_admin_role(role));

    let row = match state.store.get_experience_by_id(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return if is_admin {
                fail(StatusCode::NOT_FOUND, "Experience not found")
            } else {
                fail(StatusCode::FORBIDDEN, ADMIN_DENIED)
            };
        }
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db error: {err}"),
            )
        }
    };

    let is_creator = row.owner_id.as_deref() == Some(claims.sub.as_str());
    if !is_admin && !is_creator {
        return fail(StatusCode::FORBIDDEN, ADMIN_DENIED);
    }

    match state.store.delete_experience(&id).await {
        Ok(true) => Json(json!({ "success": true })).into_response(),
        Ok(false) => fail(StatusCode::NOT_FOUND, "Experience not found"),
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
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> Response {
    let row = match state.store.get_experience_by_slug(&slug).await {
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
    let _ = state.store.increment_views(&row.id).await;

    let has_passcode = row.recipient_passcode_hash.is_some();
    let unlocked = match row.recipient_passcode_hash.as_deref() {
        None => true,
        Some(hash) => has_valid_passcode_token(&state, &headers, &row.slug, hash),
    };
    let content_config = if unlocked {
        row.content_config
    } else {
        json!({})
    };

    Json(PublicExperienceResponse {
        id: row.id,
        type_: row.type_,
        title: row.title,
        slug: row.slug,
        recipient_name: row.recipient_name,
        theme_config: row.theme_config,
        content_config,
        has_passcode,
        accepted_at: row.accepted_at.map(fmt_naive),
    })
    .into_response()
}

async fn public_verify(
    State(state): State<LoveLabState>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(body): Json<PasscodeVerifyRequest>,
) -> Response {
    let ip = client_ip(&state, &headers, peer_ip.as_deref());
    let rate_key = format!("verify:{slug}:{ip}");
    if let Some(retry_after) = state.verify_limiter.check(&rate_key) {
        return rate_limited_response(
            retry_after,
            "Too many passcode attempts. Please try again later.",
        );
    }

    let row = match state.store.get_experience_by_slug(&slug).await {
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

    let Some(ref passcode_hash) = row.recipient_passcode_hash else {
        return Json(json!({
            "verified": true,
            "success": true,
            "slug": row.slug,
            "content_config": row.content_config,
        }))
        .into_response();
    };

    let candidate = body.passcode.trim();
    if candidate.is_empty() || !AuthService::verify_password(candidate, passcode_hash) {
        state.verify_limiter.record_failure(&rate_key);
        return fail(StatusCode::UNAUTHORIZED, "Invalid passcode");
    }

    state.verify_limiter.reset(&rate_key);
    let Some(token) = sign_passcode_token(&state, &row.slug, passcode_hash) else {
        return fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Passcode token signing failed",
        );
    };

    let secure = use_secure_cookie(&state, &headers, peer_ip.as_deref());
    let cookie = build_passcode_cookie(&row.slug, &token, PASSCODE_TOKEN_TTL_SECS, secure);
    let mut resp = Json(json!({
        "verified": true,
        "success": true,
        "slug": row.slug,
        "content_config": row.content_config,
        "passcode_token": token,
    }))
    .into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn public_accept(State(state): State<LoveLabState>, Path(slug): Path<String>) -> Response {
    match state.store.accept(&slug).await {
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
    use axum::{body::Body, http::Request};
    use chrono::{NaiveDate, Utc};
    use core_db::{DbError, User};
    use std::collections::HashMap;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;
    use std::time::Duration;
    use tower::ServiceExt;

    #[derive(Default)]
    struct InMemoryLoveLabStore {
        users: Mutex<HashMap<String, User>>,
        experiences: Mutex<Vec<ExperienceRow>>,
    }

    impl InMemoryLoveLabStore {
        fn seed_user(&self, id: &str, username: &str, password: &str, role: &str) {
            let now = Utc::now();
            self.users.lock().unwrap().insert(
                id.to_string(),
                User {
                    id: id.to_string(),
                    username: username.to_string(),
                    email: format!("{username}@example.com"),
                    display_name: username.to_string(),
                    password_hash: hash_password(password),
                    role: role.to_string(),
                    permissions_json: json!([]),
                    is_active: true,
                    starter_claimed: false,
                    password_must_change: false,
                    last_login_at: None,
                    created_at: now,
                    updated_at: now,
                },
            );
        }
    }

    #[async_trait::async_trait]
    impl LoveLabStore for InMemoryLoveLabStore {
        async fn find_user_by_identifier(&self, identifier: &str) -> Result<Option<User>, DbError> {
            let norm = identifier.trim().to_ascii_lowercase();
            Ok(self
                .users
                .lock()
                .unwrap()
                .values()
                .find(|u| {
                    u.username.eq_ignore_ascii_case(&norm) || u.email.eq_ignore_ascii_case(&norm)
                })
                .cloned())
        }

        async fn list_experiences(&self, limit: i64) -> Result<Vec<ExperienceRow>, sqlx::Error> {
            let guard = self.experiences.lock().unwrap();
            Ok(guard
                .iter()
                .rev()
                .take(limit.max(0) as usize)
                .cloned()
                .collect())
        }

        async fn get_experience_by_id(
            &self,
            id: &str,
        ) -> Result<Option<ExperienceRow>, sqlx::Error> {
            Ok(self
                .experiences
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.id == id)
                .cloned())
        }

        async fn create_experience(
            &self,
            input: &OwnedNewExperience,
        ) -> Result<ExperienceRow, sqlx::Error> {
            let now = Utc::now().naive_utc();
            let row = ExperienceRow {
                id: input.id.clone(),
                owner_id: input.owner_id.clone(),
                type_: input.type_.clone(),
                title: input.title.clone(),
                slug: input.slug.clone(),
                recipient_name: input.recipient_name.clone(),
                status: "draft".to_string(),
                theme_config: input.theme_config.clone(),
                content_config: input.content_config.clone(),
                recipient_passcode_hash: input.recipient_passcode_hash.clone(),
                view_count: 0,
                accepted_at: None,
                created_at: now,
                updated_at: now,
            };
            self.experiences.lock().unwrap().push(row.clone());
            Ok(row)
        }

        async fn update_experience(
            &self,
            id: &str,
            patch: &ExperiencePatch,
        ) -> Result<Option<ExperienceRow>, sqlx::Error> {
            let mut guard = self.experiences.lock().unwrap();
            let Some(row) = guard.iter_mut().find(|e| e.id == id) else {
                return Ok(None);
            };
            if let Some(ref title) = patch.title {
                row.title = title.clone();
            }
            if let Some(ref rn) = patch.recipient_name {
                row.recipient_name = rn.clone();
            }
            if let Some(ref tc) = patch.theme_config {
                row.theme_config = tc.clone();
            }
            if let Some(ref cc) = patch.content_config {
                row.content_config = cc.clone();
            }
            if let Some(ref status) = patch.status {
                row.status = status.clone();
            }
            if let Some(ref next_hash) = patch.recipient_passcode_hash {
                row.recipient_passcode_hash = next_hash.clone();
            }
            row.updated_at = Utc::now().naive_utc();
            Ok(Some(row.clone()))
        }

        async fn delete_experience(&self, id: &str) -> Result<bool, sqlx::Error> {
            let mut guard = self.experiences.lock().unwrap();
            let before = guard.len();
            guard.retain(|e| e.id != id);
            Ok(guard.len() < before)
        }

        async fn get_experience_by_slug(
            &self,
            slug: &str,
        ) -> Result<Option<ExperienceRow>, sqlx::Error> {
            Ok(self
                .experiences
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.slug == slug)
                .cloned())
        }

        async fn increment_views(&self, id: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
            let mut guard = self.experiences.lock().unwrap();
            let Some(row) = guard.iter_mut().find(|e| e.id == id) else {
                return Ok(None);
            };
            row.view_count += 1;
            Ok(Some(row.clone()))
        }

        async fn accept(&self, slug: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
            let mut guard = self.experiences.lock().unwrap();
            let Some(row) = guard.iter_mut().find(|e| e.slug == slug) else {
                return Ok(None);
            };
            if row.accepted_at.is_none() {
                row.accepted_at = Some(Utc::now().naive_utc());
            }
            Ok(Some(row.clone()))
        }
    }

    fn lazy_db() -> Arc<DbPool> {
        Arc::new(DbPool::from_url("postgresql://user:pass@127.0.0.1:1/devnexus").unwrap())
    }

    fn test_auth() -> Arc<AuthService> {
        Arc::new(AuthService::new(
            b"test-jwt-secret-min-32-bytes!!",
            b"test-ticket-secret-32-bytes!!",
        ))
    }

    fn test_state(
        store: Arc<InMemoryLoveLabStore>,
        auth: Arc<AuthService>,
        max_unlock_failures: usize,
        secure_cookies: bool,
    ) -> LoveLabState {
        LoveLabState::with_store(lazy_db(), auth, store)
            .with_unlock_limiter(Arc::new(LoginRateLimiter::new(
                max_unlock_failures,
                Duration::from_secs(300),
            )))
            .with_verify_limiter(Arc::new(LoginRateLimiter::new(5, Duration::from_secs(300))))
            .with_trusted_proxies(vec![])
            .with_secure_cookies(secure_cookies)
            .with_passcode_secret(b"love-lab-test-passcode-secret-32".to_vec())
    }

    async fn send_req(
        app: &Router,
        method: &str,
        uri: &str,
        headers: &[(&str, &str)],
        peer_ip: Option<IpAddr>,
        body: Option<&str>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        let mut req = if let Some(b) = body {
            builder
                .header("content-type", "application/json")
                .body(Body::from(b.to_string()))
                .unwrap()
        } else {
            builder.body(Body::empty()).unwrap()
        };
        if let Some(ip) = peer_ip {
            req.extensions_mut()
                .insert(ConnectInfo(SocketAddr::new(ip, 12345)));
        }
        let resp = app.clone().oneshot(req).await.expect("router responds");
        let status = resp.status();
        let resp_headers = resp.headers().clone();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, resp_headers, json)
    }

    fn set_cookie_headers(headers: &HeaderMap) -> Vec<String> {
        headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok().map(str::to_string))
            .collect()
    }

    fn cookie_pair_from_set_cookie(set_cookie: &str) -> String {
        set_cookie.split(';').next().unwrap().trim().to_string()
    }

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

    #[tokio::test]
    async fn unlock_sets_isolated_cookie_and_lock_clears_it() {
        let store = Arc::new(InMemoryLoveLabStore::default());
        store.seed_user("u-admin", "admin", "secret-pass-123", "admin");
        let auth = test_auth();

        // Dev HTTP cookie flags
        let app_dev = router(test_state(store.clone(), auth.clone(), 10, false));
        let (status, headers, body) = send_req(
            &app_dev,
            "POST",
            "/api/love-lab/unlock",
            &[],
            None,
            Some(r#"{"username":"admin","password":"secret-pass-123"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "unlock: {body}");
        assert_eq!(body["authenticated"], true);
        let token = body["token"].as_str().unwrap().to_string();
        assert_eq!(body["access_token"].as_str().unwrap(), token);

        let cookies = set_cookie_headers(&headers);
        assert_eq!(cookies.len(), 1);
        let set_cookie = &cookies[0];
        assert!(set_cookie.starts_with("devnexus_love_lab_session="));
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        assert!(set_cookie.contains("Path=/api/love-lab"));
        assert!(!set_cookie.contains("Secure"));
        assert!(!set_cookie.contains("devnexus_session="));

        // Session accepts devnexus_love_lab_session cookie
        let ll_cookie = cookie_pair_from_set_cookie(set_cookie);
        let (status, _, sess_body) = send_req(
            &app_dev,
            "GET",
            "/api/love-lab/session",
            &[("cookie", &ll_cookie)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(sess_body["authenticated"], true);

        // Session MUST ignore devnexus_session cookie!
        let main_cookie = format!("devnexus_session={token}");
        let (status, _, sess_ignored) = send_req(
            &app_dev,
            "GET",
            "/api/love-lab/session",
            &[("cookie", &main_cookie)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(sess_ignored["authenticated"], false);

        // Session also accepts explicit Authorization: Bearer
        let bearer = format!("Bearer {token}");
        let (status, _, sess_bearer) = send_req(
            &app_dev,
            "GET",
            "/api/love-lab/session",
            &[("authorization", &bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(sess_bearer["authenticated"], true);

        // Lock clears devnexus_love_lab_session cookie
        let (status, lock_headers, lock_body) =
            send_req(&app_dev, "POST", "/api/love-lab/lock", &[], None, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(lock_body["authenticated"], false);
        let lock_cookies = set_cookie_headers(&lock_headers);
        assert_eq!(lock_cookies.len(), 1);
        assert!(lock_cookies[0].contains("devnexus_love_lab_session=;"));
        assert!(lock_cookies[0].contains("Max-Age=0"));
        assert!(lock_cookies[0].contains("Path=/api/love-lab"));
        assert!(lock_cookies[0].contains("HttpOnly"));

        // Production cookie flags include Secure; SameSite=None
        let app_prod = router(test_state(store, auth, 10, true));
        let (status, prod_headers, _) = send_req(
            &app_prod,
            "POST",
            "/api/love-lab/unlock",
            &[],
            None,
            Some(r#"{"username":"admin","password":"secret-pass-123"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let prod_cookie = &set_cookie_headers(&prod_headers)[0];
        assert!(prod_cookie.contains("HttpOnly"));
        assert!(prod_cookie.contains("Secure"));
        assert!(prod_cookie.contains("SameSite=None"));
        assert!(prod_cookie.contains("Path=/api/love-lab"));
    }

    #[tokio::test]
    async fn unlock_rate_limits_and_ignores_spoofed_xff() {
        let store = Arc::new(InMemoryLoveLabStore::default());
        store.seed_user("u-admin", "admin", "secret-pass-123", "admin");
        let auth = test_auth();
        let app = router(test_state(store, auth, 3, false));

        let attacker_ip = IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10));
        let other_ip = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 20));

        // 3 failed attempts, rotating spoofed X-Forwarded-For headers must still hit the same IP bucket
        for i in 0..3 {
            let spoofed = format!("10.0.0.{i}");
            let (status, _, _) = send_req(
                &app,
                "POST",
                "/api/love-lab/unlock",
                &[("x-forwarded-for", &spoofed)],
                Some(attacker_ip),
                Some(r#"{"username":"admin","password":"wrong-password"}"#),
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }

        // 4th attempt from attacker IP (even with correct password!) is blocked with 429
        let (status, headers, _) = send_req(
            &app,
            "POST",
            "/api/love-lab/unlock",
            &[("x-forwarded-for", "10.0.0.99")],
            Some(attacker_ip),
            Some(r#"{"username":"admin","password":"secret-pass-123"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert!(headers.get(header::RETRY_AFTER).is_some());

        // Different IP is unaffected and succeeds
        let (status, _, body) = send_req(
            &app,
            "POST",
            "/api/love-lab/unlock",
            &[],
            Some(other_ip),
            Some(r#"{"username":"admin","password":"secret-pass-123"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["authenticated"], true);
    }

    #[tokio::test]
    async fn passcode_gates_public_experience_until_verified() {
        let store = Arc::new(InMemoryLoveLabStore::default());
        let auth = test_auth();
        let app = router(test_state(store, auth.clone(), 10, false));

        let (admin_tok, _) = auth
            .issue_session_token("admin-1", None, Some("Admin"), &["admin".into()], &[])
            .unwrap();
        let bearer = format!("Bearer {admin_tok}");

        // Create a passcode-protected experience
        let (status, _, created) = send_req(
            &app,
            "POST",
            "/api/love-lab/experiences",
            &[("authorization", &bearer)],
            None,
            Some(
                r#"{
                    "type": "confession",
                    "title": "Secret Note",
                    "recipient_name": "Alice",
                    "theme_config": {"palette": "midnight"},
                    "content_config": {"question": "Say yes?", "message": "Top secret confession!"},
                    "recipient_passcode": "rose-2026"
                }"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "create: {created}");
        assert_eq!(created["has_passcode"], true);
        let exp_id = created["id"].as_str().unwrap().to_string();
        let slug = created["slug"].as_str().unwrap().to_string();

        // Public GET before verify MUST redact content_config
        let (status, _, pub_locked) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/public/{slug}"),
            &[],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(pub_locked["has_passcode"], true);
        assert_eq!(pub_locked["content_config"], json!({}));
        assert_eq!(pub_locked["theme_config"]["palette"], "midnight");

        // Wrong passcode -> 401 and no content_config or cookie
        let (status, wrong_headers, wrong_body) = send_req(
            &app,
            "POST",
            &format!("/api/love-lab/public/{slug}/verify"),
            &[],
            None,
            Some(r#"{"passcode":"wrong-guess"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(wrong_body.get("content_config").is_none());
        assert!(set_cookie_headers(&wrong_headers).is_empty());

        // Correct passcode -> 200 with content_config + signed passcode cookie
        let (status, ok_headers, ok_body) = send_req(
            &app,
            "POST",
            &format!("/api/love-lab/public/{slug}/verify"),
            &[],
            None,
            Some(r#"{"passcode":"rose-2026"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "verify: {ok_body}");
        assert_eq!(ok_body["verified"], true);
        assert_eq!(
            ok_body["content_config"]["message"],
            "Top secret confession!"
        );
        let verify_cookies = set_cookie_headers(&ok_headers);
        assert_eq!(verify_cookies.len(), 1);
        assert!(verify_cookies[0].starts_with("devnexus_love_lab_passcode="));
        assert!(verify_cookies[0].contains(&format!("Path=/api/love-lab/public/{slug}")));

        // Subsequent public GET with signed cookie reveals content_config
        let passcode_cookie = cookie_pair_from_set_cookie(&verify_cookies[0]);
        let (status, _, pub_unlocked) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/public/{slug}"),
            &[("cookie", &passcode_cookie)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            pub_unlocked["content_config"]["message"],
            "Top secret confession!"
        );

        // Changing passcode via PUT invalidates old passcode cookie!
        let (status, _, _) = send_req(
            &app,
            "PUT",
            &format!("/api/love-lab/experiences/{exp_id}"),
            &[("authorization", &bearer)],
            None,
            Some(r#"{"recipient_passcode":"new-code-99"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let (status, _, pub_relocked) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/public/{slug}"),
            &[("cookie", &passcode_cookie)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(pub_relocked["content_config"], json!({}));

        // Clearing passcode via PUT (`""` or `null`) unlocks public view
        let (status, _, cleared) = send_req(
            &app,
            "PUT",
            &format!("/api/love-lab/experiences/{exp_id}"),
            &[("authorization", &bearer)],
            None,
            Some(r#"{"recipient_passcode":null}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(cleared["has_passcode"], false);

        let (status, _, pub_open) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/public/{slug}"),
            &[],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(pub_open["has_passcode"], false);
        assert_eq!(
            pub_open["content_config"]["message"],
            "Top secret confession!"
        );
    }

    #[tokio::test]
    async fn get_and_delete_experience_enforce_admin_and_creator_guards() {
        let store = Arc::new(InMemoryLoveLabStore::default());
        let auth = test_auth();
        let app = router(test_state(store.clone(), auth.clone(), 10, false));

        let (creator_admin_tok, _) = auth
            .issue_session_token("creator-1", None, Some("Creator"), &["admin".into()], &[])
            .unwrap();
        let (other_admin_tok, _) = auth
            .issue_session_token("admin-2", None, Some("Admin2"), &["owner".into()], &[])
            .unwrap();
        let (member_tok, _) = auth
            .issue_session_token("member-1", None, Some("Member"), &["member".into()], &[])
            .unwrap();
        // Same subject as creator-1, even if role downgraded to member
        let (creator_member_tok, _) = auth
            .issue_session_token("creator-1", None, Some("Creator"), &["member".into()], &[])
            .unwrap();

        let creator_bearer = format!("Bearer {creator_admin_tok}");
        let member_bearer = format!("Bearer {member_tok}");
        let owner_bearer = format!("Bearer {other_admin_tok}");
        let creator_member_bearer = format!("Bearer {creator_member_tok}");

        // Create two experiences owned by creator-1
        let (status, _, exp1) = send_req(
            &app,
            "POST",
            "/api/love-lab/experiences",
            &[("authorization", &creator_bearer)],
            None,
            Some(r#"{"type":"love_page","title":"Page 1","recipient_name":"Bob","recipient_passcode":"1234"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let id1 = exp1["id"].as_str().unwrap().to_string();

        let (status, _, exp2) = send_req(
            &app,
            "POST",
            "/api/love-lab/experiences",
            &[("authorization", &creator_bearer)],
            None,
            Some(r#"{"type":"mystery_gift","title":"Gift 2","recipient_name":"Eve"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let id2 = exp2["id"].as_str().unwrap().to_string();

        // GET /experiences/:id requires admin
        let (status, _, _) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/experiences/{id1}"),
            &[],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _, _) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/experiences/{id1}"),
            &[("authorization", &member_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // GET /experiences/:id returns theme_config, content_config, has_passcode
        let (status, _, detail) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/experiences/{id1}"),
            &[("authorization", &owner_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(detail["id"], id1);
        assert_eq!(detail["has_passcode"], true);
        assert!(detail["theme_config"].get("palette").is_some());
        assert!(detail["content_config"].get("question").is_some());
        assert!(detail.get("recipient_passcode_hash").is_none());

        // GET unknown -> 404
        let (status, _, _) = send_req(
            &app,
            "GET",
            "/api/love-lab/experiences/missing-id",
            &[("authorization", &owner_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // DELETE requires auth (401), rejects non-creator non-admin (403)
        let (status, _, _) = send_req(
            &app,
            "DELETE",
            &format!("/api/love-lab/experiences/{id1}"),
            &[],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _, _) = send_req(
            &app,
            "DELETE",
            &format!("/api/love-lab/experiences/{id1}"),
            &[("authorization", &member_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // Creator can delete id1 -> { "success": true }
        let (status, _, del1) = send_req(
            &app,
            "DELETE",
            &format!("/api/love-lab/experiences/{id1}"),
            &[("authorization", &creator_member_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(del1["success"], true);

        // Another admin/owner can delete id2 -> { "success": true }
        let (status, _, del2) = send_req(
            &app,
            "DELETE",
            &format!("/api/love-lab/experiences/{id2}"),
            &[("authorization", &owner_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(del2["success"], true);

        // Deleting already-deleted id as admin -> 404
        let (status, _, _) = send_req(
            &app,
            "DELETE",
            &format!("/api/love-lab/experiences/{id2}"),
            &[("authorization", &owner_bearer)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn verify_enforces_cross_slug_isolation_and_rate_limit() {
        let store = Arc::new(InMemoryLoveLabStore::default());
        let auth = test_auth();
        let app = router(test_state(store, auth.clone(), 10, false));

        let (admin_tok, _) = auth
            .issue_session_token("admin-1", None, Some("Admin"), &["admin".into()], &[])
            .unwrap();
        let bearer = format!("Bearer {admin_tok}");

        let (_, _, exp_a) = send_req(
            &app,
            "POST",
            "/api/love-lab/experiences",
            &[("authorization", &bearer)],
            None,
            Some(r#"{"title":"A","recipient_name":"Alice","content_config":{"message":"Secret A"},"recipient_passcode":"pass-a"}"#),
        )
        .await;
        let slug_a = exp_a["slug"].as_str().unwrap().to_string();

        let (_, _, exp_b) = send_req(
            &app,
            "POST",
            "/api/love-lab/experiences",
            &[("authorization", &bearer)],
            None,
            Some(r#"{"title":"B","recipient_name":"Bob","content_config":{"message":"Secret B"},"recipient_passcode":"pass-b"}"#),
        )
        .await;
        let slug_b = exp_b["slug"].as_str().unwrap().to_string();

        // Unlock slug A and get its cookie
        let (status, headers_a, _) = send_req(
            &app,
            "POST",
            &format!("/api/love-lab/public/{slug_a}/verify"),
            &[],
            None,
            Some(r#"{"passcode":"pass-a"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let cookie_a = cookie_pair_from_set_cookie(&set_cookie_headers(&headers_a)[0]);

        // Cookie for slug A MUST NOT unlock slug B
        let (status, _, resp_b) = send_req(
            &app,
            "GET",
            &format!("/api/love-lab/public/{slug_b}"),
            &[("cookie", &cookie_a)],
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(resp_b["content_config"], json!({}));

        // 5 failed verify attempts against slug B trigger 429 rate limit
        let client_ip = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 55));
        for _ in 0..5 {
            let (st, _, _) = send_req(
                &app,
                "POST",
                &format!("/api/love-lab/public/{slug_b}/verify"),
                &[],
                Some(client_ip),
                Some(r#"{"passcode":"bad"}"#),
            )
            .await;
            assert_eq!(st, StatusCode::UNAUTHORIZED);
        }
        let (st, hdrs, _) = send_req(
            &app,
            "POST",
            &format!("/api/love-lab/public/{slug_b}/verify"),
            &[],
            Some(client_ip),
            Some(r#"{"passcode":"pass-b"}"#),
        )
        .await;
        assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
        assert!(hdrs.get(header::RETRY_AFTER).is_some());
    }
}
