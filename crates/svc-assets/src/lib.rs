//! svc-assets: Cloudflare R2 heavy-asset admin API (`/api/admin/assets/*`).
//!
//! Talks to R2 via its S3-compatible API using `reqwest` + AWS Signature V4
//! (no extra S3 SDK dependency). R2 credentials live only in server env and are
//! never returned to the client.

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use core_auth::{extract_session_token, AuthService};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tracing::warn;

type HmacSha256 = Hmac<Sha256>;

const R2_REGION: &str = "auto";
const R2_SERVICE: &str = "s3";
const QUOTA_WARN_GB: f64 = 8.5;
const QUOTA_TOTAL_GB: f64 = 10.0;

/// Shared state for the assets admin router.
#[derive(Clone)]
pub struct AssetsState {
    pub auth: Arc<AuthService>,
}

impl AssetsState {
    pub fn new(auth: Arc<AuthService>) -> Self {
        Self { auth }
    }
}

fn r2_env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("missing R2 env var: {name}"))
}

fn r2_account_id() -> Result<String, String> {
    r2_env("R2_ACCOUNT_ID")
}
fn r2_access_key() -> Result<String, String> {
    r2_env("R2_ACCESS_KEY_ID")
}
fn r2_secret_key() -> Result<String, String> {
    r2_env("R2_SECRET_ACCESS_KEY")
}
fn r2_bucket() -> Result<String, String> {
    r2_env("R2_BUCKET_NAME")
}
fn r2_endpoint() -> Result<String, String> {
    Ok(format!(
        "https://{}.r2.cloudflarestorage.com",
        r2_account_id()?
    ))
}
/// Compact HTTP error wrapper.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "detail": self.1 }))).into_response()
    }
}

/// Any valid session (`Authorization: Bearer` or session cookie).
fn require_identity(
    state: &AssetsState,
    headers: &HeaderMap,
) -> Result<core_auth::SessionClaims, ApiError> {
    let token = extract_session_token(headers)
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Not authenticated".to_string()))?;
    state.auth.validate_session_token(&token).map_err(|_| {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "Invalid or expired token".to_string(),
        )
    })
}

/// Global admin/owner session.
fn require_admin(
    state: &AssetsState,
    headers: &HeaderMap,
) -> Result<core_auth::SessionClaims, ApiError> {
    let claims = require_identity(state, headers)?;
    let is_admin = claims
        .roles
        .iter()
        .any(|r| r.eq_ignore_ascii_case("admin") || r.eq_ignore_ascii_case("owner"))
        || claims.scopes.iter().any(|s| s == "ai_hub:admin");
    if !is_admin {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Admin role required".to_string(),
        ));
    }
    Ok(claims)
}

// ---------- AWS Signature V4 ----------

fn sign(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC key length is valid");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data).as_slice())
}

fn amz_date() -> String {
    let now = Utc::now();
    now.format("%Y%m%dT%H%M%SZ").to_string()
}

fn date_stamp() -> String {
    let now = Utc::now();
    now.format("%Y%m%d").to_string()
}

