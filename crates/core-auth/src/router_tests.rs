use super::*;
use async_trait::async_trait;
use axum::body::Body;
use axum::http::Request;
use chrono::DateTime;
use core_db::DbResult;
use parking_lot::Mutex;
use std::collections::HashMap;
use tower::ServiceExt;

#[derive(Clone)]
struct SessionRecord {
    subject: String,
    revoked: bool,
    expires_at: DateTime<Utc>,
}

#[derive(Clone)]
struct OtpRecord {
    email: String,
    otp: String,
    expires_at: DateTime<Utc>,
    used: bool,
}

#[derive(Default)]
struct InMemoryAuthStore {
    users: Mutex<HashMap<String, User>>,
    sessions: Mutex<HashMap<String, SessionRecord>>,
    otps: Mutex<Vec<OtpRecord>>,
    saves: Mutex<HashMap<String, (i32, serde_json::Value)>>,
}

impl InMemoryAuthStore {
    fn seed_user(&self, id: &str, username: &str, email: &str, password: &str, role: &str) {
        let now = Utc::now();
        self.users.lock().insert(
            id.to_string(),
            User {
                id: id.to_string(),
                username: username.to_string(),
                email: email.to_string(),
                display_name: "Test User".to_string(),
                password_hash: hash_password(password),
                role: role.to_string(),
                permissions_json: serde_json::json!([]),
                is_active: true,
                starter_claimed: false,
                password_must_change: true,
                last_login_at: None,
                created_at: now,
                updated_at: now,
            },
        );
    }

    fn latest_otp_for(&self, email: &str) -> Option<String> {
        self.otps
            .lock()
            .iter()
            .rev()
            .find(|rec| rec.email == email && !rec.used)
            .map(|rec| rec.otp.clone())
    }
}

#[async_trait]
impl AuthStore for InMemoryAuthStore {
    async fn find_user_by_identifier(&self, identifier: &str) -> DbResult<Option<User>> {
        let norm = identifier.trim().to_lowercase();
        Ok(self
            .users
            .lock()
            .values()
            .find(|u| u.username == norm || u.email == norm)
            .cloned())
    }

    async fn find_user_by_id(&self, user_id: &str) -> DbResult<Option<User>> {
        Ok(self.users.lock().get(user_id).cloned())
    }

    async fn update_last_login(&self, user_id: &str) -> DbResult<()> {
        if let Some(u) = self.users.lock().get_mut(user_id) {
            u.last_login_at = Some(Utc::now());
        }
        Ok(())
    }

    async fn create_user(
        &self,
        id: &str,
        username: &str,
        email: &str,
        display_name: &str,
        password_hash: &str,
        role: &str,
    ) -> DbResult<User> {
        let mut users = self.users.lock();
        if users
            .values()
            .any(|u| u.username == username || u.email == email)
        {
            return Err(DbError::Conflict("Username or email already exists".into()));
        }
        let now = Utc::now();
        let user = User {
            id: id.to_string(),
            username: username.to_string(),
            email: email.to_string(),
            display_name: display_name.to_string(),
            password_hash: password_hash.to_string(),
            role: role.to_string(),
            permissions_json: serde_json::json!([]),
            is_active: true,
            starter_claimed: false,
            password_must_change: false,
            last_login_at: None,
            created_at: now,
            updated_at: now,
        };
        users.insert(user.id.clone(), user.clone());
        Ok(user)
    }

    async fn update_user_profile(
        &self,
        user_id: &str,
        display_name: &str,
        email: &str,
    ) -> DbResult<User> {
        let mut users = self.users.lock();
        if users.values().any(|u| u.id != user_id && u.email == email) {
            return Err(DbError::Conflict("Email already exists".into()));
        }
        let user = users.get_mut(user_id).ok_or(DbError::UserNotFound)?;
        user.display_name = display_name.to_string();
        user.email = email.to_string();
        user.updated_at = Utc::now();
        Ok(user.clone())
    }

