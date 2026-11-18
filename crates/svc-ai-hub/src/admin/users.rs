//! Admin endpoints for platform user CRUD, game reset, and user identities.

use crate::admin::{
    audit_global, db_error, fail, require_admin, AiHubAdminState, AuthenticatedAdmin,
};
use crate::repo::{self, CreateUserInput};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use core_auth::hash_password;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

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
    (2..=100).contains(&name.chars().count()) && !name.contains('<') && !name.contains('>')
}

fn is_valid_password(password: &str) -> bool {
    (8..=128).contains(&password.len())
        && password.chars().any(|c| c.is_ascii_alphabetic())
        && password.chars().any(|c| c.is_ascii_digit())
}

fn is_admin_role(role: &str) -> bool {
    role.eq_ignore_ascii_case("admin") || role.eq_ignore_ascii_case("owner")
}

#[derive(Debug, Deserialize)]
pub struct PaginationQuery {
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}

fn default_limit() -> i64 {
    50
}

pub async fn list_users(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<PaginationQuery>,
) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    let limit = query.limit.clamp(1, 200);
    let offset = query.offset.max(0);
    match repo::list_users(&state.pool, limit, offset).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct AdminUserCreateRequest {
    username: String,
    email: String,
    display_name: String,
    password: String,
    #[serde(default = "default_member_role")]
    role: String,
    #[serde(default)]
    permissions_json: Vec<String>,
}

fn default_member_role() -> String {
    "member".to_string()
}

pub async fn create_user(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<AdminUserCreateRequest>,
) -> Response {
    let username = body.username.trim().to_ascii_lowercase();
    let email = body.email.trim().to_ascii_lowercase();
    let display_name = normalize_display_name(&body.display_name);
    let role = body.role.trim().to_ascii_lowercase();

    if !(3..=32).contains(&username.len())
        || !username
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Username must be 3-32 lowercase letters, digits, or underscores",
        );
    }
    if !is_valid_email(&email) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid email address");
    }
    if !is_valid_display_name(&display_name) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Display name must be 2-100 characters without < or >",
        );
    }
    if !is_valid_password(&body.password) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Password must be 8-128 characters and include letters and digits",
        );
    }
    match repo::role_code_exists(&state.pool, &role).await {
        Ok(true) => {}
        Ok(false) => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("Invalid role '{role}'"),
            )
        }
        Err(err) => return db_error(err),
    }
    match repo::username_exists(&state.pool, &username).await {
        Ok(true) => return fail(StatusCode::CONFLICT, "Tên đăng nhập đã tồn tại."),
        Ok(false) => {}
        Err(err) => return db_error(err),
    }
    match repo::email_exists_other(&state.pool, &email, None).await {
        Ok(true) => return fail(StatusCode::CONFLICT, "Email đã tồn tại."),
        Ok(false) => {}
        Err(err) => return db_error(err),
    }

    let id = Uuid::new_v4().to_string();
    let password_hash = hash_password(&body.password);
    let input = CreateUserInput {
        id: &id,
        username: &username,
        email: &email,
        display_name: &display_name,
        password_hash: &password_hash,
        role: &role,
        permissions: &body.permissions_json,
    };
    match repo::create_user(&state.pool, &input).await {
        Ok(user) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_CREATED",
                "user",
                Some(user.id.clone()),
                json!({ "username": user.username, "role": user.role }),
            )
            .await;
            (StatusCode::CREATED, Json(user)).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Username or email already exists")
        }
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct AdminUserUpdateRequest {
    email: Option<String>,
    display_name: Option<String>,
    password: Option<String>,
    role: Option<String>,
    permissions_json: Option<Vec<String>>,
    is_active: Option<bool>,
}

