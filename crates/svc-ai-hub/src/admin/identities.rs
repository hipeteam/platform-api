//! Admin endpoints for user identities (`/api/ai-hub/user-identities`).

use crate::admin::{
    audit_global, db_error, fail, require_admin, AiHubAdminState, AuthenticatedAdmin,
};
use crate::repo;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

pub async fn list_user_identities(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    match repo::list_user_identities(&state.pool).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct UserIdentityUpsertRequest {
    #[serde(default = "default_issuer")]
    issuer: String,
    subject: String,
    email: Option<String>,
    display_name: Option<String>,
    #[serde(default = "default_true")]
    is_active: bool,
}

fn default_issuer() -> String {
    "devnexus-rust".to_string()
}

fn default_true() -> bool {
    true
}

pub async fn create_user_identity(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<UserIdentityUpsertRequest>,
) -> Response {
    let subject = body.subject.trim();
    if subject.is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "subject is required");
    }
    match repo::upsert_user_identity(
        &state.pool,
        body.issuer.trim(),
        subject,
        body.email.as_deref().map(str::trim),
        body.display_name.as_deref().map(str::trim),
        body.is_active,
    )
    .await
    {
        Ok(row) => {
            audit_global(
                &state.pool,
                &claims,
                "USER_IDENTITY_UPSERTED",
                "user_identity",
                Some(row.id.to_string()),
                json!({ "subject": row.subject, "issuer": row.issuer }),
            )
            .await;
            (StatusCode::CREATED, Json(row)).into_response()
        }
        Err(err) => db_error(err),
    }
}
