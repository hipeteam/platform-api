use api_contracts::{AuthLoginResponseDto, CloudSaveResponseDto, ErrorDetailDto, PlayerProfileDto};
use axum::{
    extract::{ConnectInfo, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use core_common::extract_client_ip;
use core_db::{DbError, DbPool, User};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use uuid::Uuid;

use crate::store::AuthStore;
use crate::{hash_password, hash_token_sha256, AuthService, LoginRateLimiter, SessionClaims};

pub const SESSION_COOKIE_NAME: &str = "devnexus_session";
const MAX_CLOUD_SAVE_BYTES: usize = 512 * 1024;
const OTP_TTL_MINUTES: i64 = 10;

#[derive(Clone)]
pub struct AuthRouterState {
    pub auth_service: Arc<AuthService>,
    pub db: Option<Arc<DbPool>>,
    pub(crate) store: Option<Arc<dyn AuthStore>>,
    pub login_limiter: Arc<LoginRateLimiter>,
    pub trusted_proxies: Vec<String>,
    pub secure_cookies: bool,
}

impl AuthRouterState {
    pub fn new(
        auth_service: Arc<AuthService>,
        db: Option<Arc<DbPool>>,
        login_limiter: Arc<LoginRateLimiter>,
        trusted_proxies: Vec<String>,
        secure_cookies: bool,
    ) -> Self {
        let store = db
            .as_ref()
            .map(|pool| Arc::clone(pool) as Arc<dyn AuthStore>);
        Self {
            auth_service,
            db,
            store,
            login_limiter,
            trusted_proxies,
            secure_cookies,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_store(
        auth_service: Arc<AuthService>,
        store: Option<Arc<dyn AuthStore>>,
        login_limiter: Arc<LoginRateLimiter>,
        trusted_proxies: Vec<String>,
        secure_cookies: bool,
    ) -> Self {
        Self {
            auth_service,
            db: None,
            store,
            login_limiter,
            trusted_proxies,
            secure_cookies,
        }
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

/// Extract a session JWT from `Authorization: Bearer <token>` or fall back to
/// the `devnexus_session` cookie.
pub fn extract_session_token(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some((scheme, token)) = auth.split_once(' ') {
            if scheme.eq_ignore_ascii_case("bearer") {
                let trimmed = token.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }

    let cookie_header = headers.get(header::COOKIE).and_then(|v| v.to_str().ok())?;
    for part in cookie_header.split(';') {
        if let Some((name, raw_val)) = part.trim().split_once('=') {
            if name.trim() == SESSION_COOKIE_NAME {
                let val = raw_val.trim().trim_matches('"');
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn build_session_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    if secure {
        format!(
            "{SESSION_COOKIE_NAME}={token}; HttpOnly; Secure; SameSite=None; Path=/; Max-Age={max_age_secs}"
        )
    } else {
        format!(
            "{SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age_secs}"
        )
    }
}

fn build_clear_cookie(secure: bool) -> String {
    if secure {
        format!("{SESSION_COOKIE_NAME}=; HttpOnly; Secure; SameSite=None; Path=/; Max-Age=0")
    } else {
        format!("{SESSION_COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
    }
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(ErrorDetailDto::message(message))).into_response()
}

fn rate_limited_response(retry_after: u64, message: &str) -> Response {
    let mut resp = fail(StatusCode::TOO_MANY_REQUESTS, message);
    if let Ok(val) = HeaderValue::from_str(&retry_after.to_string()) {
        resp.headers_mut().insert(header::RETRY_AFTER, val);
    }
    resp
}

fn client_ip(state: &AuthRouterState, headers: &HeaderMap, peer_ip: Option<&str>) -> String {
    let xff = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
    let xri = headers.get("x-real-ip").and_then(|v| v.to_str().ok());
    extract_client_ip(xff, xri, peer_ip, &state.trusted_proxies)
}

fn attach_cookie(resp: &mut Response, cookie_value: &str) {
    if let Ok(header_val) = HeaderValue::from_str(cookie_value) {
        resp.headers_mut().append(header::SET_COOKIE, header_val);
    }
}

async fn build_player_profile(store: &dyn AuthStore, user: &User) -> PlayerProfileDto {
    let pet_count = store.count_player_creatures(&user.id).await;
    let workspace_id = store.get_default_workspace_id(&user.id).await;
    PlayerProfileDto {
        id: user.id.clone(),
        username: user.username.clone(),
        email: user.email.clone(),
        display_name: user.display_name.clone(),
        role: user.role.clone(),
        is_active: user.is_active,
        starter_claimed: user.starter_claimed,
        must_change_password: user.password_must_change,
        pet_count,
        workspace_id,
        permissions_json: user.permissions_json.clone(),
        created_at: user.created_at.to_rfc3339(),
        last_login_at: user.last_login_at.map(|dt| dt.to_rfc3339()),
    }
}

async fn build_login_dto(
    store: &dyn AuthStore,
    user: &User,
    token: String,
    expires_in: i64,
) -> AuthLoginResponseDto {
    let player = build_player_profile(store, user).await;
    AuthLoginResponseDto {
        token: token.clone(),
        access_token: token,
        token_type: "bearer".to_string(),
        expires_in,
        user_id: user.id.clone(),
        username: user.username.clone(),
        email: user.email.clone(),
        display_name: user.display_name.clone(),
        role: user.role.clone(),
        must_change_password: user.password_must_change,
        workspace_id: player.workspace_id,
        player,
    }
}

async fn issue_and_persist_session(
    state: &AuthRouterState,
    store: &dyn AuthStore,
    user: &User,
) -> Result<(String, i64), Box<Response>> {
    let roles = vec![user.role.clone()];
    let scopes: Vec<String> = if user.is_admin() {
        vec!["ai_hub:admin".to_string()]
    } else {
        Vec::new()
    };

    let (token, expires_in) = state
        .auth_service
        .issue_session_token(
            &user.id,
            Some(&user.email),
            Some(&user.display_name),
            &roles,
            &scopes,
        )
        .map_err(|err| {
            tracing::error!("Session token generation failed: {err}");
            Box::new(fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Token generation failed",
            ))
        })?;

    let token_hash = hash_token_sha256(&token);
    let expires_at = Utc::now() + Duration::seconds(expires_in);
    let roles_str = roles.join(",");
    let scopes_str = scopes.join(",");

    if let Err(err) = store
        .insert_session(
            &token_hash,
            &user.id,
            Some(&user.display_name),
            Some(&user.email),
            &roles_str,
            &scopes_str,
            expires_at,
        )
        .await
    {
        tracing::error!("Failed to persist session: {err}");
        return Err(Box::new(fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "Authentication service temporarily unavailable",
        )));
    }

    Ok((token, expires_in))
}

async fn authenticate_request(
    state: &AuthRouterState,
    headers: &HeaderMap,
) -> Result<(String, SessionClaims, Arc<dyn AuthStore>, User), Box<Response>> {
    let token = extract_session_token(headers)
        .ok_or_else(|| Box::new(fail(StatusCode::UNAUTHORIZED, "Not authenticated")))?;
    let claims = state
        .auth_service
        .validate_session_token(&token)
        .map_err(|_| Box::new(fail(StatusCode::UNAUTHORIZED, "Invalid or expired token")))?;

    let store = state.store.clone().ok_or_else(|| {
        Box::new(fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "Database not configured",
        ))
    })?;

    let token_hash = hash_token_sha256(&token);
    match store.is_session_revoked(&token_hash).await {
        Ok(true) => {
            return Err(Box::new(fail(
                StatusCode::UNAUTHORIZED,
                "Session has been revoked or expired",
            )))
        }
        Ok(false) => {}
        Err(err) => {
            tracing::error!("Session revocation lookup failed: {err}");
            return Err(Box::new(fail(
                StatusCode::SERVICE_UNAVAILABLE,
                "Authentication service temporarily unavailable",
            )));
        }
    }

    let user = match store.find_user_by_id(&claims.sub).await {
        Ok(Some(u)) => u,
        Ok(None) => return Err(Box::new(fail(StatusCode::UNAUTHORIZED, "User not found"))),
        Err(err) => {
            tracing::error!("User lookup failed: {err}");
            return Err(Box::new(fail(
                StatusCode::SERVICE_UNAVAILABLE,
                "Authentication service temporarily unavailable",
            )));
        }
    };

    if !user.is_active {
        return Err(Box::new(fail(
            StatusCode::UNAUTHORIZED,
            "Account is inactive",
        )));
    }

    Ok((token, claims, store, user))
}

fn is_valid_email(email: &str) -> bool {
    if email.len() < 5 || email.len() > 120 || email.contains(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.is_empty() && !domain.contains('@') && domain.contains('.')
}

fn normalize_display_name(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_valid_display_name(name: &str) -> bool {
    (2..=48).contains(&name.chars().count()) && !name.contains('<') && !name.contains('>')
}

fn is_valid_new_password(password: &str) -> bool {
    (8..=128).contains(&password.len())
        && password.chars().any(|c| c.is_ascii_alphabetic())
        && password.chars().any(|c| c.is_ascii_digit())
}

#[derive(Debug, Deserialize)]
struct LoginRequest {
    #[serde(alias = "identifier")]
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct RegisterRequest {
    username: String,
    email: String,
    display_name: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct UpdateProfileRequest {
    display_name: String,
    email: String,
}

#[derive(Debug, Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Debug, Deserialize)]
struct ForgotPasswordRequest {
    email: String,
}

#[derive(Debug, Deserialize)]
struct ResetPasswordRequest {
    email: String,
    otp: String,
    new_password: String,
}

#[derive(Debug, Deserialize)]
struct SaveWriteRequest {
    base_revision: i32,
    snapshot: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct AiHubIdentityResponse {
    issuer: String,
    subject: String,
    email: Option<String>,
    display_name: Option<String>,
    roles: Vec<String>,
    scopes: Vec<String>,
}

async fn login(
    State(state): State<Arc<AuthRouterState>>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
    Json(body): Json<LoginRequest>,
) -> Response {
    let key = client_ip(&state, &headers, peer_ip.as_deref());
    if let Some(retry_after) = state.login_limiter.check(&key) {
        return rate_limited_response(retry_after, "Too many login attempts");
    }

    let Some(store) = state.store.as_deref() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Database not configured");
    };

    let identifier = body.username.trim();
    if identifier.is_empty() || body.password.len() < 6 {
        state.login_limiter.record_failure(&key);
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid username or password",
        );
    }

    let user = match store.find_user_by_identifier(identifier).await {
        Ok(Some(u)) => u,
        Ok(None) => {
            state.login_limiter.record_failure(&key);
            return fail(StatusCode::UNAUTHORIZED, "Invalid username or password");
        }
        Err(err) => {
            tracing::error!("Login user lookup failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    };

    if !user.is_active {
        state.login_limiter.record_failure(&key);
        return fail(StatusCode::UNAUTHORIZED, "Account is inactive");
    }

    if !AuthService::verify_password(&body.password, &user.password_hash) {
        state.login_limiter.record_failure(&key);
        return fail(StatusCode::UNAUTHORIZED, "Invalid username or password");
    }

    state.login_limiter.reset(&key);
    let _ = store.update_last_login(&user.id).await;

    let (token, expires_in) = match issue_and_persist_session(&state, store, &user).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    let cookie = build_session_cookie(&token, expires_in, state.secure_cookies);
    let dto = build_login_dto(store, &user, token, expires_in).await;
    let mut resp = (StatusCode::OK, Json(dto)).into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn register(
    State(state): State<Arc<AuthRouterState>>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
    Json(body): Json<RegisterRequest>,
) -> Response {
    let key = client_ip(&state, &headers, peer_ip.as_deref());
    if let Some(retry_after) = state.login_limiter.check(&key) {
        return rate_limited_response(retry_after, "Too many attempts");
    }

    let Some(store) = state.store.as_deref() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Database not configured");
    };

    let username = body.username.trim().to_lowercase();
    let email = body.email.trim().to_lowercase();
    let display_name = normalize_display_name(&body.display_name);

    if !(3..=32).contains(&username.len())
        || !username
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Username must be 3-32 lowercase letters, numbers, or underscores",
        );
    }
    if !is_valid_email(&email) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid email address");
    }
    if !is_valid_display_name(&display_name) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Display name must be 2-48 characters without < or >",
        );
    }
    if !(8..=128).contains(&body.password.len()) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Password must be 8-128 characters",
        );
    }

    if store
        .find_user_by_identifier(&username)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return fail(StatusCode::CONFLICT, "Username already exists");
    }
    if store
        .find_user_by_identifier(&email)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return fail(StatusCode::CONFLICT, "Email already exists");
    }

    let id = Uuid::new_v4().to_string();
    let password_hash = hash_password(&body.password);
    let user = match store
        .create_user(
            &id,
            &username,
            &email,
            &display_name,
            &password_hash,
            "member",
        )
        .await
    {
        Ok(u) => u,
        Err(DbError::Conflict(msg)) => return fail(StatusCode::CONFLICT, msg),
        Err(err) => {
            tracing::error!("Registration failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    };

    let (token, expires_in) = match issue_and_persist_session(&state, store, &user).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    let cookie = build_session_cookie(&token, expires_in, state.secure_cookies);
    let dto = build_login_dto(store, &user, token, expires_in).await;
    let mut resp = (StatusCode::CREATED, Json(dto)).into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn refresh_session(
    State(state): State<Arc<AuthRouterState>>,
    headers: HeaderMap,
) -> Response {
    let (old_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    let old_hash = hash_token_sha256(&old_token);
    if let Err(err) = store.revoke_session(&old_hash).await {
        tracing::warn!("Failed revoking rotated session: {err}");
    }

    let (new_token, expires_in) =
        match issue_and_persist_session(&state, store.as_ref(), &user).await {
            Ok(v) => v,
            Err(resp) => return *resp,
        };

    let cookie = build_session_cookie(&new_token, expires_in, state.secure_cookies);
    let dto = build_login_dto(store.as_ref(), &user, new_token, expires_in).await;
    let mut resp = (StatusCode::OK, Json(dto)).into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn logout(State(state): State<Arc<AuthRouterState>>, headers: HeaderMap) -> Response {
    if let Some(token) = extract_session_token(&headers) {
        if let Some(store) = state.store.as_deref() {
            let token_hash = hash_token_sha256(&token);
            if let Err(err) = store.revoke_session(&token_hash).await {
                tracing::error!("Session revocation failed during logout: {err}");
                let mut resp = fail(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Unable to revoke session cleanly",
                );
                attach_cookie(&mut resp, &build_clear_cookie(state.secure_cookies));
                return resp;
            }
        }
    }

    let mut resp = StatusCode::NO_CONTENT.into_response();
    attach_cookie(&mut resp, &build_clear_cookie(state.secure_cookies));
    resp
}

async fn me(State(state): State<Arc<AuthRouterState>>, headers: HeaderMap) -> Response {
    let (_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let profile = build_player_profile(store.as_ref(), &user).await;
    (StatusCode::OK, Json(profile)).into_response()
}

async fn ai_hub_me(State(state): State<Arc<AuthRouterState>>, headers: HeaderMap) -> Response {
    let (_token, claims, _store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };
    let scopes = if claims.scopes.is_empty() && user.is_admin() {
        vec!["ai_hub:admin".to_string()]
    } else {
        claims.scopes
    };
    (
        StatusCode::OK,
        Json(AiHubIdentityResponse {
            issuer: "devnexus-rust".to_string(),
            subject: user.id,
            email: Some(user.email),
            display_name: Some(user.display_name),
            roles: vec![user.role],
            scopes,
        }),
    )
        .into_response()
}

async fn update_profile(
    State(state): State<Arc<AuthRouterState>>,
    headers: HeaderMap,
    Json(body): Json<UpdateProfileRequest>,
) -> Response {
    let (_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    let display_name = normalize_display_name(&body.display_name);
    let email = body.email.trim().to_lowercase();

    if !is_valid_display_name(&display_name) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Display name must be 2-48 characters without < or >",
        );
    }
    if !is_valid_email(&email) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid email address");
    }

    let updated = match store
        .update_user_profile(&user.id, &display_name, &email)
        .await
    {
        Ok(u) => u,
        Err(DbError::Conflict(msg)) => return fail(StatusCode::CONFLICT, msg),
        Err(DbError::UserNotFound) => return fail(StatusCode::NOT_FOUND, "User not found"),
        Err(err) => {
            tracing::error!("Profile update failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    };

    let profile = build_player_profile(store.as_ref(), &updated).await;
    (StatusCode::OK, Json(profile)).into_response()
}

async fn change_password(
    State(state): State<Arc<AuthRouterState>>,
    headers: HeaderMap,
    Json(body): Json<ChangePasswordRequest>,
) -> Response {
    let (_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    if body.current_password.is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Current password is required",
        );
    }
    if !is_valid_new_password(&body.new_password) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "New password must be 8-128 characters and include letters and numbers",
        );
    }
    if body.current_password == body.new_password {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "New password must differ from current password",
        );
    }

    if !AuthService::verify_password(&body.current_password, &user.password_hash) {
        return fail(StatusCode::UNAUTHORIZED, "Current password is incorrect");
    }

    let new_hash = hash_password(&body.new_password);
    if let Err(err) = store.update_user_password(&user.id, &new_hash).await {
        tracing::error!("Password update failed: {err}");
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
    }

    if let Err(err) = store.revoke_all_user_sessions(&user.id).await {
        tracing::warn!("Failed revoking user sessions on password change: {err}");
    }

    let (new_token, expires_in) =
        match issue_and_persist_session(&state, store.as_ref(), &user).await {
            Ok(v) => v,
            Err(resp) => return *resp,
        };

    let cookie = build_session_cookie(&new_token, expires_in, state.secure_cookies);
    let mut resp = (
        StatusCode::OK,
        Json(serde_json::json!({
            "message": "Password changed successfully",
            "access_token": new_token,
            "token": new_token,
            "expires_in": expires_in,
        })),
    )
        .into_response();
    attach_cookie(&mut resp, &cookie);
    resp
}

async fn forgot_password(
    State(state): State<Arc<AuthRouterState>>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
    Json(body): Json<ForgotPasswordRequest>,
) -> Response {
    let key = client_ip(&state, &headers, peer_ip.as_deref());
    if let Some(retry_after) = state.login_limiter.check(&key) {
        return rate_limited_response(retry_after, "Too many password reset requests");
    }

    let Some(store) = state.store.as_deref() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Database not configured");
    };

    let email = body.email.trim().to_lowercase();
    if !is_valid_email(&email) {
        state.login_limiter.record_failure(&key);
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid email address");
    }

    // Generate OTP before any `.await` so the future remains `Send`.
    let otp = format!("{:06}", rand::rngs::OsRng.gen_range(0..1_000_000));
    let expires_at = Utc::now() + Duration::minutes(OTP_TTL_MINUTES);

    match store.find_user_by_identifier(&email).await {
        Ok(Some(user)) if user.is_active => {
            if let Err(err) = store
                .create_password_reset_otp(&user.email, &otp, expires_at)
                .await
            {
                tracing::error!("Failed persisting password reset OTP: {err}");
                return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
            }
        }
        Ok(_) => {}
        Err(err) => {
            tracing::error!("Forgot password lookup failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "message": "If an account with that email exists, a 6-digit OTP has been sent."
        })),
    )
        .into_response()
}

async fn reset_password(
    State(state): State<Arc<AuthRouterState>>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    headers: HeaderMap,
    Json(body): Json<ResetPasswordRequest>,
) -> Response {
    let key = client_ip(&state, &headers, peer_ip.as_deref());
    if let Some(retry_after) = state.login_limiter.check(&key) {
        return rate_limited_response(retry_after, "Too many password reset attempts");
    }

    let Some(store) = state.store.as_deref() else {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Database not configured");
    };

    let email = body.email.trim().to_lowercase();
    let otp = body.otp.trim();

    if !is_valid_email(&email) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid email address");
    }
    if otp.len() != 6 || !otp.chars().all(|c| c.is_ascii_digit()) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "OTP must be 6 digits");
    }
    if !is_valid_new_password(&body.new_password) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "New password must be 8-128 characters and include letters and numbers",
        );
    }

    let consumed = match store
        .consume_password_reset_otp(&email, otp, Utc::now())
        .await
    {
        Ok(valid) => valid,
        Err(err) => {
            tracing::error!("OTP consumption failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    };

    if !consumed {
        state.login_limiter.record_failure(&key);
        return fail(StatusCode::BAD_REQUEST, "Invalid or expired OTP");
    }

    let user = match store.find_user_by_identifier(&email).await {
        Ok(Some(u)) => u,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "User not found"),
        Err(err) => {
            tracing::error!("Reset password user lookup failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    };

    let new_hash = hash_password(&body.new_password);
    if let Err(err) = store.update_user_password(&user.id, &new_hash).await {
        tracing::error!("Reset password update failed: {err}");
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
    }
    let _ = store.revoke_all_user_sessions(&user.id).await;
    state.login_limiter.reset(&key);

    (
        StatusCode::OK,
        Json(serde_json::json!({ "message": "Password reset successful" })),
    )
        .into_response()
}

async fn get_save(State(state): State<Arc<AuthRouterState>>, headers: HeaderMap) -> Response {
    let (_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    match store.get_anima_cloud_save(&user.id).await {
        Ok(Some((revision, snapshot))) => (
            StatusCode::OK,
            Json(CloudSaveResponseDto {
                revision,
                snapshot: Some(snapshot),
                updated_at: None,
            }),
        )
            .into_response(),
        Ok(None) => (
            StatusCode::OK,
            Json(CloudSaveResponseDto {
                revision: 0,
                snapshot: None,
                updated_at: None,
            }),
        )
            .into_response(),
        Err(err) => {
            tracing::error!("Cloud save read failed: {err}");
            fail(StatusCode::SERVICE_UNAVAILABLE, "Database error")
        }
    }
}

async fn put_save(
    State(state): State<Arc<AuthRouterState>>,
    headers: HeaderMap,
    Json(body): Json<SaveWriteRequest>,
) -> Response {
    let (_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    if body.base_revision < 0 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "base_revision must be >= 0",
        );
    }
    if !body.snapshot.is_object() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "snapshot must be a JSON object",
        );
    }
    if serde_json::to_vec(&body.snapshot)
        .map(|b| b.len() > MAX_CLOUD_SAVE_BYTES)
        .unwrap_or(true)
    {
        return fail(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Cloud save snapshot too large",
        );
    }

    match store
        .put_anima_cloud_save_optimistic(&user.id, body.base_revision, &body.snapshot)
        .await
    {
        Ok(Ok(revision)) => (
            StatusCode::OK,
            Json(CloudSaveResponseDto {
                revision,
                snapshot: Some(body.snapshot),
                updated_at: None,
            }),
        )
            .into_response(),
        Ok(Err((current_rev, current_snapshot))) => (
            StatusCode::CONFLICT,
            Json(ErrorDetailDto::value(serde_json::json!({
                "revision": current_rev,
                "snapshot": current_snapshot,
            }))),
        )
            .into_response(),
        Err(err) => {
            tracing::error!("Cloud save write failed: {err}");
            fail(StatusCode::SERVICE_UNAVAILABLE, "Database error")
        }
    }
}

async fn claim_starter(State(state): State<Arc<AuthRouterState>>, headers: HeaderMap) -> Response {
    let (_token, _claims, store, user) = match authenticate_request(&state, &headers).await {
        Ok(v) => v,
        Err(resp) => return *resp,
    };

    if !user.starter_claimed {
        if let Err(err) = store.set_starter_claimed(&user.id).await {
            tracing::error!("Claim starter update failed: {err}");
            return fail(StatusCode::SERVICE_UNAVAILABLE, "Database error");
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "starter_claimed": true,
        })),
    )
        .into_response()
}

/// Build the unified auth, profile, and cloud-save router.
pub fn router(state: Arc<AuthRouterState>) -> Router {
    Router::new()
        .route("/api/auth/login", post(login))
        .route("/api/ai-hub/auth/login", post(login))
        .route("/api/auth/register", post(register))
        .route("/api/auth/refresh", post(refresh_session))
        .route("/api/ai-hub/auth/refresh", post(refresh_session))
        .route("/api/auth/logout", post(logout))
        .route("/api/ai-hub/auth/logout", post(logout))
        .route("/api/auth/me", get(me))
        .route("/api/ai-hub/auth/me", get(ai_hub_me))
        .route("/api/auth/profile", patch(update_profile))
        .route("/api/auth/profile/change-password", post(change_password))
        .route("/api/auth/forgot-password", post(forgot_password))
        .route("/api/auth/reset-password", post(reset_password))
        .route("/api/accounts/save", get(get_save).put(put_save))
        .route("/api/anima/accounts/save", get(get_save).put(put_save))
        .route("/api/accounts/claim-starter", post(claim_starter))
        .route("/api/anima/accounts/claim-starter", post(claim_starter))
        .with_state(state)
}

#[cfg(test)]
#[path = "router_tests.rs"]
mod tests;
