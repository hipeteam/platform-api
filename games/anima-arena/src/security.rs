//! WebSocket origin allowlist guard and HMAC-signed realtime ticket helpers
//! backed by `core-auth` (`AuthService`, `constant_time_eq`).

use axum::{
    async_trait,
    extract::FromRequestParts,
    http::{header, request::Parts, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use core_auth::{constant_time_eq, AuthError, AuthService};
use serde_json::json;

pub const ANIMA_WS_SCOPE: &str = "anima:ws";
pub const ANIMA_TICKET_TTL_SECS: i64 = 60;

/// Verified identity extracted from a signed realtime WS ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedWsTicket {
    pub guest_id: String,
    pub room_id: String,
    pub auth_user_id: Option<String>,
    pub expires_at: i64,
}

/// Trim, lowercase and strip trailing `/` for origin comparisons.
pub fn normalize_origin(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn wildcard_parts(pattern: &str) -> Option<(&str, &str)> {
    let idx = pattern.find('*')?;
    Some((&pattern[..idx], &pattern[idx + 1..]))
}

/// Whether `origin` matches an entry in `allowed` (`CORS_ORIGINS`).
pub fn is_origin_allowed(origin: &str, allowed: &[String]) -> bool {
    let origin = normalize_origin(origin);
    allowed.iter().any(|entry| {
        let pattern = normalize_origin(entry);
        let Some((prefix, suffix)) = wildcard_parts(&pattern) else {
            return pattern == origin;
        };
        if !origin.starts_with(prefix) || !origin.ends_with(suffix) {
            return false;
        }
        if origin.len() < prefix.len() + suffix.len() {
            return false;
        }
        let substituted = &origin[prefix.len()..origin.len() - suffix.len()];
        if prefix.ends_with("://") {
            return !substituted.is_empty()
                && !substituted.contains('/')
                && !substituted.contains('?')
                && !substituted.contains('#');
        }
        true
    })
}

/// WebSocket upgrade origin check: non-browser clients without an `Origin` header
/// are allowed; browser upgrades must match `cors_origins`.
pub fn ws_origin_allowed(origin: Option<&HeaderValue>, allowed: &[String]) -> bool {
    match origin {
        None => true,
        Some(value) => value
            .to_str()
            .is_ok_and(|raw| is_origin_allowed(raw, allowed)),
    }
}

/// Trait implemented by router states that expose `cors_origins` for [`WsOriginGuard`].
pub trait HasCorsOrigins {
    fn cors_origins(&self) -> &[String];
}

/// Axum extractor that refuses WebSocket handshakes from disallowed browser `Origin`s.
pub struct WsOriginGuard;

#[async_trait]
impl<S> FromRequestParts<S> for WsOriginGuard
where
    S: HasCorsOrigins + Send + Sync,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if ws_origin_allowed(parts.headers.get(header::ORIGIN), state.cors_origins()) {
            return Ok(Self);
        }
        tracing::warn!(
            origin = ?parts.headers.get(header::ORIGIN),
            "Anima Arena WebSocket upgrade refused: origin not in cors_origins"
        );
        Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "WebSocket origin is not allowed" })),
        )
            .into_response())
    }
}

/// Sign a short-lived, room-scoped WS ticket using [`AuthService`].
pub fn sign_ws_ticket(
    auth: &AuthService,
    guest_id: &str,
    room_id: &str,
    auth_user_id: Option<&str>,
    ttl_secs: i64,
) -> Result<(String, i64), AuthError> {
    let ttl = ttl_secs.clamp(5, 3600);
    let mut scopes = vec![
        ANIMA_WS_SCOPE.to_string(),
        format!("room:{room_id}"),
        format!("guest:{guest_id}"),
        format!("ttl:{ttl}"),
    ];
    if let Some(uid) = auth_user_id {
        if !uid.trim().is_empty() {
            scopes.push(format!("auth_uid:{}", uid.trim()));
        }
    }
    let (token, _) = auth.issue_session_token(guest_id, None, None, &[], &scopes)?;
    let expires_at = Utc::now().timestamp_millis() + ttl * 1000;
    Ok((token, expires_at))
}

