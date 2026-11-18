//! Unified credential reference validation, encryption, and resolution.
//!
//! Shared across [`crate::admin`] and [`crate::registry`] so `env://VAR`,
//! `secret://NAME`, and `secret://enc:v1:...` references are validated and
//! resolved identically everywhere without storing plaintext API keys in DB.

use core_auth::constant_time_eq;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Row};
use uuid::Uuid;

const ENC_V1_PREFIX: &str = "secret://enc:v1:";
const DEV_MASTER_FALLBACK: &str = "dev-ai-hub-secret-key-change-me";

/// Validated credential reference scheme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialScheme<'a> {
    Env(&'a str),
    Encrypted(&'a str),
    NamedSecret(&'a str),
}

fn is_valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_valid_secret_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 490
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '/'))
}

/// Validate a credential reference (`env://VAR`, `secret://NAME`, or `secret://enc:v1:...`).
pub fn validate_secret_ref(secret_ref: &str) -> Result<CredentialScheme<'_>, &'static str> {
    if secret_ref.len() > 500 {
        return Err("secret_ref exceeds maximum length");
    }
    if let Some(var) = secret_ref.strip_prefix("env://") {
        if !is_valid_env_name(var) {
            return Err("env:// reference must name a valid environment variable");
        }
        return Ok(CredentialScheme::Env(var));
    }
    if let Some(name) = secret_ref.strip_prefix("secret://") {
        if let Some(enc_body) = secret_ref.strip_prefix(ENC_V1_PREFIX) {
            let mut parts = enc_body.split(':');
            let (Some(nonce), Some(ct), Some(mac), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err("Invalid encrypted secret reference format");
            };
            if nonce.len() != 32 || ct.is_empty() || mac.len() != 64 {
                return Err("Invalid encrypted secret reference lengths");
            }
            return Ok(CredentialScheme::Encrypted(enc_body));
        }
        if !is_valid_secret_name(name) {
            return Err("secret:// reference must contain a valid secret name");
        }
        return Ok(CredentialScheme::NamedSecret(name));
    }
    Err("secret_ref must be a reference (env:// or secret://)")
}

/// Master key used for encrypting/decrypting stored `secret://` entries.
pub fn master_secret_key() -> Vec<u8> {
    for var in ["AI_HUB_SECRET_KEY", "AI_HUB_ENCRYPTION_KEY", "JWT_SECRET"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Sha256::digest(trimmed.as_bytes()).to_vec();
            }
        }
    }
    Sha256::digest(DEV_MASTER_FALLBACK.as_bytes()).to_vec()
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k_block[i];
        opad[i] ^= k_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_digest);
    outer.finalize().into()
}

fn xor_keystream(key: &[u8], nonce: &[u8], input: &[u8]) -> Vec<u8> {
    let enc_key = hmac_sha256(key, b"ai-hub-enc-v1");
    let mut out = Vec::with_capacity(input.len());
    for (block_idx, chunk) in input.chunks(32).enumerate() {
        let mut h = Sha256::new();
        h.update(enc_key);
        h.update(nonce);
        h.update((block_idx as u64).to_le_bytes());
        let mask = h.finalize();
        for (b, m) in chunk.iter().zip(mask.iter()) {
            out.push(b ^ m);
        }
    }
    out
}

/// Encrypt `plaintext` into an authenticated `secret://enc:v1:<nonce>:<ct>:<mac>` token.
pub fn encrypt_secret_with_key(plaintext: &str, master_key: &[u8]) -> Result<String, &'static str> {
    if plaintext.is_empty() {
        return Err("Secret value cannot be empty");
    }
    let nonce = *Uuid::new_v4().as_bytes();
    let ciphertext = xor_keystream(master_key, &nonce, plaintext.as_bytes());

    let mac_key = hmac_sha256(master_key, b"ai-hub-mac-v1");
    let mut mac_input = Vec::with_capacity(nonce.len() + ciphertext.len());
    mac_input.extend_from_slice(&nonce);
    mac_input.extend_from_slice(&ciphertext);
    let tag = hmac_sha256(&mac_key, &mac_input);

    Ok(format!(
        "{ENC_V1_PREFIX}{}:{}:{}",
        hex::encode(nonce),
        hex::encode(ciphertext),
        hex::encode(tag)
    ))
}

/// Encrypt `plaintext` using the configured process master key.
pub fn encrypt_secret(plaintext: &str) -> Result<String, &'static str> {
    encrypt_secret_with_key(plaintext, &master_secret_key())
}