    async fn update_user_password(&self, user_id: &str, password_hash: &str) -> DbResult<()> {
        let mut users = self.users.lock();
        let user = users.get_mut(user_id).ok_or(DbError::UserNotFound)?;
        user.password_hash = password_hash.to_string();
        user.password_must_change = false;
        user.updated_at = Utc::now();
        Ok(())
    }

    async fn set_starter_claimed(&self, user_id: &str) -> DbResult<()> {
        let mut users = self.users.lock();
        let user = users.get_mut(user_id).ok_or(DbError::UserNotFound)?;
        user.starter_claimed = true;
        user.updated_at = Utc::now();
        Ok(())
    }

    async fn count_player_creatures(&self, _user_id: &str) -> i32 {
        2
    }

    async fn get_default_workspace_id(&self, _user_id: &str) -> Option<i64> {
        Some(42)
    }

    async fn insert_session(
        &self,
        token_hash: &str,
        subject: &str,
        _display_name: Option<&str>,
        _email: Option<&str>,
        _roles: &str,
        _scopes: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()> {
        self.sessions.lock().insert(
            token_hash.to_string(),
            SessionRecord {
                subject: subject.to_string(),
                revoked: false,
                expires_at,
            },
        );
        Ok(())
    }

    async fn is_session_revoked(&self, token_hash: &str) -> DbResult<bool> {
        let sessions = self.sessions.lock();
        Ok(match sessions.get(token_hash) {
            Some(rec) => rec.revoked || rec.expires_at <= Utc::now(),
            None => false,
        })
    }

    async fn revoke_session(&self, token_hash: &str) -> DbResult<()> {
        let mut sessions = self.sessions.lock();
        if let Some(entry) = sessions.get_mut(token_hash) {
            entry.revoked = true;
        } else {
            sessions.insert(
                token_hash.to_string(),
                SessionRecord {
                    subject: "revoked".to_string(),
                    revoked: true,
                    expires_at: Utc::now() + Duration::hours(24),
                },
            );
        }
        Ok(())
    }

    async fn revoke_all_user_sessions(&self, subject: &str) -> DbResult<u64> {
        let mut sessions = self.sessions.lock();
        let mut count = 0;
        for rec in sessions.values_mut() {
            if rec.subject == subject && !rec.revoked {
                rec.revoked = true;
                count += 1;
            }
        }
        Ok(count)
    }

    async fn create_password_reset_otp(
        &self,
        email: &str,
        otp: &str,
        expires_at: DateTime<Utc>,
    ) -> DbResult<()> {
        let mut otps = self.otps.lock();
        for rec in otps.iter_mut() {
            if rec.email == email {
                rec.used = true;
            }
        }
        otps.push(OtpRecord {
            email: email.to_string(),
            otp: otp.to_string(),
            expires_at,
            used: false,
        });
        Ok(())
    }

    async fn consume_password_reset_otp(
        &self,
        email: &str,
        otp: &str,
        now: DateTime<Utc>,
    ) -> DbResult<bool> {
        let mut otps = self.otps.lock();
        for rec in otps.iter_mut().rev() {
            if rec.email == email && !rec.used && rec.expires_at > now {
                if crate::constant_time_eq(rec.otp.as_bytes(), otp.trim().as_bytes()) {
                    rec.used = true;
                    return Ok(true);
                }
                return Ok(false);
            }
        }
        Ok(false)
    }

    async fn get_anima_cloud_save(
        &self,
        user_id: &str,
    ) -> DbResult<Option<(i32, serde_json::Value)>> {
        Ok(self.saves.lock().get(user_id).cloned())
    }

    async fn put_anima_cloud_save_optimistic(
        &self,
        user_id: &str,
        base_revision: i32,
        snapshot: &serde_json::Value,
    ) -> DbResult<Result<i32, (i32, serde_json::Value)>> {
        let mut saves = self.saves.lock();
        match saves.get(user_id).cloned() {
            None => {
                if base_revision != 0 {
                    return Ok(Err((0, serde_json::Value::Null)));
                }
                saves.insert(user_id.to_string(), (1, snapshot.clone()));
                Ok(Ok(1))
            }
            Some((cur_rev, cur_snap)) => {
                if cur_rev != base_revision {
                    return Ok(Err((cur_rev, cur_snap)));
                }
                let next = cur_rev + 1;
                saves.insert(user_id.to_string(), (next, snapshot.clone()));
                Ok(Ok(next))
            }
        }
    }
}

fn test_app(store: Option<Arc<InMemoryAuthStore>>, secure_cookies: bool) -> Router {
    let auth = Arc::new(AuthService::new(
        b"test-jwt-secret-min-32-bytes!!",
        b"test-ticket-secret-32-bytes!!",
    ));
    let dyn_store: Option<Arc<dyn AuthStore>> = store.map(|s| s as Arc<dyn AuthStore>);
    let state = Arc::new(AuthRouterState::with_store(
        auth,
        dyn_store,
        Arc::new(LoginRateLimiter::new(
            3,
            std::time::Duration::from_secs(300),
        )),
        vec!["127.0.0.1".to_string()],
        secure_cookies,
    ));
    router(state)
}

async fn send_json(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, serde_json::Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let req = if let Some(json_body) = body {
        builder
            .header("content-type", "application/json")
            .body(Body::from(json_body.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };

    let resp = app.clone().oneshot(req).await.expect("router responds");
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let val = if bytes.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
    };
    (status, resp_headers, val)
}

fn extract_cookie_value(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::SET_COOKIE)?.to_str().ok()?;
    let pair = raw.split(';').next()?.trim();
    pair.strip_prefix("devnexus_session=").map(str::to_string)
}

#[tokio::test]
async fn login_sets_httponly_cookie_and_returns_player_profile() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "admin");
    let app = test_app(Some(store), true);

    let (status, headers, body) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[],
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains("devnexus_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Secure"));
    assert!(set_cookie.contains("SameSite=None"));
    assert_eq!(body["must_change_password"], true);
    assert_eq!(body["workspace_id"], 42);
    assert_eq!(body["player"]["pet_count"], 2);
    assert_eq!(body["player"]["must_change_password"], true);
}

