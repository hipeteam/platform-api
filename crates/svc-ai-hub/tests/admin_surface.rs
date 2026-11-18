//! Router integration tests for Wave 2 AI Hub admin routes, cookies, roles,
//! workspaces ACL, user reset-game, gateway-keys, accounts, and quota endpoints.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    Router,
};
use core_auth::AuthService;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use svc_ai_hub::{admin_router, repo::is_global_admin, AiHubAdminState};
use tower::ServiceExt;

fn lazy_pool() -> sqlx::PgPool {
    PgPoolOptions::new()
        .connect_lazy("postgresql://user:pass@127.0.0.1:1/devnexus")
        .expect("lazy pool options are valid")
}

fn test_auth() -> Arc<AuthService> {
    Arc::new(AuthService::new("test-jwt-secret", "test-ticket-secret"))
}

fn app() -> (Router, Arc<AuthService>) {
    let auth = test_auth();
    let router = admin_router(AiHubAdminState::new(lazy_pool(), auth.clone()));
    (router, auth)
}

fn token_for(auth: &AuthService, subject: &str, roles: &[&str], scopes: &[&str]) -> String {
    let roles_vec: Vec<String> = roles.iter().map(|s| (*s).to_string()).collect();
    let scopes_vec: Vec<String> = scopes.iter().map(|s| (*s).to_string()).collect();
    auth.issue_session_token(
        subject,
        Some("user@example.com"),
        Some("Test User"),
        &roles_vec,
        &scopes_vec,
    )
    .expect("token issues")
    .0
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    auth_header: Option<&str>,
    cookie_header: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(auth) = auth_header {
        builder = builder.header(header::AUTHORIZATION, auth);
    }
    if let Some(cookie) = cookie_header {
        builder = builder.header(header::COOKIE, cookie);
    }
    let req = if let Some(json_body) = body {
        builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json_body.to_string()))
            .unwrap()
    } else {
        builder.body(Body::empty()).unwrap()
    };
    let resp = app.clone().oneshot(req).await.expect("router responds");
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body bytes");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn auth_me_accepts_devnexus_session_cookie_and_bearer() {
    let (router, auth) = app();
    let token = token_for(&auth, "user-42", &["member"], &[]);

    let cookie = format!("other=1; devnexus_session={token}");
    let (status, body) = send(
        &router,
        "GET",
        "/api/ai-hub/auth/me",
        None,
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let parsed: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(parsed["subject"], "user-42");
    assert_eq!(parsed["roles"], json!(["member"]));

    let bearer = format!("Bearer {token}");
    let (status_b, _) = send(
        &router,
        "GET",
        "/api/ai-hub/auth/me",
        Some(&bearer),
        None,
        None,
    )
    .await;
    assert_eq!(status_b, StatusCode::OK);

    let (status_bad, _) = send(
        &router,
        "GET",
        "/api/ai-hub/auth/me",
        None,
        Some("devnexus_session=garbage.jwt.token"),
        None,
    )
    .await;
    assert_eq!(status_bad, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn roles_endpoints_enforce_auth_admin_and_validation() {
    let (router, auth) = app();
    let member_tok = token_for(&auth, "u-member", &["member"], &[]);
    let admin_tok = token_for(&auth, "u-admin", &["admin"], &["ai_hub:admin"]);

    for (method, path) in [
        ("GET", "/api/ai-hub/roles"),
        ("POST", "/api/ai-hub/roles"),
        ("PUT", "/api/ai-hub/roles/1"),
        ("DELETE", "/api/ai-hub/roles/1"),
    ] {
        let (unauth, _) = send(&router, method, path, None, None, Some(json!({}))).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED, "{method} {path}");

        let cookie = format!("devnexus_session={member_tok}");
        let (forbidden, _) =
            send(&router, method, path, None, Some(&cookie), Some(json!({}))).await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN, "{method} {path}");
    }

    let admin_auth = format!("Bearer {admin_tok}");
    let (bad_code, _) = send(
        &router,
        "POST",
        "/api/ai-hub/roles",
        Some(&admin_auth),
        None,
        Some(json!({ "code": "Bad Code!", "name": "Test" })),
    )
    .await;
    assert_eq!(bad_code, StatusCode::UNPROCESSABLE_ENTITY);

    let (empty_name, _) = send(
        &router,
        "POST",
        "/api/ai-hub/roles",
        Some(&admin_auth),
        None,
        Some(json!({ "code": "qa_lead", "name": "   " })),
    )
    .await;
    assert_eq!(empty_name, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn workspaces_and_members_enforce_auth_admin_and_validation() {
    let (router, auth) = app();
    let member_tok = token_for(&auth, "u-member", &["member"], &[]);
    let admin_tok = token_for(&auth, "u-admin", &["owner"], &[]);

    for (method, path) in [
        ("GET", "/api/ai-hub/workspaces"),
        ("POST", "/api/ai-hub/workspaces"),
        ("GET", "/api/ai-hub/workspaces/1"),
        ("PUT", "/api/ai-hub/workspaces/1"),
        ("DELETE", "/api/ai-hub/workspaces/1"),
        ("GET", "/api/ai-hub/workspaces/1/members"),
        ("POST", "/api/ai-hub/workspaces/1/members"),
        ("PUT", "/api/ai-hub/workspaces/1/members/2"),
        ("DELETE", "/api/ai-hub/workspaces/1/members/2"),
    ] {
        let body = if method == "POST" || method == "PUT" {
            Some(json!({}))
        } else {
            None
        };
        let (unauth, _) = send(&router, method, path, None, None, body).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED, "{method} {path}");
    }

    let member_cookie = format!("devnexus_session={member_tok}");
    for (method, path, body) in [
        (
            "POST",
            "/api/ai-hub/workspaces",
            Some(json!({"name": "ws"})),
        ),
        ("DELETE", "/api/ai-hub/workspaces/1", None),
    ] {
        let (forbidden, _) = send(&router, method, path, None, Some(&member_cookie), body).await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN);
    }

    let admin_auth = format!("Bearer {admin_tok}");
    let (empty_ws, _) = send(
        &router,
        "POST",
        "/api/ai-hub/workspaces",
        Some(&admin_auth),
        None,
        Some(json!({ "name": "   " })),
    )
    .await;
    assert_eq!(empty_ws, StatusCode::UNPROCESSABLE_ENTITY);

    let (bad_slug, _) = send(
        &router,
        "POST",
        "/api/ai-hub/workspaces",
        Some(&admin_auth),
        None,
        Some(json!({ "name": "Prod", "slug": "INVALID SLUG!" })),
    )
    .await;
    assert_eq!(bad_slug, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn users_and_reset_game_enforce_auth_and_validation() {
    let (router, auth) = app();
    let member_tok = token_for(&auth, "u-member", &["member"], &[]);
    let admin_tok = token_for(&auth, "u-admin", &["admin"], &[]);

    for (method, path) in [
        ("GET", "/api/ai-hub/users"),
        ("POST", "/api/ai-hub/users"),
        ("PATCH", "/api/ai-hub/users/u-1"),
        ("PUT", "/api/ai-hub/users/u-1"),
        ("DELETE", "/api/ai-hub/users/u-1"),
        ("POST", "/api/ai-hub/users/u-1/reset-game"),
        ("GET", "/api/ai-hub/user-identities"),
        ("POST", "/api/ai-hub/user-identities"),
    ] {
        let body = if matches!(method, "POST" | "PATCH" | "PUT") && !path.ends_with("reset-game") {
            Some(json!({}))
        } else {
            None
        };
        let (unauth, _) = send(&router, method, path, None, None, body.clone()).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED, "{method} {path}");

        let cookie = format!("devnexus_session={member_tok}");
        let (forbidden, _) = send(&router, method, path, None, Some(&cookie), body).await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN, "{method} {path}");
    }

    let admin_cookie = format!("devnexus_session={admin_tok}");
    let (weak_pwd, _) = send(
        &router,
        "POST",
        "/api/ai-hub/users",
        None,
        Some(&admin_cookie),
        Some(json!({
            "username": "alice_1",
            "email": "alice@example.com",
            "display_name": "Alice",
            "password": "short",
            "role": "member"
        })),
    )
    .await;
    assert_eq!(weak_pwd, StatusCode::UNPROCESSABLE_ENTITY);

    let (empty_subject, _) = send(
        &router,
        "POST",
        "/api/ai-hub/user-identities",
        None,
        Some(&admin_cookie),
        Some(json!({ "subject": "   " })),
    )
    .await;
    assert_eq!(empty_subject, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn gateway_keys_and_accounts_enforce_auth() {
    let (router, auth) = app();
    let member_tok = token_for(&auth, "u-member", &["member"], &[]);

    for (method, path, body) in [
        ("GET", "/api/ai-hub/gateway-keys?workspace_id=1", None),
        (
            "POST",
            "/api/ai-hub/gateway-keys",
            Some(json!({ "workspace_id": 1, "name": "k", "scopes": ["gateway:invoke"] })),
        ),
        ("DELETE", "/api/ai-hub/gateway-keys/1", None),
        ("POST", "/api/ai-hub/gateway-keys/1/revoke", None),
        ("GET", "/api/ai-hub/accounts?workspace_id=1", None),
        (
            "POST",
            "/api/ai-hub/accounts",
            Some(
                json!({ "workspace_id": 1, "provider_id": 1, "name": "a", "secret_ref": "env://K" }),
            ),
        ),
        (
            "PUT",
            "/api/ai-hub/accounts/1",
            Some(json!({ "name": "b" })),
        ),
        (
            "PATCH",
            "/api/ai-hub/accounts/1",
            Some(json!({ "enabled": false })),
        ),
        ("DELETE", "/api/ai-hub/accounts/1", None),
        ("POST", "/api/ai-hub/accounts/1/health", None),
    ] {
        let (unauth, _) = send(&router, method, path, None, None, body).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED, "{method} {path}");
    }

    // Listing all gateway keys without workspace_id requires global admin.
    let member_auth = format!("Bearer {member_tok}");
    let (forbidden, _) = send(
        &router,
        "GET",
        "/api/ai-hub/gateway-keys",
        Some(&member_auth),
        None,
        None,
    )
    .await;
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn quota_resets_user_quotas_and_agent_sync_enforce_auth_and_validation() {
    let (router, auth) = app();
    let member_tok = token_for(&auth, "u-member", &["member"], &[]);
    let admin_tok = token_for(&auth, "u-admin", &["admin"], &[]);

    for (method, path, body) in [
        ("GET", "/api/ai-hub/quota-resets", None),
        ("GET", "/api/ai-hub/platform-quota-resets", None),
        (
            "POST",
            "/api/ai-hub/quota-resets",
            Some(json!({ "platform_key": "codex", "platform_name": "Codex" })),
        ),
        (
            "PUT",
            "/api/ai-hub/platform-quota-resets/codex",
            Some(json!({ "platform_key": "codex", "platform_name": "Codex" })),
        ),
        ("DELETE", "/api/ai-hub/quota-resets/codex", None),
        ("GET", "/api/ai-hub/user-quotas", None),
        (
            "POST",
            "/api/ai-hub/user-quotas",
            Some(json!({ "platform_key": "codex", "account_name": "a1" })),
        ),
        ("POST", "/api/ai-hub/user-quotas/rollover-resets", None),
        ("POST", "/api/ai-hub/user-quotas/1/agent-token", None),
        ("DELETE", "/api/ai-hub/user-quotas/1/agent-token", None),
    ] {
        let (unauth, _) = send(&router, method, path, None, None, body.clone()).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED, "{method} {path}");

        let member_auth = format!("Bearer {member_tok}");
        let (forbidden, _) = send(&router, method, path, Some(&member_auth), None, body).await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN, "{method} {path}");
    }

    let admin_auth = format!("Bearer {admin_tok}");
    let (mismatch, _) = send(
        &router,
        "PUT",
        "/api/ai-hub/platform-quota-resets/codex",
        Some(&admin_auth),
        None,
        Some(json!({ "platform_key": "cursor", "platform_name": "Cursor" })),
    )
    .await;
    assert_eq!(mismatch, StatusCode::UNPROCESSABLE_ENTITY);

    let (bad_window, _) = send(
        &router,
        "POST",
        "/api/ai-hub/user-quotas",
        Some(&admin_auth),
        None,
        Some(json!({
            "platform_key": "codex",
            "account_name": "a1",
            "quota_windows": [{ "label": "5h", "usage_known": true }]
        })),
    )
    .await;
    assert_eq!(bad_window, StatusCode::UNPROCESSABLE_ENTITY);

    for sync_path in [
        "/api/ai-hub/user-quotas/agent-sync",
        "/api/ai-hub/quota-agent/sync",
    ] {
        let payload = json!({
            "provider": "codex",
            "windows": [{ "label": "5h", "used_percent": 10 }]
        });
        let (no_tok, _) = send(
            &router,
            "POST",
            sync_path,
            None,
            None,
            Some(payload.clone()),
        )
        .await;
        assert_eq!(no_tok, StatusCode::UNAUTHORIZED);

        let (bad_prefix, _) = send(
            &router,
            "POST",
            sync_path,
            Some("Bearer not-qsync-token"),
            None,
            Some(payload),
        )
        .await;
        assert_eq!(bad_prefix, StatusCode::UNAUTHORIZED);

        let (bad_windows, _) = send(
            &router,
            "POST",
            sync_path,
            Some("Bearer qsync_test_token_123"),
            None,
            Some(json!({ "provider": "codex", "windows": [] })),
        )
        .await;
        assert_eq!(bad_windows, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[test]
fn global_admin_claims_helper_recognizes_roles_and_scope() {
    let auth = test_auth();
    let admin_claims = auth
        .validate_session_token(&token_for(&auth, "1", &["ADMIN"], &[]))
        .unwrap();
    let owner_claims = auth
        .validate_session_token(&token_for(&auth, "2", &["owner"], &[]))
        .unwrap();
    let scope_claims = auth
        .validate_session_token(&token_for(&auth, "3", &["member"], &["ai_hub:admin"]))
        .unwrap();
    let member_claims = auth
        .validate_session_token(&token_for(&auth, "4", &["member"], &[]))
        .unwrap();

    assert!(is_global_admin(&admin_claims));
    assert!(is_global_admin(&owner_claims));
    assert!(is_global_admin(&scope_claims));
    assert!(!is_global_admin(&member_claims));
}

#[tokio::test]
async fn providers_combos_and_playground_enforce_auth_and_validation() {
    let (router, auth) = app();
    let member_tok = token_for(&auth, "u-member", &["member"], &[]);
    let admin_tok = token_for(&auth, "u-admin", &["admin"], &["ai_hub:admin"]);

    for (method, path, body) in [
        (
            "POST",
            "/api/ai-hub/providers",
            Some(json!({ "key": "x", "display_name": "X" })),
        ),
        ("POST", "/api/ai-hub/providers/seed-presets", None),
        (
            "PUT",
            "/api/ai-hub/providers/1",
            Some(json!({ "enabled": false })),
        ),
        ("DELETE", "/api/ai-hub/providers/1", None),
        ("GET", "/api/ai-hub/combos?workspace_id=1", None),
        (
            "POST",
            "/api/ai-hub/combos",
            Some(
                json!({ "workspace_id": 1, "name": "auto", "targets": ["gemini:gemini-2.5-flash"] }),
            ),
        ),
        (
            "PUT",
            "/api/ai-hub/combos/1",
            Some(json!({ "enabled": false })),
        ),
        ("DELETE", "/api/ai-hub/combos/1", None),
        (
            "POST",
            "/api/ai-hub/playground/chat",
            Some(json!({ "workspace_id": 1, "model": "gpt-4o-mini", "prompt": "hi" })),
        ),
    ] {
        let (unauth, _) = send(&router, method, path, None, None, body).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED, "{method} {path}");
    }

    let member_auth = format!("Bearer {member_tok}");
    for (method, path, body) in [
        (
            "POST",
            "/api/ai-hub/providers",
            Some(json!({ "key": "x", "display_name": "X" })),
        ),
        ("POST", "/api/ai-hub/providers/seed-presets", None),
        ("DELETE", "/api/ai-hub/providers/1", None),
    ] {
        let (forbidden, _) = send(&router, method, path, Some(&member_auth), None, body).await;
        assert_eq!(forbidden, StatusCode::FORBIDDEN, "{method} {path}");
    }

    let admin_auth = format!("Bearer {admin_tok}");
    let (bad_key, _) = send(
        &router,
        "POST",
        "/api/ai-hub/providers",
        Some(&admin_auth),
        None,
        Some(json!({ "key": "bad key!", "display_name": "Bad" })),
    )
    .await;
    assert_eq!(bad_key, StatusCode::UNPROCESSABLE_ENTITY);
}
