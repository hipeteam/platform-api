pub mod rate_limit;
pub mod router;
pub mod store;

pub use core_common::constant_time_eq;
pub use rate_limit::LoginRateLimiter;
pub use router::{extract_session_token, router, AuthRouterState};
pub use store::AuthStore;

use base64::Engine;
use chrono::{Duration, Utc};
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use uuid::Uuid;

pub const HC_GAME_ID: &str = "bonkimals";
pub const HC_PROTOCOL_VERSION: u32 = 2;
pub const HC_TICKET_TTL_SECONDS: i64 = 120;
pub const SESSION_TTL_HOURS: i64 = 24;
pub const PBKDF2_ITERATIONS: u32 = 120_000;
/// Iteration count used when *hashing* new passwords. Kept in the range the
/// legacy Python backend accepts (100_000..=2_000_000) so hashes are cross-verifiable.
pub const PBKDF2_HASH_ITERATIONS: u32 = 600_000;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Invalid credentials")]
    InvalidCredentials,
    #[error("User not found")]
    UserNotFound,
    #[error("User inactive")]
    UserInactive,
    #[error("Token expired")]
    TokenExpired,
    #[error("Invalid token")]
    InvalidToken,
    #[error("Ticket invalid: {0}")]
    TicketInvalid(String),
    #[error("Ticket replayed")]
    TicketReplayed,
    #[error("Ticket expired")]
    TicketExpired,
    #[error("Wrong room")]
    WrongRoom,
    #[error("Wrong game")]
    WrongGame,
    #[error("Unsupported version")]
    UnsupportedVersion,
    #[error("Token generation error: {0}")]
    TokenGeneration(String),
    #[error("Database error: {0}")]
    Database(#[from] core_db::DbError),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub type AuthResult<T> = Result<T, AuthError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionClaims {
    pub sub: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub roles: Vec<String>,
    pub scopes: Vec<String>,
    pub exp: usize,
    pub iat: usize,
    #[serde(default)]
    pub jti: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BmRoomClaims {
    pub sub: String,
    pub room_code: String,
    pub player_id: String,
    pub exp: usize,
    pub iat: usize,
    pub is_guest: bool,
}

/// Hash a session token using SHA-256 hex for persisted session lookup/revocation.
pub fn hash_token_sha256(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

/// Hash a plaintext password into the shared `pbkdf2_sha256$<iterations>$<salt>$<digest>`
/// format used by both the Rust and legacy Python backends.
pub fn hash_password(password: &str) -> String {
    let salt = Uuid::new_v4();
    let mut actual = [0u8; 32];
    pbkdf2::pbkdf2::<Hmac<Sha256>>(
        password.as_bytes(),
        salt.as_bytes(),
        PBKDF2_HASH_ITERATIONS,
        &mut actual,
    )
    .expect("pbkdf2 is infallible");
    format!(
        "pbkdf2_sha256${}${}${}",
        PBKDF2_HASH_ITERATIONS,
        hex::encode(salt.as_bytes()),
        hex::encode(actual)
    )
}

/// Seed an initial administrator account idempotently when
/// `ADMIN_SEED_USERNAME` and `ADMIN_SEED_PASSWORD` are configured.
pub async fn seed_admin_if_configured(db: &core_db::DbPool) -> Result<(), String> {
    let username = std::env::var("ADMIN_SEED_USERNAME")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let password = std::env::var("ADMIN_SEED_PASSWORD").unwrap_or_default();

    if username.is_empty() || password.is_empty() {
        return Ok(());
    }
    if username.len() < 3 || username.len() > 32 {
        return Err("ADMIN_SEED_USERNAME must be 3-32 characters".to_string());
    }
    if password.len() < 8 {
        return Err("ADMIN_SEED_PASSWORD must be at least 8 characters".to_string());
    }

    match db.find_user_by_identifier(&username).await {
        Ok(Some(_)) => {
            tracing::info!("Admin seed account '{}' already exists; skipping", username);
            return Ok(());
        }
        Ok(None) => {}
        Err(err) => return Err(format!("Failed checking admin seed user: {err}")),
    }

    let email = std::env::var("ADMIN_SEED_EMAIL")
        .ok()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{username}@admin.local"));
    let id = Uuid::new_v4().to_string();
    let password_hash = hash_password(&password);

    match db
        .create_user(
            &id,
            &username,
            &email,
            "Administrator",
            &password_hash,
            "admin",
        )
        .await
    {
        Ok(_) | Err(core_db::DbError::Conflict(_)) => {
            tracing::info!("Admin seed account '{}' ensured", username);
            Ok(())
        }
        Err(err) => Err(format!("Failed seeding admin user: {err}")),
    }
}

pub struct AuthService {
    jwt_secret: Vec<u8>,
    ticket_secret: Vec<u8>,
    session_ttl_hours: i64,
}

impl AuthService {
    pub fn new(jwt_secret: impl Into<Vec<u8>>, ticket_secret: impl Into<Vec<u8>>) -> Self {
        Self {
            jwt_secret: jwt_secret.into(),
            ticket_secret: ticket_secret.into(),
            session_ttl_hours: SESSION_TTL_HOURS,
        }
    }

    /// Construct from [`core_common::EnvConfig`] so `JWT_SECRET` and
    /// `BONKIMALS_TICKET_SECRET` always come from a single source of truth.
    pub fn from_env() -> Self {
        let cfg = core_common::EnvConfig::from_env();
        Self::from_config(&cfg)
    }

    pub fn from_config(cfg: &core_common::EnvConfig) -> Self {
        Self::new(
            cfg.jwt_secret.as_bytes().to_vec(),
            cfg.ticket_secret.as_bytes().to_vec(),
        )
    }

    pub fn session_ttl_hours(&self) -> i64 {
        self.session_ttl_hours
    }

    pub fn issue_session_token(
        &self,
        subject: &str,
        email: Option<&str>,
        display_name: Option<&str>,
        roles: &[String],
        scopes: &[String],
    ) -> AuthResult<(String, i64)> {
        let now = Utc::now();
        let exp = now + Duration::hours(self.session_ttl_hours);
        let claims = SessionClaims {
            sub: subject.to_string(),
            email: email.map(|s| s.to_string()),
            name: display_name.map(|s| s.to_string()),
            roles: roles.to_vec(),
            scopes: scopes.to_vec(),
            exp: exp.timestamp() as usize,
            iat: now.timestamp() as usize,
            jti: Some(Uuid::new_v4().to_string()),
        };

        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(&self.jwt_secret),
        )
        .map_err(|e| AuthError::TokenGeneration(e.to_string()))?;

        Ok((token, self.session_ttl_hours * 3600))
    }

    pub fn validate_session_token(&self, token: &str) -> AuthResult<SessionClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.validate_exp = true;

        decode::<SessionClaims>(
            token,
            &DecodingKey::from_secret(&self.jwt_secret),
            &validation,
        )
        .map(|d| d.claims)
        .map_err(|e| match e.kind() {
            jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthError::TokenExpired,
            _ => AuthError::InvalidToken,
        })
    }

    pub fn issue_bm_room_token(
        &self,
        player_id: Uuid,
        room_code: &str,
        is_guest: bool,
    ) -> AuthResult<(String, i64)> {
        let now = Utc::now();
        let exp = now + Duration::hours(SESSION_TTL_HOURS);
        let claims = BmRoomClaims {
            sub: player_id.to_string(),
            room_code: room_code.to_string(),
            player_id: player_id.to_string(),
            exp: exp.timestamp() as usize,
            iat: now.timestamp() as usize,
            is_guest,
        };

        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(&self.jwt_secret),
        )
        .map_err(|e| AuthError::TokenGeneration(e.to_string()))?;

        Ok((token, SESSION_TTL_HOURS * 3600))
    }

    pub fn validate_bm_room_token(&self, token: &str) -> AuthResult<BmRoomClaims> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.validate_exp = true;

        decode::<BmRoomClaims>(
            token,
            &DecodingKey::from_secret(&self.jwt_secret),
            &validation,
        )
        .map(|d| d.claims)
        .map_err(|e| match e.kind() {
            jsonwebtoken::errors::ErrorKind::ExpiredSignature => AuthError::TokenExpired,
            _ => AuthError::InvalidToken,
        })
    }

    pub fn verify_password(password: &str, stored_hash: &str) -> bool {
        if let Some(hash_body) = stored_hash.strip_prefix("pbkdf2_sha256$") {
            Self::verify_pbkdf2_sha256(password, hash_body)
        } else if let Some(hash_body) = stored_hash.strip_prefix("pbkdf2$") {
            Self::verify_legacy_pbkdf2(password, hash_body)
        } else {
            false
        }
    }

    fn verify_pbkdf2_sha256(password: &str, stored: &str) -> bool {
        let parts: Vec<&str> = stored.splitn(3, '$').collect();
        if parts.len() != 3 {
            return false;
        }
        let Ok(iterations) = parts[0].parse::<u32>() else {
            return false;
        };
        if !(10_000..=5_000_000).contains(&iterations) {
            return false;
        }
        let salt_hex = parts[1];
        let expected_hex = parts[2];

        let Ok(salt) = hex::decode(salt_hex) else {
            return false;
        };
        let Ok(expected) = hex::decode(expected_hex) else {
            return false;
        };
        if expected.len() != 32 {
            return false;
        }

        let mut actual = [0u8; 32];
        pbkdf2::pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, iterations, &mut actual)
            .expect("pbkdf2 is infallible");

        constant_time_eq(actual.as_slice(), expected.as_slice())
    }

    fn verify_legacy_pbkdf2(password: &str, stored: &str) -> bool {
        let parts: Vec<&str> = stored.split('$').collect();
        if parts.len() != 2 {
            return false;
        }
        let salt_hex = parts[0];
        let expected_hex = parts[1];

        let Ok(salt) = hex::decode(salt_hex) else {
            return false;
        };
        let Ok(expected) = hex::decode(expected_hex) else {
            return false;
        };
        if expected.len() != 32 {
            return false;
        }

        let mut actual = [0u8; 32];
        pbkdf2::pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut actual)
            .expect("pbkdf2 is infallible");

        constant_time_eq(actual.as_slice(), expected.as_slice())
    }

    fn b64url_encode(data: &[u8]) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
    }

    fn b64url_decode(data: &str) -> Option<Vec<u8>> {
        base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(data)
            .ok()
    }

    fn sign_ticket_payload(&self, payload_json: &str) -> AuthResult<String> {
        let body = Self::b64url_encode(payload_json.as_bytes());
        let mut mac = HmacSha256::new_from_slice(&self.ticket_secret)
            .map_err(|e| AuthError::TokenGeneration(e.to_string()))?;
        mac.update(body.as_bytes());
        let sig = mac.finalize().into_bytes();
        Ok(format!("{}.{}", body, Self::b64url_encode(&sig)))
    }

    pub async fn issue_ticket(
        &self,
        db: &core_db::DbPool,
        subject_id: &str,
        room_id: &str,
        room_code: &str,
    ) -> AuthResult<(String, i64)> {
        let now = Utc::now();
        let expires_at = now + Duration::seconds(HC_TICKET_TTL_SECONDS);
        let nonce = Uuid::new_v4().to_string() + &Uuid::new_v4().to_string()[..8];

        let payload = serde_json::json!({
            "sub": subject_id,
            "playerId": subject_id,
            "roomId": room_id,
            "roomCode": room_code,
            "gameId": HC_GAME_ID,
            "v": HC_PROTOCOL_VERSION,
            "protocolVersion": HC_PROTOCOL_VERSION,
            "nonce": nonce,
            "ticketId": nonce,
            "exp": (expires_at.timestamp() * 1000),
            "expiresAt": (expires_at.timestamp() * 1000),
            "iat": (now.timestamp() * 1000),
        });

        let payload_json = serde_json::to_string(&payload)?;
        let token = self.sign_ticket_payload(&payload_json)?;

        db.issue_ticket(&nonce, room_id, subject_id, expires_at)
            .await?;

        Ok((token, HC_TICKET_TTL_SECONDS))
    }

    pub async fn verify_and_consume_ticket(
        &self,
        db: &core_db::DbPool,
        token: &str,
        expected_room: &str,
    ) -> AuthResult<HashMap<String, serde_json::Value>> {
        let parts: Vec<&str> = token.splitn(2, '.').collect();
        if parts.len() != 2 {
            return Err(AuthError::TicketInvalid("INVALID_TICKET".into()));
        }

        let body = parts[0];
        let sig_part = parts[1];

        let mut mac = HmacSha256::new_from_slice(&self.ticket_secret)
            .map_err(|e| AuthError::TokenGeneration(e.to_string()))?;
        mac.update(body.as_bytes());
        let expected_sig = mac.finalize().into_bytes();

        let provided_sig = Self::b64url_decode(sig_part)
            .ok_or_else(|| AuthError::TicketInvalid("INVALID_TICKET".into()))?;

        if !constant_time_eq(expected_sig.as_slice(), provided_sig.as_slice()) {
            return Err(AuthError::TicketInvalid("INVALID_TICKET".into()));
        }

        let payload_bytes = Self::b64url_decode(body)
            .ok_or_else(|| AuthError::TicketInvalid("INVALID_TICKET".into()))?;
        let payload: serde_json::Value = serde_json::from_slice(&payload_bytes)?;

        let game_id = payload.get("gameId").and_then(|v| v.as_str()).unwrap_or("");
        if game_id != HC_GAME_ID {
            return Err(AuthError::WrongGame);
        }

        let version = payload.get("v").and_then(|v| v.as_u64()).unwrap_or(0);
        if version as u32 != HC_PROTOCOL_VERSION {
            return Err(AuthError::UnsupportedVersion);
        }

        let room_id = payload.get("roomId").and_then(|v| v.as_str()).unwrap_or("");
        let room_code = payload
            .get("roomCode")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let expected_norm = expected_room.trim().to_uppercase();

        if expected_room != room_id && expected_norm != room_code.to_uppercase() {
            return Err(AuthError::WrongRoom);
        }

        let sub = payload.get("sub").and_then(|v| v.as_str()).unwrap_or("");
        let nonce = payload.get("nonce").and_then(|v| v.as_str()).unwrap_or("");
        let exp_ms = payload.get("exp").and_then(|v| v.as_i64()).unwrap_or(0);

        if sub.is_empty() || nonce.is_empty() {
            return Err(AuthError::TicketInvalid("INVALID_TICKET".into()));
        }

        let now = Utc::now();
        let exp_dt = chrono::DateTime::from_timestamp_millis(exp_ms).unwrap_or(now);
        if exp_dt <= now {
            let consumed = db.consume_ticket(nonce, room_id, sub, now).await?;
            if consumed {
                return Err(AuthError::TicketReplayed);
            }
            return Err(AuthError::TicketExpired);
        }

        let consumed = db.consume_ticket(nonce, room_id, sub, now).await?;
        if !consumed {
            return Err(AuthError::TicketReplayed);
        }

        let mut result = HashMap::new();
        if let Some(obj) = payload.as_object() {
            for (k, v) in obj {
                result.insert(k.clone(), v.clone());
            }
        }

        Ok(result)
    }

    pub async fn cleanup_expired_nonces(&self, db: &core_db::DbPool) -> AuthResult<u64> {
        let cutoff = Utc::now() - Duration::hours(24);
        let count = db.cleanup_expired_nonces(cutoff).await?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn test_auth_service() -> AuthService {
        AuthService::new(
            b"test-jwt-secret-min-32-bytes!!",
            b"test-ticket-secret-32-bytes!!",
        )
    }

    #[test]
    fn test_jwt_issue_and_validate() {
        let svc = test_auth_service();
        let (token, expires_in) = svc
            .issue_session_token(
                "user-123",
                Some("a@b.com"),
                Some("Alice"),
                &["member".into()],
                &[],
            )
            .unwrap();
        assert_eq!(expires_in, 24 * 3600);
        let claims = svc.validate_session_token(&token).unwrap();
        assert_eq!(claims.sub, "user-123");
        assert_eq!(claims.email.as_deref(), Some("a@b.com"));
        assert_eq!(claims.name.as_deref(), Some("Alice"));
        assert_eq!(claims.roles, vec!["member".to_string()]);
        assert!(claims.jti.is_some());
    }

    #[test]
    fn test_jwt_invalid_token_rejected() {
        let svc = test_auth_service();
        assert!(svc.validate_session_token("not.a.valid.token").is_err());
    }

    #[test]
    fn test_jwt_wrong_secret_rejected() {
        let svc1 = AuthService::new(
            b"secret-one-min-32-bytes!!!!!",
            b"ticket-one-32-bytes!!!!!!",
        );
        let svc2 = AuthService::new(
            b"secret-two-min-32-bytes!!!!!",
            b"ticket-two-32-bytes!!!!!!",
        );
        let (token, _) = svc1
            .issue_session_token("u1", None, None, &[], &[])
            .unwrap();
        assert!(svc2.validate_session_token(&token).is_err());
    }

    #[test]
    fn test_auth_service_from_env_matches_env_config_secret() {
        let cfg = core_common::EnvConfig::from_env();
        let svc_from_env = AuthService::from_env();
        let svc_from_cfg = AuthService::from_config(&cfg);
        let (tok, _) = svc_from_env
            .issue_session_token("u1", None, None, &["member".into()], &[])
            .unwrap();
        let claims = svc_from_cfg.validate_session_token(&tok).unwrap();
        assert_eq!(claims.sub, "u1");
    }

    #[test]
    fn test_bm_room_token_issue_and_validate() {
        let svc = test_auth_service();
        let player_id = Uuid::new_v4();
        let (token, expires_in) = svc.issue_bm_room_token(player_id, "ABC123", false).unwrap();
        assert_eq!(expires_in, 24 * 3600);
        let claims = svc.validate_bm_room_token(&token).unwrap();
        assert_eq!(claims.player_id, player_id.to_string());
        assert_eq!(claims.room_code, "ABC123");
        assert!(!claims.is_guest);
    }

    #[test]
    fn test_password_verify_pbkdf2() {
        let password = "correct-horse-battery-staple";
        let salt_bytes = [0xab; 16];
        let salt_hex = hex::encode(salt_bytes);
        let mut actual = [0u8; 32];
        pbkdf2::pbkdf2::<Hmac<Sha256>>(
            password.as_bytes(),
            &salt_bytes,
            PBKDF2_ITERATIONS,
            &mut actual,
        )
        .unwrap();
        let hash_hex = hex::encode(actual);
        let stored = format!(
            "pbkdf2_sha256${}${}${}",
            PBKDF2_ITERATIONS, salt_hex, hash_hex
        );
        assert!(AuthService::verify_password(password, &stored));
        assert!(!AuthService::verify_password("wrong-password", &stored));
    }

    #[test]
    fn test_password_verify_legacy() {
        let password = "test-password";
        let salt = hex::encode([0xcd; 16]);
        let mut actual = [0u8; 32];
        pbkdf2::pbkdf2::<Hmac<Sha256>>(
            password.as_bytes(),
            &[0xcd; 16],
            PBKDF2_ITERATIONS,
            &mut actual,
        )
        .unwrap();
        let legacy = format!("pbkdf2${}${}", salt, hex::encode(actual));
        assert!(AuthService::verify_password(password, &legacy));
        assert!(!AuthService::verify_password("nope", &legacy));
    }

    #[test]
    fn test_password_verify_invalid_format() {
        assert!(!AuthService::verify_password("x", "not-a-valid-hash"));
        assert!(!AuthService::verify_password(
            "x",
            "pbkdf2_sha256$onlytwo$parts"
        ));
        assert!(!AuthService::verify_password(
            "x",
            "pbkdf2_sha256$baditer$0011$2233"
        ));
    }

    #[test]
    fn test_hash_password_roundtrip_and_format() {
        let hash = hash_password("correct-horse-battery-staple");
        assert!(
            hash.starts_with("pbkdf2_sha256$600000$"),
            "unexpected hash format: {hash}"
        );
        assert!(AuthService::verify_password(
            "correct-horse-battery-staple",
            &hash
        ));
        assert!(!AuthService::verify_password("wrong-password", &hash));
    }

    #[test]
    fn test_hash_password_cross_verifies_python_style_hash() {
        let password = "cross-language-secret";
        let salt = [0x42u8; 16];
        let mut digest = [0u8; 32];
        pbkdf2::pbkdf2::<Hmac<Sha256>>(
            password.as_bytes(),
            &salt,
            PBKDF2_HASH_ITERATIONS,
            &mut digest,
        )
        .unwrap();
        let stored = format!(
            "pbkdf2_sha256${}${}${}",
            PBKDF2_HASH_ITERATIONS,
            hex::encode(salt),
            hex::encode(digest)
        );
        assert!(AuthService::verify_password(password, &stored));
        assert!(!AuthService::verify_password("nope", &stored));
    }

    #[test]
    fn test_constant_time_eq_and_hash_token_sha256() {
        assert!(constant_time_eq(b"otp-998877", b"otp-998877"));
        assert!(!constant_time_eq(b"otp-998877", b"otp-998878"));
        assert!(!constant_time_eq(b"short", b"longer-slice"));

        let h1 = hash_token_sha256("token-a");
        let h2 = hash_token_sha256("token-b");
        assert_eq!(h1.len(), 64);
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_ticket_sign_and_tamper_detection() {
        let svc = test_auth_service();
        let payload = serde_json::json!({"sub": "u1", "roomId": "r1", "roomCode": "ABC"});
        let payload_json = serde_json::to_string(&payload).unwrap();
        let token = svc.sign_ticket_payload(&payload_json).unwrap();
        let parts: Vec<&str> = token.splitn(2, '.').collect();
        assert_eq!(parts.len(), 2, "token must have body.signature");

        let tampered = format!("{}x", token);
        let tampered_parts: Vec<&str> = tampered.splitn(2, '.').collect();
        let mut mac = HmacSha256::new_from_slice(&svc.ticket_secret).unwrap();
        mac.update(tampered_parts[0].as_bytes());
        let expected_sig = mac.finalize().into_bytes();
        let provided_sig = AuthService::b64url_decode(tampered_parts[1]).unwrap();
        assert!(!constant_time_eq(
            expected_sig.as_slice(),
            provided_sig.as_slice()
        ));
    }
}
