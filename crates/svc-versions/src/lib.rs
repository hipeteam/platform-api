//! Versions & changelog service (port of `app/routes/versions.py` +
//! `app/services/version_service.py`).
//!
//! Mounts at `/api/versions/*`. Hand-rolls a tolerant SemVer/PEP440-ish version
//! comparison (no external semver dependency) covering `x.y.z[-pre][+build]`.

pub mod repo;

use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use core_auth::{extract_session_token, AuthService, SessionClaims};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::PgPool;

use repo::{
    ChangelogRow, OwnedChangelogInput, OwnedVersionInput, StoreError, VersionPatch, VersionRow,
    VersionsStore,
};

const B2R_GITHUB_ORG: &str = "conghiep1997";
const B2R_GITHUB_REPO: &str = "b2r";
const B2R_ASSET_PATTERN: &str = "Backlog2Redmine-v{version}.zip";

const TYPE_ORDER: &[&str] = &[
    "Feature", "Added", "Fix", "Fixed", "Changed", "Update", "General",
];

/// Shared state for the versions service.
#[derive(Clone)]
pub struct VersionsState {
    pub pool: PgPool,
    pub auth: Option<Arc<AuthService>>,
    store: Arc<dyn VersionsStore>,
}

impl VersionsState {
    /// Construct unauthenticated-configured state (temporary compatibility for
    /// callers not yet passing `AuthService`; protected mutations fail closed).
    pub fn new(pool: PgPool) -> Self {
        let store = Arc::new(pool.clone());
        Self {
            pool,
            auth: None,
            store,
        }
    }

    /// Construct state wired with [`AuthService`] for admin/owner JWT verification.
    pub fn with_auth(pool: PgPool, auth: Arc<AuthService>) -> Self {
        let store = Arc::new(pool.clone());
        Self {
            pool,
            auth: Some(auth),
            store,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_store(
        pool: PgPool,
        auth: Option<Arc<AuthService>>,
        store: Arc<dyn VersionsStore>,
    ) -> Self {
        Self { pool, auth, store }
    }
}

/// Build the versions router (`/api/versions/*`).
pub fn router(state: VersionsState) -> Router {
    Router::new()
        .route("/api/versions", get(list_versions).post(create_version))
        .route("/api/versions/latest", get(latest_version))
        .route("/api/versions/compare", post(compare))
        .route(
            "/api/versions/:id",
            get(get_version).put(update_version).delete(delete_version),
        )
        .route("/api/versions/:id/download", get(download_info))
        .with_state(state)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(serde_json::json!({ "detail": message.into() })),
    )
        .into_response()
}

fn fail_store(err: StoreError) -> Response {
    match err {
        StoreError::Conflict(msg) => fail(StatusCode::CONFLICT, msg),
        StoreError::Db(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    }
}

/// Whether a uniqueness conflict is on the single-`is_latest` partial unique
/// index (`uq_versions_product_single_latest`), which a clear-and-retry can
/// resolve, as opposed to the `(product_slug, version_number)` unique index
/// (a genuine duplicate that no amount of retrying can fix).
fn is_single_latest_conflict(err: &StoreError) -> bool {
    matches!(
        err,
        StoreError::Conflict(msg) if msg.contains("uq_versions_product_single_latest")
    )
}

fn is_admin_role(role: &str) -> bool {
    matches!(
        role.to_ascii_lowercase().as_str(),
        "admin" | "owner" | "super_admin"
    )
}

#[allow(clippy::result_large_err)]
fn require_admin(state: &VersionsState, headers: &HeaderMap) -> Result<SessionClaims, Response> {
    let token = extract_session_token(headers)
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Not authenticated"))?;
    let auth = state.auth.as_ref().ok_or_else(|| {
        fail(
            StatusCode::SERVICE_UNAVAILABLE,
            "Authentication service not configured",
        )
    })?;
    let claims = auth
        .validate_session_token(&token)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))?;
    if !claims.roles.iter().any(|r| is_admin_role(r)) {
        return Err(fail(StatusCode::FORBIDDEN, "Admin role required"));
    }
    Ok(claims)
}

// ---------------------------------------------------------------------------
// Version comparison (SemVer 2.0.0 + PEP440-ish pre-release subset)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreId {
    Num(u64),
    Text(String),
}

impl Ord for PreId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (PreId::Num(a), PreId::Num(b)) => a.cmp(b),
            (PreId::Num(_), PreId::Text(_)) => Ordering::Less,
            (PreId::Text(_), PreId::Num(_)) => Ordering::Greater,
            (PreId::Text(a), PreId::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for PreId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    core: Vec<u64>,
    pre: Vec<PreId>,
}

fn push_alnum_pre_tokens(raw: &str, pre: &mut Vec<PreId>) {
    let mut i = 0;
    let bytes = raw.as_bytes();
    while i < bytes.len() {
        let is_digit = bytes[i].is_ascii_digit();
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() == is_digit {
            i += 1;
        }
        let slice = &raw[start..i];
        if is_digit {
            if let Ok(num) = slice.parse::<u64>() {
                pre.push(PreId::Num(num));
            } else {
                pre.push(PreId::Text(slice.to_string()));
            }
        } else {
            pre.push(PreId::Text(slice.to_string()));
        }
    }
}

fn push_semver_pre_segment(raw: &str, pre: &mut Vec<PreId>) {
    let ident = raw.trim();
    if ident.is_empty() {
        return;
    }
    if ident.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(num) = ident.parse::<u64>() {
            pre.push(PreId::Num(num));
            return;
        }
    }
    pre.push(PreId::Text(ident.to_string()));
}