fn sigv4_headers(
    method: &str,
    uri: &str,
    query: &str,
    headers: &mut Vec<(String, String)>,
    body_hash: &str,
) -> Result<Vec<(String, String)>, String> {
    let _ = query;
    let access_key = r2_access_key()?;
    let secret_key = r2_secret_key()?;

    let amz_date = amz_date();
    let date_stamp = date_stamp();

    headers.push((
        "host".to_string(),
        r2_account_id()? + ".r2.cloudflarestorage.com",
    ));
    headers.push(("x-amz-content-sha256".to_string(), body_hash.to_string()));
    headers.push(("x-amz-date".to_string(), amz_date.clone()));

    let mut sorted: Vec<(String, String)> = headers.clone();
    sorted.sort_by_key(|a| a.0.to_lowercase());
    let signed_headers: String = sorted
        .iter()
        .map(|(k, _)| k.to_lowercase())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers: String = sorted
        .iter()
        .map(|(k, v)| format!("{}:{}", k.to_lowercase(), v))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    let canonical_request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        method, uri, query, canonical_headers, signed_headers, body_hash
    );
    let credential_scope = format!("{date_stamp}/{R2_REGION}/{R2_SERVICE}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = sign(
        format!("AWS4{secret_key}").as_bytes(),
        date_stamp.as_bytes(),
    );
    let k_region = sign(&k_date, R2_REGION.as_bytes());
    let k_service = sign(&k_region, R2_SERVICE.as_bytes());
    let k_signing = sign(&k_service, b"aws4_request");
    let signature = hex::encode(sign(&k_signing, string_to_sign.as_bytes()));

    let mut auth_parts: Vec<String> = Vec::new();
    auth_parts.push(format!(
        "AWS4-HMAC-SHA256 Credential={}/{}",
        access_key, credential_scope
    ));
    auth_parts.push(format!("SignedHeaders={}", signed_headers));
    auth_parts.push(format!("Signature={}", signature));

    headers.push(("Authorization".to_string(), auth_parts.join(", ")));
    Ok(headers.clone())
}

const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

// ---------- R2 client ----------

async fn r2_request(
    client: &reqwest::Client,
    method: reqwest::Method,
    path: &str,
    query: &str,
    body: Option<&[u8]>,
    content_type: Option<&str>,
) -> Result<reqwest::Response, String> {
    let endpoint = r2_endpoint()?;
    let bucket = r2_bucket()?;
    let url = format!("{endpoint}/{bucket}{path}?{query}");

    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(ct) = content_type {
        headers.push(("content-type".to_string(), ct.to_string()));
    }
    let body_hash = match body {
        Some(b) => sha256_hex(b),
        None => EMPTY_SHA256.to_string(),
    };
    let signed = sigv4_headers(
        method.as_str(),
        &format!("/{bucket}{path}"),
        query,
        &mut headers,
        &body_hash,
    )?;

    let mut req = client.request(method, &url);
    for (k, v) in &signed {
        req = req.header(k, v);
    }
    if let Some(b) = body {
        req = req.body(b.to_vec());
    }

    let res = req
        .send()
        .await
        .map_err(|e| format!("R2 request failed: {e}"))?;
    if !res.status().is_success() {
        let status = res.status();
        let text = res.text().await.unwrap_or_default();
        return Err(format!("R2 HTTP {status}: {text}"));
    }
    Ok(res)
}

/// Sum total bytes and object count across all pages of ListObjectsV2.
async fn r2_bucket_stats(client: &reqwest::Client) -> Result<(u64, u64), String> {
    let mut total_bytes: u64 = 0;
    let mut count: u64 = 0;
    let mut continuation_token: Option<String> = None;

    loop {
        let mut query = "list-type=2".to_string();
        if let Some(tok) = &continuation_token {
            query.push_str(&format!("&continuation-token={}", percent_encode(tok)));
        }
        let res = r2_request(client, reqwest::Method::GET, "/", &query, None, None).await?;
        let xml = res.text().await.map_err(|e| format!("read xml: {e}"))?;

        for cap in extract_all(&xml, r"<Size>(\d+)</Size>") {
            if let Ok(n) = cap.parse::<u64>() {
                total_bytes += n;
                count += 1;
            }
        }

        let truncated = xml.contains("<IsTruncated>true</IsTruncated>");
        if !truncated {
            break;
        }
        continuation_token = extract_first(
            &xml,
            r"<NextContinuationToken>([^<]+)</NextContinuationToken>",
        );
    }
    Ok((total_bytes, count))
}