#[tokio::test]
async fn cookie_refresh_rotates_token_and_revokes_previous_token() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "member");
    let app = test_app(Some(store), false);

    let (status, headers, body) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(!set_cookie.contains("Secure"));

    let cookie_token = extract_cookie_value(&headers).unwrap();
    assert_eq!(cookie_token, body["access_token"].as_str().unwrap());

    // Refresh using ONLY Cookie header (simulating browser F5 reload)
    let cookie_header = format!("devnexus_session={cookie_token}");
    let (r_status, r_headers, r_body) = send_json(
        &app,
        "POST",
        "/api/auth/refresh",
        None,
        &[("cookie", &cookie_header)],
    )
    .await;
    assert_eq!(r_status, StatusCode::OK);
    let rotated_token = extract_cookie_value(&r_headers).unwrap();
    assert_ne!(rotated_token, cookie_token);
    assert_eq!(rotated_token, r_body["access_token"].as_str().unwrap());

    // Previous token must be rejected after rotation
    let (old_me_status, _, _) = send_json(
        &app,
        "GET",
        "/api/auth/me",
        None,
        &[("cookie", &cookie_header)],
    )
    .await;
    assert_eq!(old_me_status, StatusCode::UNAUTHORIZED);

    // Rotated token works on /api/auth/me and /api/ai-hub/auth/me
    let rotated_cookie = format!("devnexus_session={rotated_token}");
    let (new_me_status, _, new_me_body) = send_json(
        &app,
        "GET",
        "/api/auth/me",
        None,
        &[("cookie", &rotated_cookie)],
    )
    .await;
    assert_eq!(new_me_status, StatusCode::OK);
    assert_eq!(new_me_body["username"], "alice");

    let (ai_me_status, _, ai_me_body) = send_json(
        &app,
        "GET",
        "/api/ai-hub/auth/me",
        None,
        &[("cookie", &rotated_cookie)],
    )
    .await;
    assert_eq!(ai_me_status, StatusCode::OK);
    assert_eq!(ai_me_body["subject"], "u1");
}