fn parse_version(s: &str) -> ParsedVersion {
    let s = s.trim();
    let s = s
        .strip_prefix('v')
        .or_else(|| s.strip_prefix('V'))
        .unwrap_or(s);
    // Ignore SemVer build metadata (`+...`) for precedence.
    let without_build = s.split('+').next().unwrap_or(s);
    let (core_raw, semver_pre_opt) = match without_build.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (without_build, None),
    };

    let mut core = Vec::new();
    let mut pre = Vec::new();
    let mut in_inline_pre = false;

    for seg in core_raw.split('.') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        if !in_inline_pre && seg.bytes().all(|b| b.is_ascii_digit()) {
            core.push(seg.parse::<u64>().unwrap_or(u64::MAX));
            continue;
        }

        // First non-pure-numeric segment in core starts an inline PEP440-style pre-release tail
        // (e.g. `1.2.0rc1`, `1.2.0a1`, `1.2.0.dev1`).
        if !in_inline_pre {
            let digit_end = seg
                .bytes()
                .position(|b| !b.is_ascii_digit())
                .unwrap_or(seg.len());
            if digit_end > 0 {
                if let Ok(num) = seg[..digit_end].parse::<u64>() {
                    core.push(num);
                }
                push_alnum_pre_tokens(&seg[digit_end..], &mut pre);
            } else {
                push_alnum_pre_tokens(seg, &mut pre);
            }
            in_inline_pre = true;
        } else {
            push_alnum_pre_tokens(seg, &mut pre);
        }
    }

    if let Some(pre_raw) = semver_pre_opt {
        for ident in pre_raw.split('.') {
            push_semver_pre_segment(ident, &mut pre);
        }
    }

    ParsedVersion { core, pre }
}

fn compare_versions(a: &str, b: &str) -> Ordering {
    let pa = parse_version(a);
    let pb = parse_version(b);
    let n = pa.core.len().max(pb.core.len());
    for i in 0..n {
        let x = pa.core.get(i).copied().unwrap_or(0);
        let y = pb.core.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }

    match (pa.pre.is_empty(), pb.pre.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            let min_len = pa.pre.len().min(pb.pre.len());
            for i in 0..min_len {
                match pa.pre[i].cmp(&pb.pre[i]) {
                    Ordering::Equal => continue,
                    other => return other,
                }
            }
            pa.pre.len().cmp(&pb.pre.len())
        }
    }
}

fn is_newer(a: &str, b: &str) -> bool {
    compare_versions(a, b) == Ordering::Greater
}

// ---------------------------------------------------------------------------
// Product resolution + download URLs
// ---------------------------------------------------------------------------

fn resolve_product(product_slug: &str, name: Option<&str>) -> String {
    let raw = product_slug.trim().to_lowercase();
    if raw == "b2r" || raw == "backlog2redmine" {
        return "backlog2redmine".to_string();
    }
    if raw.contains("table-schema")
        || name.is_some_and(|n| n.to_lowercase().contains("table schema"))
    {
        return "table-schema".to_string();
    }
    if !raw.is_empty() {
        return raw;
    }
    "backlog2redmine".to_string()
}