async fn r2_list_objects(
    client: &reqwest::Client,
    prefix: Option<&str>,
    max_keys: Option<u32>,
    continuation_token: Option<&str>,
) -> Result<(Vec<R2Object>, bool, Option<String>), String> {
    let mut query = "list-type=2&max-keys=1000".to_string();
    if let Some(p) = prefix {
        query.push_str(&format!("&prefix={}", percent_encode(p)));
    }
    if let Some(k) = max_keys {
        query.push_str(&format!("&max-keys={k}"));
    }
    if let Some(tok) = continuation_token {
        query.push_str(&format!("&continuation-token={}", percent_encode(tok)));
    }

    let res = r2_request(client, reqwest::Method::GET, "/", &query, None, None).await?;
    let xml = res.text().await.map_err(|e| format!("read xml: {e}"))?;

    let mut objects = Vec::new();
    for block in split_contents_blocks(&xml) {
        let key = match extract_first(&block, r"<Key>([^<]+)</Key>") {
            Some(k) => k,
            None => continue,
        };
        let size = extract_first(&block, r"<Size>(\d+)</Size>")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let last_modified =
            extract_first(&block, r"<LastModified>([^<]+)</LastModified>").unwrap_or_default();
        let etag = extract_first(&block, r"<ETag>([^<]+)</ETag>").unwrap_or_default();
        objects.push(R2Object {
            key,
            size,
            last_modified,
            etag,
            content_type: String::new(),
        });
    }

    let truncated = xml.contains("<IsTruncated>true</IsTruncated>");
    let next_token = if truncated {
        extract_first(
            &xml,
            r"<NextContinuationToken>([^<]+)</NextContinuationToken>",
        )
    } else {
        None
    };
    Ok((objects, truncated, next_token))
}

/// Split `<Contents>...</Contents>` blocks without a full XML parser.
fn split_contents_blocks(xml: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<Contents>") {
        let after = &rest[start + "<Contents>".len()..];
        if let Some(end) = after.find("</Contents>") {
            blocks.push(after[..end].to_string());
            rest = &after[end + "</Contents>".len()..];
        } else {
            break;
        }
    }
    blocks
}

async fn r2_delete_object(client: &reqwest::Client, key: &str) -> Result<(), String> {
    let path = format!("/{}", percent_encode(key));
    r2_request(client, reqwest::Method::DELETE, &path, "", None, None).await?;
    Ok(())
}