#[tokio::test]
async fn logout_revokes_session_and_clears_cookie() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "bob", "bob@example.com", "Secret123", "admin");
    let app = test_app(Some(store), false);

    let (_, _, login_body) = send_json(
        &app,
        "POST",
        "/api/ai-hub/auth/login",
        Some(serde_json::json!({"identifier": "bob@example.com", "password": "Secret123"})),
        &[],
    )
    .await;
    let token = login_body["access_token"].as_str().unwrap().to_string();
    let bearer = format!("Bearer {token}");

    let (logout_status, logout_headers, _) = send_json(
        &app,
        "POST",
        "/api/ai-hub/auth/logout",
        None,
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(logout_status, StatusCode::NO_CONTENT);
    let clear_cookie = logout_headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(clear_cookie.contains("Max-Age=0"));

    // Subsequent calls with revoked token must return 401
    let (me_status, _, _) = send_json(
        &app,
        "GET",
        "/api/auth/me",
        None,
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(me_status, StatusCode::UNAUTHORIZED);

    let (refresh_status, _, _) = send_json(
        &app,
        "POST",
        "/api/ai-hub/auth/refresh",
        None,
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(refresh_status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_rate_limiter_uses_trusted_proxy_and_blocks_brute_force() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "member");
    let app = test_app(Some(store), false);

    for _ in 0..3 {
        let (status, _, _) = send_json(
            &app,
            "POST",
            "/api/auth/login",
            Some(serde_json::json!({"username": "alice", "password": "WrongPassword"})),
            &[("x-forwarded-for", "203.0.113.10")],
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    let (blocked_status, blocked_headers, _) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[("x-forwarded-for", "203.0.113.10")],
    )
    .await;
    assert_eq!(blocked_status, StatusCode::TOO_MANY_REQUESTS);
    assert!(blocked_headers.contains_key(header::RETRY_AFTER));

    // Different IP is unaffected
    let (other_status, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[("x-forwarded-for", "203.0.113.99")],
    )
    .await;
    assert_eq!(other_status, StatusCode::OK);
}

#[tokio::test]
async fn profile_update_validates_fields_and_detects_conflicts() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "member");
    store.seed_user("u2", "bob", "bob@example.com", "Secret123", "member");
    let app = test_app(Some(store), false);

    let (_, _, login_body) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[],
    )
    .await;
    let bearer = format!("Bearer {}", login_body["access_token"].as_str().unwrap());

    // Invalid display name (<script>) -> 422
    let (bad_name, _, _) = send_json(
        &app,
        "PATCH",
        "/api/auth/profile",
        Some(serde_json::json!({"display_name": "<script>", "email": "alice2@example.com"})),
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(bad_name, StatusCode::UNPROCESSABLE_ENTITY);

    // Conflicting email -> 409
    let (conflict, _, _) = send_json(
        &app,
        "PATCH",
        "/api/auth/profile",
        Some(serde_json::json!({"display_name": "Alice Two", "email": "bob@example.com"})),
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(conflict, StatusCode::CONFLICT);

    // Valid update -> 200
    let (ok, _, updated) = send_json(
        &app,
        "PATCH",
        "/api/auth/profile",
        Some(serde_json::json!({"display_name": "Alice Two", "email": "alice2@example.com"})),
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(ok, StatusCode::OK);
    assert_eq!(updated["display_name"], "Alice Two");
    assert_eq!(updated["email"], "alice2@example.com");
}

#[tokio::test]
async fn change_password_validates_input_clears_must_change_and_revokes_old_token() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "member");
    let app = test_app(Some(store), false);

    let (_, _, login_body) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[],
    )
    .await;
    let old_token = login_body["access_token"].as_str().unwrap().to_string();
    let old_bearer = format!("Bearer {old_token}");

    // Weak new password (missing digits) -> 422
    let (weak, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/profile/change-password",
        Some(serde_json::json!({"current_password": "Secret123", "new_password": "onlyletters"})),
        &[("authorization", &old_bearer)],
    )
    .await;
    assert_eq!(weak, StatusCode::UNPROCESSABLE_ENTITY);

    // Wrong current password -> 401
    let (wrong_cur, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/profile/change-password",
        Some(serde_json::json!({"current_password": "Wrong123", "new_password": "NewSecret123"})),
        &[("authorization", &old_bearer)],
    )
    .await;
    assert_eq!(wrong_cur, StatusCode::UNAUTHORIZED);

    // Valid change -> 200 + revokes old token + new token works
    let (ok, _, chg_body) = send_json(
        &app,
        "POST",
        "/api/auth/profile/change-password",
        Some(serde_json::json!({"current_password": "Secret123", "new_password": "NewSecret123"})),
        &[("authorization", &old_bearer)],
    )
    .await;
    assert_eq!(ok, StatusCode::OK);
    let new_bearer = format!("Bearer {}", chg_body["access_token"].as_str().unwrap());

    let (old_me, _, _) = send_json(
        &app,
        "GET",
        "/api/auth/me",
        None,
        &[("authorization", &old_bearer)],
    )
    .await;
    assert_eq!(old_me, StatusCode::UNAUTHORIZED);

    let (new_me, _, new_me_body) = send_json(
        &app,
        "GET",
        "/api/auth/me",
        None,
        &[("authorization", &new_bearer)],
    )
    .await;
    assert_eq!(new_me, StatusCode::OK);
    assert_eq!(new_me_body["must_change_password"], false);
}