/// Decrypt an authenticated `secret://enc:v1:...` reference using `master_key`.
pub fn decrypt_secret_with_key(secret_ref: &str, master_key: &[u8]) -> Option<String> {
    let body = secret_ref.strip_prefix(ENC_V1_PREFIX)?;
    let mut parts = body.split(':');
    let (Some(nonce_hex), Some(ct_hex), Some(mac_hex), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let nonce = hex::decode(nonce_hex).ok()?;
    let ciphertext = hex::decode(ct_hex).ok()?;
    let provided_tag = hex::decode(mac_hex).ok()?;
    if nonce.len() != 16 || ciphertext.is_empty() || provided_tag.len() != 32 {
        return None;
    }

    let mac_key = hmac_sha256(master_key, b"ai-hub-mac-v1");
    let mut mac_input = Vec::with_capacity(nonce.len() + ciphertext.len());
    mac_input.extend_from_slice(&nonce);
    mac_input.extend_from_slice(&ciphertext);
    let expected_tag = hmac_sha256(&mac_key, &mac_input);

    if !constant_time_eq(&expected_tag, &provided_tag) {
        return None;
    }

    let plain = xor_keystream(master_key, &nonce, &ciphertext);
    String::from_utf8(plain).ok().filter(|s| !s.is_empty())
}

fn normalize_secret_env_suffix(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn resolve_named_secret_from_env(name: &str) -> Option<String> {
    if let Ok(raw_json) = std::env::var("AI_HUB_SECRETS_JSON") {
        if let Ok(serde_json::Value::Object(map)) = serde_json::from_str(&raw_json) {
            if let Some(val) = map.get(name).and_then(|v| v.as_str()) {
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }

    let suffix = normalize_secret_env_suffix(name);
    for candidate in [
        format!("AI_HUB_SECRET_{suffix}"),
        format!("SECRET_{suffix}"),
    ] {
        if let Ok(val) = std::env::var(&candidate) {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }

    if is_valid_env_name(name) && name.bytes().all(|b| !b.is_ascii_lowercase()) {
        if let Ok(val) = std::env::var(name) {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

/// Synchronously resolve `env://VAR`, `secret://enc:v1:...`, or env-backed `secret://NAME`.
pub fn resolve_secret(secret_ref: &str) -> Option<String> {
    match validate_secret_ref(secret_ref).ok()? {
        CredentialScheme::Env(var) => std::env::var(var).ok().filter(|v| !v.is_empty()),
        CredentialScheme::Encrypted(_) => decrypt_secret_with_key(secret_ref, &master_secret_key()),
        CredentialScheme::NamedSecret(name) => resolve_named_secret_from_env(name),
    }
}

/// Resolve a credential reference including DB-backed encrypted `ai_hub_secrets`.
pub async fn resolve_secret_with_pool(pool: &PgPool, secret_ref: &str) -> Option<String> {
    if let Some(resolved) = resolve_secret(secret_ref) {
        return Some(resolved);
    }
    let Ok(CredentialScheme::NamedSecret(name)) = validate_secret_ref(secret_ref) else {
        return None;
    };
    let row = sqlx::query("SELECT encrypted_value FROM ai_hub_secrets WHERE name = $1 LIMIT 1")
        .bind(name)
        .fetch_optional(pool)
        .await
        .ok()??;
    let encrypted: String = row.get("encrypted_value");
    decrypt_secret_with_key(&encrypted, &master_secret_key())
}

/// Encrypt and store a named secret in `ai_hub_secrets`, returning `secret://<name>`.
pub async fn store_encrypted_secret(
    pool: &PgPool,
    name: &str,
    plaintext: &str,
) -> Result<String, String> {
    if !is_valid_secret_name(name) {
        return Err("Invalid secret name".to_string());
    }
    let encrypted = encrypt_secret(plaintext).map_err(str::to_string)?;
    sqlx::query(
        "INSERT INTO ai_hub_secrets (name, encrypted_value, created_at, updated_at) \
         VALUES ($1, $2, NOW(), NOW()) \
         ON CONFLICT (name) DO UPDATE SET encrypted_value = EXCLUDED.encrypted_value, updated_at = NOW()",
    )
    .bind(name)
    .bind(&encrypted)
    .execute(pool)
    .await
    .map_err(|e| format!("db error: {e}"))?;
    Ok(format!("secret://{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_env_and_secret_schemes() {
        assert_eq!(
            validate_secret_ref("env://OPENAI_API_KEY"),
            Ok(CredentialScheme::Env("OPENAI_API_KEY"))
        );
        assert_eq!(
            validate_secret_ref("secret://openai-prod"),
            Ok(CredentialScheme::NamedSecret("openai-prod"))
        );
        assert!(validate_secret_ref("sk-plaintext-leak").is_err());
        assert!(validate_secret_ref("env://").is_err());
        assert!(validate_secret_ref("env://1BAD").is_err());
        assert!(validate_secret_ref("secret://").is_err());
        assert!(validate_secret_ref("secret://bad space").is_err());
    }

    #[test]
    fn encrypts_and_decrypts_secrets_with_integrity_check() {
        let key = b"0123456789abcdef0123456789abcdef";
        let encrypted = encrypt_secret_with_key("sk-live-super-secret-value", key).unwrap();
        assert!(encrypted.starts_with(ENC_V1_PREFIX));
        assert!(validate_secret_ref(&encrypted).is_ok());

        let decrypted = decrypt_secret_with_key(&encrypted, key);
        assert_eq!(decrypted.as_deref(), Some("sk-live-super-secret-value"));

        // Wrong key fails authentication
        let wrong_key = b"fedcba9876543210fedcba9876543210";
        assert_eq!(decrypt_secret_with_key(&encrypted, wrong_key), None);

        // Tampered ciphertext fails MAC verification
        let mut tampered = encrypted.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == 'a' { 'b' } else { 'a' });
        assert_eq!(decrypt_secret_with_key(&tampered, key), None);
    }

    #[test]
    fn resolves_env_and_secret_schemes_from_environment() {
        std::env::set_var("AI_HUB_TEST_ENV_KEY", "val-env-123");
        std::env::set_var("AI_HUB_SECRET_MY_PROVIDER", "val-secret-456");
        std::env::set_var("AI_HUB_SECRETS_JSON", r#"{"json-provider":"val-json-789"}"#);

        assert_eq!(
            resolve_secret("env://AI_HUB_TEST_ENV_KEY").as_deref(),
            Some("val-env-123")
        );
        assert_eq!(
            resolve_secret("secret://my-provider").as_deref(),
            Some("val-secret-456")
        );
        assert_eq!(
            resolve_secret("secret://json-provider").as_deref(),
            Some("val-json-789")
        );
        assert_eq!(resolve_secret("sk-raw"), None);
    }
}