/// Build a SigV4-signed presigned PUT URL for direct client-to-R2 upload.
async fn r2_presigned_put_url(
    _client: &reqwest::Client,
    key: &str,
    content_type: Option<&str>,
) -> Result<String, String> {
    let endpoint = r2_endpoint()?;
    let bucket = r2_bucket()?;
    let amz_date = amz_date();
    let date_stamp = date_stamp();
    let access_key = r2_access_key()?;
    let secret_key = r2_secret_key()?;

    // Headers the client must include in the PUT request (signed).
    let mut signed: Vec<(String, String)> = Vec::new();
    signed.push(("host".to_string(), endpoint.clone()));
    signed.push(("x-amz-date".to_string(), amz_date.clone()));
    if let Some(ct) = content_type {
        signed.push(("content-type".to_string(), ct.to_string()));
    }

    let mut sorted: Vec<(String, String)> = signed.clone();
    sorted.sort_by_key(|a| a.0.to_lowercase());
    let signed_headers: String = sorted
        .iter()
        .map(|(k, _)| k.to_lowercase())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers: String = sorted
        .iter()
        .map(|(k, v)| format!("{}:{}", k.to_lowercase(), v))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    let uri = format!("/{bucket}/{}", percent_encode(key));
    let body_hash = "UNSIGNED-PAYLOAD";
    // Canonical query string uses the signed query parameters (alphabetical by key).
    let mut qparams: Vec<(&str, &str)> = vec![
        ("X-Amz-Algorithm", "AWS4-HMAC-SHA256"),
        ("X-Amz-Content-Sha256", "UNSIGNED-PAYLOAD"),
        ("X-Amz-Date", &amz_date),
        ("X-Amz-Expires", "3600"),
        ("X-Amz-SignedHeaders", &signed_headers),
    ];
    if let Some(ct) = content_type {
        qparams.push(("X-Amz-Content-Type", ct));
    }
    qparams.sort_by(|a, b| a.0.cmp(b.0));
    let canonical_query_string: String = qparams
        .iter()
        .map(|(k, v)| format!("{}={}", k, percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&");

    let canonical_request = format!(
        "PUT\n{uri}\n{canonical_query_string}\n{canonical_headers}\n{signed_headers}\n{body_hash}"
    );
    let credential_scope = format!("{date_stamp}/{R2_REGION}/{R2_SERVICE}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let k_date = sign(
        format!("AWS4{secret_key}").as_bytes(),
        date_stamp.as_bytes(),
    );
    let k_region = sign(&k_date, R2_REGION.as_bytes());
    let k_service = sign(&k_region, R2_SERVICE.as_bytes());
    let k_signing = sign(&k_service, b"aws4_request");
    let signature = hex::encode(sign(&k_signing, string_to_sign.as_bytes()));

    let credential_value = format!("{access_key}/{credential_scope}");
    qparams.push(("X-Amz-Credential", &credential_value));
    qparams.push(("X-Amz-Signature", &signature));
    qparams.sort_by(|a, b| a.0.cmp(b.0));
    let query_string: String = qparams
        .iter()
        .map(|(k, v)| format!("{}={}", k, percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&");

    Ok(format!("{endpoint}/{bucket}{uri}?{query_string}"))
}

// ---------- tiny tag extraction (no regex dependency) ----------

fn extract_first(text: &str, pattern: &str) -> Option<String> {
    // pattern like r"<Tag>([^<]+)</Tag>"
    let open_tag = &pattern[1..pattern.find('>')?];
    let close_tag = format!("</{open_tag}>");
    let open = format!("<{open_tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close_tag)?;
    Some(text[start..start + end].to_string())
}

fn extract_all(text: &str, pattern: &str) -> Vec<String> {
    let open_tag = match pattern[1..].find('>') {
        Some(i) => &pattern[1..1 + i],
        None => return vec![],
    };
    let close_tag = format!("</{open_tag}>");
    let open = format!("<{open_tag}>");
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(start) = text[pos..].find(&open) {
        let abs_start = pos + start + open.len();
        let end = match text[abs_start..].find(&close_tag) {
            Some(e) => e,
            None => break,
        };
        out.push(text[abs_start..abs_start + end].to_string());
        pos = abs_start + end + close_tag.len();
    }
    out
}

// ---------- DTOs ----------

#[derive(Debug, Serialize)]
pub struct AssetsStatsResponse {
    pub total_size_bytes: u64,
    pub total_size_gb: f64,
    pub object_count: u64,
    pub quota_total_gb: f64,
    pub quota_warn_gb: f64,
    pub percent_used: f64,
    pub over_warn: bool,
}

#[derive(Debug, Serialize)]
pub struct R2Object {
    pub key: String,
    pub size: u64,
    pub last_modified: String,
    pub etag: String,
    pub content_type: String,
}

#[derive(Debug, Serialize)]
pub struct AssetsListResponse {
    pub objects: Vec<R2Object>,
    pub is_truncated: bool,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AssetsListQuery {
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub max_keys: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct AssetsUploadRequest {
    pub key: String,
    #[serde(default)]
    pub content_type: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AssetsUploadResponse {
    pub key: String,
    pub upload_url: String,
    pub method: String,
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
pub struct AssetsDeleteRequest {
    pub keys: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct AssetsDeleteResponse {
    pub deleted: Vec<String>,
}

// ---------- Handlers ----------

async fn stats_handler(
    State(state): State<AssetsState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let _ = require_admin(&state, &headers)?;
    let client = reqwest::Client::new();
    let (total_bytes, count) = r2_bucket_stats(&client).await.map_err(|e| {
        ApiError(
            StatusCode::BAD_GATEWAY,
            format!("failed to read R2 stats: {e}"),
        )
    })?;
    let total_gb = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let percent = if QUOTA_TOTAL_GB > 0.0 {
        (total_gb / QUOTA_TOTAL_GB) * 100.0
    } else {
        0.0
    };
    Ok((
        StatusCode::OK,
        Json(AssetsStatsResponse {
            total_size_bytes: total_bytes,
            total_size_gb: total_gb,
            object_count: count,
            quota_total_gb: QUOTA_TOTAL_GB,
            quota_warn_gb: QUOTA_WARN_GB,
            percent_used: percent,
            over_warn: total_gb >= QUOTA_WARN_GB,
        }),
    )
        .into_response())
}

async fn list_handler(
    State(state): State<AssetsState>,
    headers: HeaderMap,
    Query(query): Query<AssetsListQuery>,
) -> Result<Response, ApiError> {
    let _ = require_admin(&state, &headers)?;
    let client = reqwest::Client::new();
    let prefix = query.prefix.as_deref();
    let max_keys = query.max_keys.unwrap_or(100).clamp(1, 1000);
    let (mut objects, is_truncated, next_cursor) =
        r2_list_objects(&client, prefix, Some(max_keys), query.cursor.as_deref())
            .await
            .map_err(|e| {
                ApiError(
                    StatusCode::BAD_GATEWAY,
                    format!("failed to list R2 objects: {e}"),
                )
            })?;

    if let Some(search) = &query.search {
        let s = search.to_lowercase();
        objects.retain(|o| o.key.to_lowercase().contains(&s));
    }

    Ok((
        StatusCode::OK,
        Json(AssetsListResponse {
            objects,
            is_truncated,
            next_cursor,
        }),
    )
        .into_response())
}

async fn upload_handler(
    State(state): State<AssetsState>,
    headers: HeaderMap,
    Json(payload): Json<AssetsUploadRequest>,
) -> Result<Response, ApiError> {
    let _ = require_admin(&state, &headers)?;

    // Quota guard before issuing an upload URL.
    let client = reqwest::Client::new();
    let (total_bytes, _count) = r2_bucket_stats(&client).await.map_err(|e| {
        ApiError(
            StatusCode::BAD_GATEWAY,
            format!("failed to read R2 quota: {e}"),
        )
    })?;
    let total_gb = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if total_gb >= QUOTA_WARN_GB {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!(
                "R2 quota over warn threshold ({:.2} GB >= {:.1} GB). Confirm before uploading.",
                total_gb, QUOTA_WARN_GB
            ),
        ));
    }

    let url = r2_presigned_put_url(&client, &payload.key, payload.content_type.as_deref())
        .await
        .map_err(|e| {
            ApiError(
                StatusCode::BAD_GATEWAY,
                format!("failed to build upload URL: {e}"),
            )
        })?;

    Ok((
        StatusCode::OK,
        Json(AssetsUploadResponse {
            key: payload.key,
            upload_url: url,
            method: "PUT".to_string(),
            expires_in: 3600,
        }),
    )
        .into_response())
}

async fn delete_handler(
    State(state): State<AssetsState>,
    headers: HeaderMap,
    Json(payload): Json<AssetsDeleteRequest>,
) -> Result<Response, ApiError> {
    let _ = require_admin(&state, &headers)?;
    let client = reqwest::Client::new();
    let mut deleted = Vec::new();
    for key in &payload.keys {
        match r2_delete_object(&client, key).await {
            Ok(()) => deleted.push(key.clone()),
            Err(e) => warn!("failed to delete R2 object {key}: {e}"),
        }
    }
    Ok((StatusCode::OK, Json(AssetsDeleteResponse { deleted })).into_response())
}

// ---------- Router ----------

pub fn router(state: AssetsState) -> Router {
    Router::new()
        .route("/api/admin/assets/stats", get(stats_handler))
        .route(
            "/api/admin/assets",
            get(list_handler).delete(delete_handler),
        )
        .route("/api/admin/assets/upload", post(upload_handler))
        .with_state(state)
}