#[tokio::test]
async fn forgot_and_reset_password_otp_errors_and_success_flow() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "member");
    let app = test_app(Some(store.clone()), false);

    // Invalid email -> 422
    let (bad_email, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/forgot-password",
        Some(serde_json::json!({"email": "not-an-email"})),
        &[],
    )
    .await;
    assert_eq!(bad_email, StatusCode::UNPROCESSABLE_ENTITY);

    // Valid forgot password -> 200 + creates 6-digit OTP
    let (forgot_ok, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/forgot-password",
        Some(serde_json::json!({"email": "alice@example.com"})),
        &[],
    )
    .await;
    assert_eq!(forgot_ok, StatusCode::OK);
    let otp = store.latest_otp_for("alice@example.com").unwrap();
    assert_eq!(otp.len(), 6);

    // Bad OTP format -> 422
    let (bad_otp_fmt, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/reset-password",
        Some(serde_json::json!({"email": "alice@example.com", "otp": "12ab", "new_password": "ResetPass123"})),
        &[],
    )
    .await;
    assert_eq!(bad_otp_fmt, StatusCode::UNPROCESSABLE_ENTITY);

    // Wrong OTP -> 400
    let wrong_otp = if otp == "000000" { "111111" } else { "000000" };
    let (wrong_otp_status, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/reset-password",
        Some(serde_json::json!({"email": "alice@example.com", "otp": wrong_otp, "new_password": "ResetPass123"})),
        &[],
    )
    .await;
    assert_eq!(wrong_otp_status, StatusCode::BAD_REQUEST);

    // Correct OTP -> 200 + new password works
    let (reset_ok, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/reset-password",
        Some(serde_json::json!({"email": "alice@example.com", "otp": otp, "new_password": "ResetPass123"})),
        &[],
    )
    .await;
    assert_eq!(reset_ok, StatusCode::OK);

    // Replaying same OTP fails
    let (replay, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/reset-password",
        Some(serde_json::json!({"email": "alice@example.com", "otp": otp, "new_password": "ResetPass456"})),
        &[],
    )
    .await;
    assert_eq!(replay, StatusCode::BAD_REQUEST);

    let (login_new, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "ResetPass123"})),
        &[],
    )
    .await;
    assert_eq!(login_new, StatusCode::OK);
}