pub async fn update_user(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path(user_id): Path<String>,
    Json(body): Json<AdminUserUpdateRequest>,
) -> Response {
    let (id, _, current_role, current_active) =
        match repo::get_user_raw(&state.pool, &user_id).await {
            Ok(Some(row)) => row,
            Ok(None) => return fail(StatusCode::NOT_FOUND, "Không tìm thấy người dùng."),
            Err(err) => return db_error(err),
        };

    let next_role = body.role.as_deref().map(|r| r.trim().to_ascii_lowercase());
    if let Some(ref role) = next_role {
        match repo::role_code_exists(&state.pool, role).await {
            Ok(true) => {}
            Ok(false) => {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    format!("Invalid role '{role}'"),
                )
            }
            Err(err) => return db_error(err),
        }
        if id == claims.sub && is_admin_role(&current_role) && !is_admin_role(role) {
            return fail(
                StatusCode::BAD_REQUEST,
                "Không thể hạ quyền admin của chính mình. Hãy yêu cầu admin khác thực hiện.",
            );
        }
        if is_admin_role(&current_role) && !is_admin_role(role) {
            match repo::count_other_active_admins(&state.pool, &id).await {
                Ok(0) => {
                    return fail(
                        StatusCode::BAD_REQUEST,
                        "Không thể hạ quyền admin cuối cùng. Hãy tạo admin khác trước.",
                    )
                }
                Ok(_) => {}
                Err(err) => return db_error(err),
            }
        }
    }

    if body.is_active == Some(false) && is_admin_role(&current_role) && current_active {
        match repo::count_other_active_admins(&state.pool, &id).await {
            Ok(0) => {
                return fail(
                    StatusCode::BAD_REQUEST,
                    "Không thể vô hiệu hóa admin cuối cùng. Hãy tạo admin khác trước.",
                )
            }
            Ok(_) => {}
            Err(err) => return db_error(err),
        }
    }

    let next_email = match body.email.as_deref().map(|e| e.trim().to_ascii_lowercase()) {
        Some(e) => {
            if !is_valid_email(&e) {
                return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid email address");
            }
            match repo::email_exists_other(&state.pool, &e, Some(&id)).await {
                Ok(true) => return fail(StatusCode::CONFLICT, "Email đã được sử dụng."),
                Ok(false) => {}
                Err(err) => return db_error(err),
            }
            Some(e)
        }
        None => None,
    };

    let next_display_name = match body.display_name.as_deref().map(normalize_display_name) {
        Some(n) => {
            if !is_valid_display_name(&n) {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Display name must be 2-100 characters without < or >",
                );
            }
            Some(n)
        }
        None => None,
    };

    let next_password_hash = match body
        .password
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(pwd) => {
            if !is_valid_password(pwd) {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Password must be 8-128 characters and include letters and digits",
                );
            }
            Some(hash_password(pwd))
        }
        None => None,
    };

    let role_changed = next_role.as_deref().is_some_and(|r| r != current_role);
    match repo::update_user(
        &state.pool,
        &id,
        next_email.as_deref(),
        next_display_name.as_deref(),
        next_password_hash.as_deref(),
        next_role.as_deref(),
        body.permissions_json.as_deref(),
        body.is_active,
    )
    .await
    {
        Ok(Some(user)) => {
            if role_changed {
                repo::revoke_user_sessions(&state.pool, &id).await;
            }
            audit_global(
                &state.pool,
                &claims,
                "USER_UPDATED",
                "user",
                Some(user.id.clone()),
                json!({ "role": user.role, "is_active": user.is_active, "role_changed": role_changed }),
            )
            .await;
            Json(user).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Không tìm thấy người dùng."),
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Email đã được sử dụng.")
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_user(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let (id, username, role, is_active) = match repo::get_user_raw(&state.pool, &user_id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Không tìm thấy người dùng."),
        Err(err) => return db_error(err),
    };
    if username.eq_ignore_ascii_case("admin") {
        return fail(
            StatusCode::BAD_REQUEST,
            "Không thể xóa tài khoản admin gốc.",
        );
    }
    if id == claims.sub {
        return fail(
            StatusCode::BAD_REQUEST,
            "Không thể tự xóa tài khoản đang đăng nhập.",
        );
    }
    if is_admin_role(&role) && is_active {
        match repo::count_other_active_admins(&state.pool, &id).await {
            Ok(0) => {
                return fail(
                    StatusCode::BAD_REQUEST,
                    "Không thể xóa admin cuối cùng. Hãy tạo admin khác trước.",
                )
            }
            Ok(_) => {}
            Err(err) => return db_error(err),
        }
    }
    match repo::delete_user(&state.pool, &id).await {
        Ok(true) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_DELETED",
                "user",
                Some(id),
                json!({ "username": username }),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Không tìm thấy người dùng."),
        Err(err) => db_error(err),
    }
}

pub async fn reset_user_game(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(user_id): Path<String>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match repo::reset_user_game(&state.pool, &user_id).await {
        Ok(Some(username)) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_GAME_RESET",
                "user",
                Some(user_id),
                json!({ "username": username }),
            )
            .await;
            Json(json!({
                "message": format!("Đã reset tiến trình game của {username} về trạng thái tân thủ.")
            }))
            .into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Không tìm thấy người chơi."),
        Err(err) => db_error(err),
    }
}
