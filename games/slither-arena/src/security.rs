//! WebSocket origin allowlist guard and HMAC-signed scoped ticket helpers
//! for Slither Arena backed by `core-auth` (`AuthService`, `constant_time_eq`).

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

use crate::authority::normalize_skin_id;

pub const SLITHER_WS_SCOPE: &str = "slither:ws";
pub const SLITHER_TICKET_TTL_SECS: i64 = 300;

/// Verified identity and cosmetic binding extracted from a signed WS ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedSlitherTicket {
    pub player_id: String,
    pub room_id: String,
    pub skin_id: String,
    pub expires_at: i64,
}

/// Trim, lowercase, and strip trailing `/` for origin comparisons.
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
            "Slither Arena WebSocket upgrade refused: origin not in cors_origins"
        );
        Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "WebSocket origin is not allowed" })),
        )
            .into_response())
    }
}

/// Sign a short-lived, room- and skin-scoped WS ticket using [`AuthService`].
pub fn sign_slither_ticket(
    auth: &AuthService,
    player_id: &str,
    room_id: &str,
    skin_id: &str,
    ttl_secs: i64,
) -> Result<(String, i64), AuthError> {
    let ttl = ttl_secs.clamp(5, 3600);
    let clean_skin = normalize_skin_id(skin_id);
    let scopes = vec![
        SLITHER_WS_SCOPE.to_string(),
        format!("room:{room_id}"),
        format!("player:{player_id}"),
        format!("skin:{clean_skin}"),
        format!("ttl:{ttl}"),
    ];
    let (token, _) = auth.issue_session_token(player_id, None, None, &[], &scopes)?;
    let expires_at = Utc::now().timestamp_millis() + ttl * 1000;
    Ok((token, expires_at))
}

fn find_scope_value<'a>(scopes: &'a [String], prefix: &str) -> Option<&'a str> {
    scopes.iter().find_map(|s| s.strip_prefix(prefix))
}

/// Validate a Slither WS ticket against [`AuthService`], scope, TTL, and expected room
/// using constant-time string comparisons.
pub fn validate_slither_ticket(
    auth: &AuthService,
    ticket: &str,
    expected_room: &str,
) -> Result<VerifiedSlitherTicket, (StatusCode, &'static str)> {
    let trimmed = ticket.trim();
    if trimmed.is_empty() {
        return Err((StatusCode::UNAUTHORIZED, "Connection ticket is required"));
    }

    let claims = auth
        .validate_session_token(trimmed)
        .map_err(|_| (StatusCode::FORBIDDEN, "Invalid or expired ticket"))?;

    if !claims
        .scopes
        .iter()
        .any(|s| constant_time_eq(s.as_bytes(), SLITHER_WS_SCOPE.as_bytes()))
    {
        return Err((StatusCode::FORBIDDEN, "Ticket lacks slither:ws scope"));
    }

    let token_room = find_scope_value(&claims.scopes, "room:")
        .ok_or((StatusCode::FORBIDDEN, "Ticket missing room scope"))?;
    if !constant_time_eq(token_room.as_bytes(), expected_room.as_bytes()) {
        return Err((StatusCode::FORBIDDEN, "Ticket room mismatch"));
    }

    let bound_player = find_scope_value(&claims.scopes, "player:")
        .ok_or((StatusCode::FORBIDDEN, "Ticket missing player scope"))?;
    if bound_player.is_empty() || !constant_time_eq(bound_player.as_bytes(), claims.sub.as_bytes())
    {
        return Err((StatusCode::FORBIDDEN, "Ticket player mismatch"));
    }

    let ttl = find_scope_value(&claims.scopes, "ttl:")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(SLITHER_TICKET_TTL_SECS)
        .clamp(5, 3600);
    let issued_at = i64::try_from(claims.iat).unwrap_or(0);
    let expires_secs = issued_at.saturating_add(ttl);
    let now_secs = Utc::now().timestamp();
    if expires_secs < now_secs {
        return Err((StatusCode::FORBIDDEN, "Ticket has expired"));
    }

    let skin_id = find_scope_value(&claims.scopes, "skin:")
        .map(normalize_skin_id)
        .unwrap_or_else(|| "gold".to_string());

    Ok(VerifiedSlitherTicket {
        player_id: bound_player.to_string(),
        room_id: token_room.to_string(),
        skin_id,
        expires_at: expires_secs.saturating_mul(1000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_auth() -> AuthService {
        AuthService::new(
            "slither-jwt-secret-min-32-bytes-len!!",
            "slither-ticket-secret-min-32-bytes!",
        )
    }

    #[test]
    fn ticket_roundtrip_and_tamper_resistance() {
        let auth = test_auth();
        let (ticket, _) =
            sign_slither_ticket(&auth, "player-1", "default-arena", "neon_cyber", 300)
                .expect("sign ticket");

        let ok = validate_slither_ticket(&auth, &ticket, "default-arena").expect("valid");
        assert_eq!(ok.player_id, "player-1");
        assert_eq!(ok.room_id, "default-arena");
        assert_eq!(ok.skin_id, "neon_cyber");

        // Wrong room rejected
        assert_eq!(
            validate_slither_ticket(&auth, &ticket, "other-arena")
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );

        // Tampered token rejected
        let mut tampered = ticket.clone();
        let last = if tampered.ends_with('a') { 'b' } else { 'a' };
        tampered.pop();
        tampered.push(last);
        assert_eq!(
            validate_slither_ticket(&auth, &tampered, "default-arena")
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );

        // Regular session JWT rejected
        let (plain_jwt, _) = auth
            .issue_session_token("player-1", None, None, &[], &["user".to_string()])
            .expect("plain jwt");
        assert_eq!(
            validate_slither_ticket(&auth, &plain_jwt, "default-arena")
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );
    }

    #[test]
    fn origin_allowlist_validates_origins() {
        let allowed = vec![
            "https://arena.example.com".to_string(),
            "https://*.devnexus.local".to_string(),
        ];
        assert!(is_origin_allowed("https://arena.example.com/", &allowed));
        assert!(is_origin_allowed("https://play.devnexus.local", &allowed));
        assert!(!is_origin_allowed("https://evil.com", &allowed));
        assert!(ws_origin_allowed(None, &allowed));
    }
}