#[tokio::test]
async fn cloud_save_optimistic_conflict_and_claim_starter() {
    let store = Arc::new(InMemoryAuthStore::default());
    store.seed_user("u1", "alice", "alice@example.com", "Secret123", "member");
    let app = test_app(Some(store), false);

    let (_, _, login_body) = send_json(
        &app,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "alice", "password": "Secret123"})),
        &[],
    )
    .await;
    let bearer = format!("Bearer {}", login_body["access_token"].as_str().unwrap());

    // Initial GET -> rev 0, snapshot null
    let (get0, _, get0_body) = send_json(
        &app,
        "GET",
        "/api/accounts/save",
        None,
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(get0, StatusCode::OK);
    assert_eq!(get0_body["revision"], 0);
    assert!(get0_body["snapshot"].is_null());

    // First PUT with base_revision 0 -> rev 1
    let (put1, _, put1_body) = send_json(
        &app,
        "PUT",
        "/api/anima/accounts/save",
        Some(serde_json::json!({"base_revision": 0, "snapshot": {"gold": 150}})),
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(put1, StatusCode::OK);
    assert_eq!(put1_body["revision"], 1);

    // Stale PUT with base_revision 0 -> 409 Conflict with detail.{revision, snapshot}
    let (conflict, _, conflict_body) = send_json(
        &app,
        "PUT",
        "/api/accounts/save",
        Some(serde_json::json!({"base_revision": 0, "snapshot": {"gold": 999}})),
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(conflict, StatusCode::CONFLICT);
    assert_eq!(conflict_body["detail"]["revision"], 1);
    assert_eq!(conflict_body["detail"]["snapshot"]["gold"], 150);

    // Claim starter updates user
    let (claim, _, claim_body) = send_json(
        &app,
        "POST",
        "/api/accounts/claim-starter",
        Some(serde_json::json!({})),
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(claim, StatusCode::OK);
    assert_eq!(claim_body["starter_claimed"], true);

    let (_, _, me_body) = send_json(
        &app,
        "GET",
        "/api/auth/me",
        None,
        &[("authorization", &bearer)],
    )
    .await;
    assert_eq!(me_body["starter_claimed"], true);
}

#[tokio::test]
async fn register_and_db_unavailable_return_expected_statuses() {
    let app_no_db = test_app(None, false);
    let (status, _, _) = send_json(
        &app_no_db,
        "POST",
        "/api/auth/login",
        Some(serde_json::json!({"username": "a", "password": "Secret123"})),
        &[],
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    let store = Arc::new(InMemoryAuthStore::default());
    let app = test_app(Some(store), false);
    let (reg_ok, reg_headers, reg_body) = send_json(
        &app,
        "POST",
        "/api/auth/register",
        Some(serde_json::json!({
            "username": "nova_1",
            "email": "nova@example.com",
            "display_name": "Nova One",
            "password": "Password123"
        })),
        &[],
    )
    .await;
    assert_eq!(reg_ok, StatusCode::CREATED);
    assert!(extract_cookie_value(&reg_headers).is_some());
    assert_eq!(reg_body["username"], "nova_1");

    let (dup, _, _) = send_json(
        &app,
        "POST",
        "/api/auth/register",
        Some(serde_json::json!({
            "username": "nova_1",
            "email": "other@example.com",
            "display_name": "Nova Two",
            "password": "Password123"
        })),
        &[],
    )
    .await;
    assert_eq!(dup, StatusCode::CONFLICT);
}