fn product_prefix(slug: &str) -> String {
    match slug {
        "backlog2redmine" => "Backlog2Redmine".to_string(),
        "table-schema" => "Table Schema".to_string(),
        other => other
            .split('-')
            .map(|w| {
                let mut c = w.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn build_download_url(version_number: &str, product_slug: &str) -> String {
    let slug = resolve_product(product_slug, None);
    let (org, repo, pattern): (&str, Cow<'static, str>, Cow<'static, str>) = match slug.as_str() {
        "backlog2redmine" => (
            B2R_GITHUB_ORG,
            Cow::Borrowed(B2R_GITHUB_REPO),
            Cow::Borrowed(B2R_ASSET_PATTERN),
        ),
        "table-schema" => (
            "conghiep1997",
            Cow::Borrowed("table-schema"),
            Cow::Borrowed("tableschema-v{version}.zip"),
        ),
        _ => (
            B2R_GITHUB_ORG,
            Cow::Owned(slug.clone()),
            Cow::Owned(format!("{slug}-v{{version}}.zip")),
        ),
    };
    let asset = pattern.replace("{version}", version_number);
    format!("https://github.com/{org}/{repo}/releases/download/v{version_number}/{asset}")
}

// ---------------------------------------------------------------------------
// Changelog grouping
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogItem {
    pub text: String,
    #[serde(default)]
    pub level: i32,
    #[serde(rename = "type", default)]
    pub type_: Option<String>,
}

#[derive(Serialize)]
struct ChangelogGroup {
    items: Vec<ChangelogItem>,
    count: usize,
}

fn group_changelog(items: &[ChangelogItem]) -> Map<String, Value> {
    let mut order: Vec<String> = Vec::new();
    let mut map: std::collections::HashMap<String, Vec<ChangelogItem>> =
        std::collections::HashMap::new();
    for item in items {
        let key = item
            .type_
            .clone()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "General".to_string());
        if !map.contains_key(&key) {
            order.push(key.clone());
        }
        map.entry(key).or_default().push(item.clone());
    }
    order.sort_by_key(|k| {
        TYPE_ORDER
            .iter()
            .position(|t| t == k)
            .unwrap_or(TYPE_ORDER.len())
    });

    let mut out = Map::new();
    for key in order {
        if let Some(group) = map.remove(&key) {
            let count = group.len();
            out.insert(
                key,
                serde_json::to_value(ChangelogGroup {
                    items: group,
                    count,
                })
                .unwrap(),
            );
        }
    }
    out
}

fn to_owned_changelog(items: &[ChangelogItem]) -> Vec<OwnedChangelogInput> {
    items
        .iter()
        .enumerate()
        .map(|(idx, it)| OwnedChangelogInput {
            type_: it.type_.clone(),
            text: it.text.clone(),
            level: it.level,
            order_index: idx as i32,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Response shaping
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct VersionResponse {
    id: i32,
    product_slug: String,
    name: String,
    description: Option<String>,
    version_number: String,
    is_latest: bool,
    release_date: Option<DateTime<Utc>>,
    download_url: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: Option<DateTime<Utc>>,
    changelog: Vec<ChangelogItem>,
    changelog_grouped: Map<String, Value>,
}

fn to_response(row: &VersionRow, changelog: Vec<ChangelogRow>) -> VersionResponse {
    let items: Vec<ChangelogItem> = changelog
        .into_iter()
        .map(|c| ChangelogItem {
            text: c.text,
            level: c.level,
            type_: c.type_,
        })
        .collect();
    let grouped = group_changelog(&items);
    VersionResponse {
        id: row.id,
        product_slug: row.product_slug.clone(),
        name: row.name.clone(),
        description: row.description.clone(),
        version_number: row.version_number.clone(),
        is_latest: row.is_latest,
        release_date: row.release_date,
        download_url: row.download_url.clone(),
        created_at: row.created_at,
        updated_at: row.updated_at,
        changelog: items,
        changelog_grouped: grouped,
    }
}

async fn load_full(
    store: &dyn VersionsStore,
    row: VersionRow,
) -> Result<VersionResponse, StoreError> {
    let cl = store.changelog(row.id).await?;
    Ok(to_response(&row, cl))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ListQuery {
    product: Option<String>,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    offset: usize,
}

fn default_limit() -> usize {
    50
}

async fn list_versions(State(state): State<VersionsState>, Query(q): Query<ListQuery>) -> Response {
    let slug = q.product.as_deref().map(|p| resolve_product(p, None));
    let rows = match state.store.list(slug.as_deref()).await {
        Ok(r) => r,
        Err(e) => return fail_store(e),
    };

    // Sort by semver desc (mirrors the Python service).
    let mut sorted = rows;
    sorted.sort_by(|a, b| compare_versions(&b.version_number, &a.version_number));

    let limit = q.limit.clamp(1, 200);
    let page: Vec<VersionRow> = sorted.into_iter().skip(q.offset).take(limit).collect();

    let mut out = Vec::with_capacity(page.len());
    for row in page {
        match load_full(&*state.store, row).await {
            Ok(v) => out.push(v),
            Err(e) => return fail_store(e),
        }
    }
    Json(out).into_response()
}

#[derive(Deserialize)]
struct LatestQuery {
    product: Option<String>,
}

async fn latest_version(
    State(state): State<VersionsState>,
    Query(q): Query<LatestQuery>,
) -> Response {
    let slug = resolve_product(q.product.as_deref().unwrap_or("backlog2redmine"), None);
    let row = match state.store.latest(&slug).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "No latest version found"),
        Err(e) => return fail_store(e),
    };

    // Backfill download_url in memory only; never write on a read path.
    let row = if row.download_url.is_none() {
        let url = build_download_url(&row.version_number, &slug);
        VersionRow {
            download_url: Some(url),
            ..row
        }
    } else {
        row
    };

    match load_full(&*state.store, row).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => fail_store(e),
    }
}

async fn get_version(State(state): State<VersionsState>, Path(id): Path<i32>) -> Response {
    let row = match state.store.get(id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => return fail_store(e),
    };
    match load_full(&*state.store, row).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => fail_store(e),
    }
}

async fn download_info(State(state): State<VersionsState>, Path(id): Path<i32>) -> Response {
    let row = match state.store.get(id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => return fail_store(e),
    };
    let changelog_rows = match state.store.changelog(row.id).await {
        Ok(c) => c,
        Err(e) => return fail_store(e),
    };
    let items: Vec<ChangelogItem> = changelog_rows
        .into_iter()
        .map(|c| ChangelogItem {
            text: c.text,
            level: c.level,
            type_: c.type_,
        })
        .collect();
    let grouped = group_changelog(&items);
    let download_url = row
        .download_url
        .clone()
        .unwrap_or_else(|| build_download_url(&row.version_number, &row.product_slug));

    Json(serde_json::json!({
        "version_id": row.id,
        "product_slug": row.product_slug,
        "version_number": row.version_number,
        "name": row.name,
        "download_url": download_url,
        "release_date": row.release_date,
        "changelog": items,
        "changelog_grouped": grouped,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct CreateVersionRequest {
    #[serde(default = "default_product")]
    product_slug: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    version_number: String,
    #[serde(default)]
    is_latest: bool,
    #[serde(default)]
    release_date: Option<DateTime<Utc>>,
    #[serde(default)]
    changelog: Option<Vec<ChangelogItem>>,
}

#[derive(Deserialize)]
struct UpdateVersionRequest {
    #[serde(default)]
    product_slug: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    version_number: Option<String>,
    #[serde(default)]
    is_latest: Option<bool>,
    #[serde(default)]
    release_date: Option<DateTime<Utc>>,
    #[serde(default)]
    download_url: Option<String>,
    #[serde(default)]
    changelog: Option<Vec<ChangelogItem>>,
}

fn default_product() -> String {
    "backlog2redmine".to_string()
}

async fn create_version(
    State(state): State<VersionsState>,
    headers: HeaderMap,
    Json(body): Json<CreateVersionRequest>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }

    let version_number = body.version_number.trim().to_string();
    if version_number.is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "version_number must not be empty",
        );
    }

    let product_slug = resolve_product(&body.product_slug, Some(&body.name));
    let canonical_name = format!("{} v{}", product_prefix(&product_slug), version_number);
    let canonical_url = build_download_url(&version_number, &product_slug);

    // Existing row?
    let existing = match state
        .store
        .get_by_product_and_number(&product_slug, &version_number)
        .await
    {
        Ok(r) => r,
        Err(e) => return fail_store(e),
    };

    if let Some(existing) = existing {
        // Force canonical name + url; preserve existing release_date when present.
        let release_date = if existing.release_date.is_some() {
            existing.release_date
        } else {
            body.release_date
        };
        let changelog = body.changelog.as_deref().map(to_owned_changelog);
        let patch = VersionPatch {
            product_slug: Some(product_slug.clone()),
            name: Some(canonical_name),
            description: body.description.clone(),
            version_number: None,
            is_latest: Some(body.is_latest),
            release_date,
            download_url: Some(canonical_url),
        };
        return match state
            .store
            .update(existing.id, &patch, changelog.as_deref())
            .await
        {
            Ok(Some(row)) => match load_full(&*state.store, row).await {
                Ok(v) => Json(v).into_response(),
                Err(e) => fail_store(e),
            },
            Ok(None) => fail(StatusCode::NOT_FOUND, "Version not found"),
            Err(e) => fail_store(e),
        };
    }

    // Auto-unset is_latest if a strictly newer release already holds it.
    let mut is_latest = body.is_latest;
    if is_latest {
        if let Ok(Some(latest)) = state.store.latest(&product_slug).await {
            if is_newer(&latest.version_number, &version_number) {
                is_latest = false;
            }
        }
    }

    let changelog_owned = body
        .changelog
        .as_deref()
        .map(to_owned_changelog)
        .unwrap_or_default();

    let new_version = OwnedVersionInput {
        product_slug: product_slug.clone(),
        name: canonical_name,
        description: body.description,
        version_number,
        is_latest,
        release_date: body.release_date,
        download_url: canonical_url,
    };

    let mut last_err = None;
    let mut created = None;
    let mut attempt = 0usize;
    let max_attempts = 3;
    while created.is_none() && attempt < max_attempts {
        attempt += 1;
        if is_latest {
            if let Err(e) = state.store.clear_latest(&product_slug, None).await {
                return fail_store(e);
            }
        }
        match state
            .store
            .insert_with_changelog(&new_version, &changelog_owned)
            .await
        {
            Ok(row) => created = Some(row),
            Err(e) => {
                // Only the single-`is_latest` partial-unique index conflict
                // (`uq_versions_product_single_latest`) can be resolved by
                // clearing the previous latest and retrying: a concurrent
                // transaction may have claimed `is_latest` between
                // `clear_latest` and this insert. A `(product_slug,
                // version_number)` duplicate is a real conflict that no amount
                // of retrying can fix, so fail fast.
                let retryable =
                    matches!(e, StoreError::Conflict(_)) && is_single_latest_conflict(&e);
                if retryable {
                    last_err = Some(e);
                    continue;
                }
                return fail_store(e);
            }
        }
    }
    let row = match created {
        Some(r) => r,
        None => {
            return fail_store(
                last_err.unwrap_or_else(|| StoreError::Conflict("insert failed".into())),
            )
        }
    };

    match load_full(&*state.store, row).await {
        Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
        Err(e) => fail_store(e),
    }
}

async fn update_version(
    State(state): State<VersionsState>,
    headers: HeaderMap,
    Path(id): Path<i32>,
    Json(body): Json<UpdateVersionRequest>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }

    if body.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "name must not be empty");
    }
    if body
        .version_number
        .as_deref()
        .is_some_and(|v| v.trim().is_empty())
    {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "version_number must not be empty",
        );
    }
    if body
        .product_slug
        .as_deref()
        .is_some_and(|p| p.trim().is_empty())
    {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "product_slug must not be empty",
        );
    }

    let existing = match state.store.get(id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => return fail_store(e),
    };

    let resolved_slug = body
        .product_slug
        .as_deref()
        .map(|raw| resolve_product(raw, body.name.as_deref().or(Some(existing.name.as_str()))));
    let trimmed_version = body.version_number.map(|v| v.trim().to_string());
    let effective_slug = resolved_slug.as_deref().unwrap_or(&existing.product_slug);
    let effective_version = trimmed_version
        .as_deref()
        .unwrap_or(&existing.version_number);

    let download_url = match body.download_url {
        Some(url) if !url.trim().is_empty() => Some(url.trim().to_string()),
        Some(_) => None,
        None if resolved_slug.is_some() || trimmed_version.is_some() => {
            Some(build_download_url(effective_version, effective_slug))
        }
        None => None,
    };

    let changelog = body.changelog.as_deref().map(to_owned_changelog);
    let patch = VersionPatch {
        product_slug: resolved_slug,
        name: body.name.map(|n| n.trim().to_string()),
        description: body.description,
        version_number: trimmed_version,
        is_latest: body.is_latest,
        release_date: body.release_date,
        download_url,
    };

    match state.store.update(id, &patch, changelog.as_deref()).await {
        Ok(Some(row)) => match load_full(&*state.store, row).await {
            Ok(v) => Json(v).into_response(),
            Err(e) => fail_store(e),
        },
        Ok(None) => fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => fail_store(e),
    }
}