/// Validate a WS ticket against [`AuthService`], scope, TTL, and expected room.
pub fn validate_ws_ticket(
    auth: &AuthService,
    ticket: &str,
    expected_room: &str,
) -> Result<VerifiedWsTicket, (StatusCode, &'static str)> {
    let trimmed = ticket.trim();
    if trimmed.is_empty() {
        return Err((StatusCode::UNAUTHORIZED, "Realtime ticket is required"));
    }

    let claims = auth
        .validate_session_token(trimmed)
        .map_err(|err| match err {
            AuthError::TokenExpired => (StatusCode::FORBIDDEN, "Realtime ticket expired"),
            _ => (StatusCode::FORBIDDEN, "Invalid realtime ticket"),
        })?;

    if !claims.scopes.iter().any(|s| s == ANIMA_WS_SCOPE) {
        return Err((
            StatusCode::FORBIDDEN,
            "Ticket lacks required anima:ws scope",
        ));
    }

    let ttl_secs = claims
        .scopes
        .iter()
        .find_map(|s| s.strip_prefix("ttl:"))
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(ANIMA_TICKET_TTL_SECS)
        .clamp(1, 3600);

    let now = Utc::now().timestamp();
    let iat = claims.iat as i64;
    if iat > now + 5 || (now - iat) > ttl_secs {
        return Err((StatusCode::FORBIDDEN, "Realtime ticket expired"));
    }

    let ticket_room = claims
        .scopes
        .iter()
        .find_map(|s| s.strip_prefix("room:"))
        .unwrap_or("");
    if ticket_room.is_empty() || !constant_time_eq(ticket_room.as_bytes(), expected_room.as_bytes())
    {
        return Err((StatusCode::FORBIDDEN, "Ticket room mismatch"));
    }

    let scoped_guest = claims
        .scopes
        .iter()
        .find_map(|s| s.strip_prefix("guest:"))
        .unwrap_or(&claims.sub);
    if scoped_guest.is_empty() || !constant_time_eq(scoped_guest.as_bytes(), claims.sub.as_bytes())
    {
        return Err((StatusCode::FORBIDDEN, "Ticket subject mismatch"));
    }

    let auth_user_id = claims
        .scopes
        .iter()
        .find_map(|s| s.strip_prefix("auth_uid:"))
        .map(str::to_string)
        .filter(|s| !s.is_empty());

    Ok(VerifiedWsTicket {
        guest_id: claims.sub,
        room_id: ticket_room.to_string(),
        auth_user_id,
        expires_at: (iat + ttl_secs) * 1000,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_allowlist_checks_exact_and_subdomain_wildcards() {
        let allowed = vec![
            "http://localhost:3000".to_string(),
            "https://*.vercel.app".to_string(),
        ];
        assert!(ws_origin_allowed(None, &allowed));
        assert!(ws_origin_allowed(
            Some(&HeaderValue::from_static("http://localhost:3000/")),
            &allowed
        ));
        assert!(ws_origin_allowed(
            Some(&HeaderValue::from_static("https://preview-1.vercel.app")),
            &allowed
        ));
        assert!(!ws_origin_allowed(
            Some(&HeaderValue::from_static("https://evil.com")),
            &allowed
        ));
        assert!(!ws_origin_allowed(
            Some(&HeaderValue::from_static("https://evil.com/.vercel.app")),
            &allowed
        ));
    }

    #[test]
    fn ws_ticket_sign_validate_and_reject_tampering() {
        let auth = AuthService::new(b"jwt-secret-test-32bytes!!!!!!!", b"ticket-secret-32b!!");
        let (ticket, _exp) = sign_ws_ticket(&auth, "guest_1", "lobby", Some("user_1"), 60).unwrap();

        let verified = validate_ws_ticket(&auth, &ticket, "lobby").unwrap();
        assert_eq!(verified.guest_id, "guest_1");
        assert_eq!(verified.room_id, "lobby");
        assert_eq!(verified.auth_user_id.as_deref(), Some("user_1"));

        // Wrong room rejected
        assert!(validate_ws_ticket(&auth, &ticket, "other_room").is_err());

        // Tampered ticket rejected
        let mut tampered = ticket.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == 'a' { 'b' } else { 'a' });
        assert!(validate_ws_ticket(&auth, &tampered, "lobby").is_err());

        // Plain session JWT without anima:ws scope rejected
        let (plain_jwt, _) = auth
            .issue_session_token("guest_1", None, None, &[], &[])
            .unwrap();
        assert!(validate_ws_ticket(&auth, &plain_jwt, "lobby").is_err());
    }
}