async fn delete_version(
    State(state): State<VersionsState>,
    headers: HeaderMap,
    Path(id): Path<i32>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }

    match state.store.delete(id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => fail_store(e),
    }
}

#[derive(Deserialize)]
struct CompareRequest {
    current_version: String,
    #[serde(default = "default_product")]
    product_slug: String,
}

async fn compare(State(state): State<VersionsState>, Json(body): Json<CompareRequest>) -> Response {
    let slug = resolve_product(&body.product_slug, None);
    let latest = match state.store.latest(&slug).await {
        Ok(Some(r)) => r,
        Ok(None) => {
            return Json(serde_json::json!({
                "current_version": body.current_version,
                "latest_version": "0.0.0",
                "is_up_to_date": false,
                "changes": [],
                "changes_count": 0,
                "changes_grouped": {},
            }))
            .into_response()
        }
        Err(e) => return fail_store(e),
    };

    let is_up_to_date =
        compare_versions(&body.current_version, &latest.version_number) != Ordering::Less;

    let cl = match state.store.changelog(latest.id).await {
        Ok(c) => c,
        Err(e) => return fail_store(e),
    };
    let changes: Vec<ChangelogItem> = cl
        .into_iter()
        .map(|c| ChangelogItem {
            text: c.text,
            level: c.level,
            type_: c.type_,
        })
        .collect();
    let count = changes.len();
    let grouped = group_changelog(&changes);

    Json(serde_json::json!({
        "current_version": body.current_version,
        "latest_version": latest.version_number,
        "is_up_to_date": is_up_to_date,
        "changes": changes,
        "changes_count": count,
        "changes_grouped": grouped,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use axum::{body::Body, http::Request};
    use sqlx::postgres::PgPoolOptions;
    use std::sync::Mutex;
    use tower::ServiceExt;

    #[derive(Default)]
    struct InMemoryVersionsStore {
        inner: Mutex<InMemoryData>,
    }

    #[derive(Default)]
    struct InMemoryData {
        next_id: i32,
        next_cl_id: i32,
        versions: Vec<VersionRow>,
        changelogs: Vec<ChangelogRow>,
    }

    #[async_trait]
    impl VersionsStore for InMemoryVersionsStore {
        async fn list(&self, product_slug: Option<&str>) -> Result<Vec<VersionRow>, StoreError> {
            let guard = self.inner.lock().unwrap();
            Ok(guard
                .versions
                .iter()
                .filter(|v| product_slug.is_none_or(|s| v.product_slug == s))
                .cloned()
                .collect())
        }

        async fn get(&self, id: i32) -> Result<Option<VersionRow>, StoreError> {
            let guard = self.inner.lock().unwrap();
            Ok(guard.versions.iter().find(|v| v.id == id).cloned())
        }

        async fn get_by_product_and_number(
            &self,
            product_slug: &str,
            version_number: &str,
        ) -> Result<Option<VersionRow>, StoreError> {
            let guard = self.inner.lock().unwrap();
            Ok(guard
                .versions
                .iter()
                .find(|v| v.product_slug == product_slug && v.version_number == version_number)
                .cloned())
        }

        async fn latest(&self, product_slug: &str) -> Result<Option<VersionRow>, StoreError> {
            let guard = self.inner.lock().unwrap();
            Ok(guard
                .versions
                .iter()
                .rev()
                .find(|v| v.product_slug == product_slug && v.is_latest)
                .cloned())
        }

        async fn changelog(&self, version_id: i32) -> Result<Vec<ChangelogRow>, StoreError> {
            let guard = self.inner.lock().unwrap();
            let mut rows: Vec<ChangelogRow> = guard
                .changelogs
                .iter()
                .filter(|c| c.version_id == version_id)
                .cloned()
                .collect();
            rows.sort_by_key(|c| (c.order_index, c.id));
            Ok(rows)
        }

        async fn clear_latest(
            &self,
            product_slug: &str,
            exclude_id: Option<i32>,
        ) -> Result<(), StoreError> {
            let mut guard = self.inner.lock().unwrap();
            for v in &mut guard.versions {
                if v.product_slug == product_slug
                    && v.is_latest
                    && exclude_id.is_none_or(|ex| v.id != ex)
                {
                    v.is_latest = false;
                }
            }
            Ok(())
        }

        async fn insert_with_changelog(
            &self,
            version: &OwnedVersionInput,
            items: &[OwnedChangelogInput],
        ) -> Result<VersionRow, StoreError> {
            let mut guard = self.inner.lock().unwrap();
            if guard.versions.iter().any(|v| {
                v.product_slug == version.product_slug && v.version_number == version.version_number
            }) {
                return Err(StoreError::Conflict(
                    "duplicate (product_slug, version_number)".to_string(),
                ));
            }
            guard.next_id += 1;
            let id = guard.next_id;
            let row = VersionRow {
                id,
                product_slug: version.product_slug.clone(),
                name: version.name.clone(),
                description: version.description.clone(),
                version_number: version.version_number.clone(),
                is_latest: version.is_latest,
                release_date: version.release_date,
                download_url: Some(version.download_url.clone()),
                created_at: Utc::now(),
                updated_at: None,
            };
            guard.versions.push(row.clone());
            for item in items {
                guard.next_cl_id += 1;
                let cl_id = guard.next_cl_id;
                guard.changelogs.push(ChangelogRow {
                    id: cl_id,
                    version_id: id,
                    type_: item.type_.clone(),
                    text: item.text.clone(),
                    level: item.level,
                    order_index: item.order_index,
                });
            }
            Ok(row)
        }

        async fn update(
            &self,
            id: i32,
            patch: &VersionPatch,
            changelog: Option<&[OwnedChangelogInput]>,
        ) -> Result<Option<VersionRow>, StoreError> {
            let mut guard = self.inner.lock().unwrap();
            let Some(idx) = guard.versions.iter().position(|v| v.id == id) else {
                return Ok(None);
            };
            let target_slug = patch
                .product_slug
                .clone()
                .unwrap_or_else(|| guard.versions[idx].product_slug.clone());
            let target_number = patch
                .version_number
                .clone()
                .unwrap_or_else(|| guard.versions[idx].version_number.clone());

            if guard.versions.iter().any(|v| {
                v.id != id && v.product_slug == target_slug && v.version_number == target_number
            }) {
                return Err(StoreError::Conflict(
                    "duplicate (product_slug, version_number)".to_string(),
                ));
            }

            if patch.is_latest == Some(true) {
                for v in &mut guard.versions {
                    if v.id != id && v.product_slug == target_slug && v.is_latest {
                        v.is_latest = false;
                    }
                }
            }

            let row = &mut guard.versions[idx];
            if let Some(ref s) = patch.product_slug {
                row.product_slug = s.clone();
            }
            if let Some(ref n) = patch.name {
                row.name = n.clone();
            }
            if let Some(ref d) = patch.description {
                row.description = Some(d.clone());
            }
            if let Some(ref vn) = patch.version_number {
                row.version_number = vn.clone();
            }
            if let Some(l) = patch.is_latest {
                row.is_latest = l;
            }
            if let Some(rd) = patch.release_date {
                row.release_date = Some(rd);
            }
            if let Some(ref dl) = patch.download_url {
                row.download_url = Some(dl.clone());
            }
            row.updated_at = Some(Utc::now());
            let updated_row = row.clone();

            if let Some(items) = changelog {
                guard.changelogs.retain(|c| c.version_id != id);
                for item in items {
                    guard.next_cl_id += 1;
                    let cl_id = guard.next_cl_id;
                    guard.changelogs.push(ChangelogRow {
                        id: cl_id,
                        version_id: id,
                        type_: item.type_.clone(),
                        text: item.text.clone(),
                        level: item.level,
                        order_index: item.order_index,
                    });
                }
            }

            Ok(Some(updated_row))
        }

        async fn delete(&self, id: i32) -> Result<bool, StoreError> {
            let mut guard = self.inner.lock().unwrap();
            let before = guard.versions.len();
            guard.versions.retain(|v| v.id != id);
            guard.changelogs.retain(|c| c.version_id != id);
            Ok(guard.versions.len() < before)
        }
    }

    fn lazy_pool() -> PgPool {
        PgPoolOptions::new()
            .connect_lazy("postgres://user:pass@127.0.0.1:1/devnexus")
            .expect("lazy pool")
    }

    fn test_auth() -> Arc<AuthService> {
        Arc::new(AuthService::new(
            b"test-jwt-secret-min-32-bytes!!",
            b"test-ticket-secret-32-bytes!!",
        ))
    }

    fn test_app(store: Arc<InMemoryVersionsStore>, auth: Option<Arc<AuthService>>) -> Router {
        router(VersionsState::with_store(lazy_pool(), auth, store))
    }

    fn token_for(auth: &AuthService, roles: &[&str]) -> String {
        let role_vec: Vec<String> = roles.iter().map(|s| (*s).to_string()).collect();
        auth.issue_session_token(
            "user-1",
            Some("u@example.com"),
            Some("User"),
            &role_vec,
            &[],
        )
        .unwrap()
        .0
    }

    async fn send_json(
        app: &Router,
        method: &str,
        uri: &str,
        auth_header: Option<&str>,
        cookie_header: Option<&str>,
        body: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(ah) = auth_header {
            builder = builder.header("authorization", ah);
        }
        if let Some(ch) = cookie_header {
            builder = builder.header("cookie", ch);
        }
        let req = if let Some(b) = body {
            builder
                .header("content-type", "application/json")
                .body(Body::from(b.to_string()))
                .unwrap()
        } else {
            builder.body(Body::empty()).unwrap()
        };
        let resp = app.clone().oneshot(req).await.expect("router responds");
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    #[test]
    fn compares_semver_correctly() {
        assert_eq!(compare_versions("1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(compare_versions("1.2.4", "1.2.3"), Ordering::Greater);
        assert_eq!(compare_versions("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("v2.0.0", "1.9.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.2", "1.2.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.2.3-beta", "1.2.3"), Ordering::Less);
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
    }

    #[test]
    fn compares_prerelease_semver_and_pep440_correctly() {
        // Canonical SemVer pre-release progression
        let ordered = [
            "1.2.0-1",
            "1.2.0-alpha",
            "1.2.0-alpha.1",
            "1.2.0-alpha.beta",
            "1.2.0-beta.1",
            "1.2.0-beta.2",
            "1.2.0-beta.10",
            "1.2.0-rc.1",
            "1.2.0",
        ];
        for pair in ordered.windows(2) {
            assert_eq!(
                compare_versions(pair[0], pair[1]),
                Ordering::Less,
                "expected {} < {}",
                pair[0],
                pair[1]
            );
            assert_eq!(
                compare_versions(pair[1], pair[0]),
                Ordering::Greater,
                "expected {} > {}",
                pair[1],
                pair[0]
            );
        }

        // Build metadata is ignored for precedence
        assert_eq!(compare_versions("1.2.0+build.1", "1.2.0"), Ordering::Equal);
        assert_eq!(
            compare_versions("1.2.0-beta.1+exp.sha", "1.2.0-beta.1"),
            Ordering::Equal
        );

        // PEP440 inline pre-releases
        assert_eq!(compare_versions("1.2.0a1", "1.2.0b1"), Ordering::Less);
        assert_eq!(compare_versions("1.2.0b1", "1.2.0rc1"), Ordering::Less);
        assert_eq!(compare_versions("1.2.0rc1", "1.2.0"), Ordering::Less);
        assert_eq!(compare_versions("1.2.0rc1", "1.2.0-rc.1"), Ordering::Equal);
    }

    #[test]
    fn resolves_products() {
        assert_eq!(resolve_product("b2r", None), "backlog2redmine");
        assert_eq!(resolve_product("Backlog2Redmine", None), "backlog2redmine");
        assert_eq!(resolve_product("table-schema", None), "table-schema");
        assert_eq!(
            resolve_product("x", Some("Table Schema Tool")),
            "table-schema"
        );
        assert_eq!(resolve_product("", None), "backlog2redmine");
    }

    #[test]
    fn builds_download_urls_without_leaking() {
        let b2r = build_download_url("1.8.3", "backlog2redmine");
        assert_eq!(
            b2r,
            "https://github.com/conghiep1997/b2r/releases/download/v1.8.3/Backlog2Redmine-v1.8.3.zip"
        );

        let ts = build_download_url("2.1.0", "table-schema");
        assert_eq!(
            ts,
            "https://github.com/conghiep1997/table-schema/releases/download/v2.1.0/tableschema-v2.1.0.zip"
        );

        let custom = build_download_url("0.4.0", "my-custom-cli");
        assert_eq!(
            custom,
            "https://github.com/conghiep1997/my-custom-cli/releases/download/v0.4.0/my-custom-cli-v0.4.0.zip"
        );
    }

    #[test]
    fn groups_changelog_by_type() {
        let items = vec![
            ChangelogItem {
                text: "a".into(),
                level: 0,
                type_: Some("Fix".into()),
            },
            ChangelogItem {
                text: "b".into(),
                level: 0,
                type_: None,
            },
            ChangelogItem {
                text: "c".into(),
                level: 0,
                type_: Some("Feature".into()),
            },
        ];
        let grouped = group_changelog(&items);
        assert!(grouped.contains_key("Feature"));
        assert!(grouped.contains_key("Fix"));
        assert!(grouped.contains_key("General"));
        let first = grouped.keys().next().unwrap();
        assert_eq!(first, "Feature");
    }

    #[tokio::test]
    async fn mutations_require_admin_jwt_and_never_bypass() {
        let store = Arc::new(InMemoryVersionsStore::default());
        let auth = test_auth();
        let app = test_app(store.clone(), Some(auth.clone()));
        let payload =
            r#"{"product_slug":"b2r","name":"B2R","version_number":"1.0.0","is_latest":true}"#;

        // 1. Unauthenticated -> 401
        for (method, uri, body) in [
            ("POST", "/api/versions", Some(payload)),
            ("PUT", "/api/versions/1", Some(r#"{"description":"x"}"#)),
            ("DELETE", "/api/versions/1", None),
        ] {
            let (status, _) = send_json(&app, method, uri, None, None, body).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        }

        // 2. Non-admin member role -> 403
        let member_jwt = format!("Bearer {}", token_for(&auth, &["member"]));
        for (method, uri, body) in [
            ("POST", "/api/versions", Some(payload)),
            ("PUT", "/api/versions/1", Some(r#"{"description":"x"}"#)),
            ("DELETE", "/api/versions/1", None),
        ] {
            let (status, _) = send_json(&app, method, uri, Some(&member_jwt), None, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
        }

        // 3. Invalid token -> 401
        let (status, _) = send_json(
            &app,
            "POST",
            "/api/versions",
            Some("Bearer bogus.jwt.token"),
            None,
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        // 4. VersionsState::new (auth = None) must fail closed, never bypass
        let unconfigured_app = test_app(store, None);
        let (status, _) = send_json(
            &unconfigured_app,
            "POST",
            "/api/versions",
            None,
            None,
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let admin_jwt = format!("Bearer {}", token_for(&auth, &["admin"]));
        let (status, _) = send_json(
            &unconfigured_app,
            "POST",
            "/api/versions",
            Some(&admin_jwt),
            None,
            Some(payload),
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn admin_crud_put_delete_and_prerelease_sort_work_end_to_end() {
        let store = Arc::new(InMemoryVersionsStore::default());
        let auth = test_auth();
        let app = test_app(store, Some(auth.clone()));

        let admin_bearer = format!("Bearer {}", token_for(&auth, &["admin"]));
        let owner_cookie = format!("devnexus_session={}", token_for(&auth, &["owner"]));
        let super_bearer = format!("Bearer {}", token_for(&auth, &["super_admin"]));

        // Create 1.2.0-beta.1 via Bearer admin
        let (status, v_beta) = send_json(
            &app,
            "POST",
            "/api/versions",
            Some(&admin_bearer),
            None,
            Some(
                r#"{"product_slug":"b2r","name":"B2R","version_number":"1.2.0-beta.1","is_latest":true,"changelog":[{"type":"Feature","text":"beta feature"}]}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "create beta: {v_beta}");
        let id_beta = v_beta["id"].as_i64().unwrap();

        // Create 1.2.0-rc.1 via devnexus_session owner cookie
        let (status, v_rc) = send_json(
            &app,
            "POST",
            "/api/versions",
            None,
            Some(&owner_cookie),
            Some(
                r#"{"product_slug":"b2r","name":"B2R","version_number":"1.2.0-rc.1","is_latest":true,"changelog":[{"type":"Fix","text":"rc fix"}]}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "create rc: {v_rc}");
        let id_rc = v_rc["id"].as_i64().unwrap();

        // Create 1.2.0 final via super_admin
        let (status, v_final) = send_json(
            &app,
            "POST",
            "/api/versions",
            Some(&super_bearer),
            None,
            Some(
                r#"{"product_slug":"b2r","name":"B2R","version_number":"1.2.0","is_latest":true}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "create final: {v_final}");
        let id_final = v_final["id"].as_i64().unwrap();

        // Public list sorts 1.2.0 > 1.2.0-rc.1 > 1.2.0-beta.1
        let (status, list) =
            send_json(&app, "GET", "/api/versions?product=b2r", None, None, None).await;
        assert_eq!(status, StatusCode::OK);
        let nums: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["version_number"].as_str().unwrap())
            .collect();
        assert_eq!(nums, vec!["1.2.0", "1.2.0-rc.1", "1.2.0-beta.1"]);

        // PUT /api/versions/:id updates metadata + replaces changelog + maintains is_latest uniqueness
        let (status, updated) = send_json(
            &app,
            "PUT",
            &format!("/api/versions/{id_rc}"),
            Some(&admin_bearer),
            None,
            Some(
                r#"{"description":"Promoted RC","is_latest":true,"changelog":[{"type":"Changed","text":"updated item"}]}"#,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "put update: {updated}");
        assert_eq!(updated["description"], "Promoted RC");
        assert_eq!(updated["is_latest"], true);
        assert_eq!(updated["changelog"].as_array().unwrap().len(), 1);
        assert_eq!(updated["changelog"][0]["text"], "updated item");

        // Verify previous latest (1.2.0) was unset when id_rc became latest
        let (status, got_final) = send_json(
            &app,
            "GET",
            &format!("/api/versions/{id_final}"),
            None,
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got_final["is_latest"], false);

        // PUT partial metadata without `changelog` keeps existing changelog intact
        let (status, updated_meta) = send_json(
            &app,
            "PUT",
            &format!("/api/versions/{id_rc}"),
            Some(&admin_bearer),
            None,
            Some(r#"{"name":"Backlog2Redmine v1.2.0-rc.1 Hotfix"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(updated_meta["name"], "Backlog2Redmine v1.2.0-rc.1 Hotfix");
        assert_eq!(updated_meta["changelog"][0]["text"], "updated item");

        // PUT unknown id -> 404
        let (status, _) = send_json(
            &app,
            "PUT",
            "/api/versions/999999",
            Some(&admin_bearer),
            None,
            Some(r#"{"description":"nope"}"#),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        // DELETE /api/versions/:id -> 204, then GET -> 404, second DELETE -> 404
        let (status, _) = send_json(
            &app,
            "DELETE",
            &format!("/api/versions/{id_beta}"),
            Some(&admin_bearer),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, _) = send_json(
            &app,
            "GET",
            &format!("/api/versions/{id_beta}"),
            None,
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _) = send_json(
            &app,
            "DELETE",
            &format!("/api/versions/{id_beta}"),
            Some(&admin_bearer),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[test]
    fn is_single_latest_conflict_detects_partial_unique_index() {
        use repo::StoreError;
        let latest = StoreError::Conflict(
            "duplicate key value violates unique constraint \"uq_versions_product_single_latest\""
                .to_string(),
        );
        let version = StoreError::Conflict(
            "duplicate key value violates unique constraint \"uq_versions_product_version_number\""
                .to_string(),
        );
        let db = StoreError::Db(sqlx::Error::RowNotFound);
        assert!(is_single_latest_conflict(&latest));
        assert!(!is_single_latest_conflict(&version));
        assert!(!is_single_latest_conflict(&db));
    }

    #[tokio::test]
    async fn latest_get_backfills_download_url_in_memory_only() {
        let store = Arc::new(InMemoryVersionsStore::default());
        let auth = test_auth();
        let app = test_app(store.clone(), Some(auth.clone()));

        // Seed a latest row with no download_url (simulating a legacy row).
        {
            let mut guard = store.inner.lock().unwrap();
            let id = guard.next_id;
            guard.next_id += 1;
            guard.versions.push(VersionRow {
                id,
                product_slug: "backlog2redmine".to_string(),
                name: "B2R v1.0.0".to_string(),
                description: None,
                version_number: "1.0.0".to_string(),
                is_latest: true,
                release_date: None,
                download_url: None,
                created_at: Utc::now(),
                updated_at: None,
            });
        }

        let (status, latest) = send_json(
            &app,
            "GET",
            "/api/versions/latest?product=b2r",
            None,
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            latest["download_url"],
            "https://github.com/conghiep1997/b2r/releases/download/v1.0.0/Backlog2Redmine-v1.0.0.zip"
        );

        // No write on GET: the persisted row still has no download_url.
        let guard = store.inner.lock().unwrap();
        let row = guard
            .versions
            .iter()
            .find(|v| v.product_slug == "backlog2redmine" && v.version_number == "1.0.0")
            .unwrap();
        assert_eq!(row.download_url, None);
    }
}
