//! Versions & changelog service (port of `app/routes/versions.py` +
//! `app/services/version_service.py`).
//!
//! Mounts at `/api/versions/*`. Hand-rolls a tolerant PEP440-ish version
//! comparison (no external semver dependency) covering `x.y.z[-pre][+build]`.

pub mod repo;

use std::cmp::Ordering;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::PgPool;

use repo::{ChangelogRow, NewChangelogItem, NewVersion, VersionPatch, VersionRow};

const B2R_GITHUB_ORG: &str = "conghiep1997";
const B2R_GITHUB_REPO: &str = "b2r";
const B2R_ASSET_PATTERN: &str = "Backlog2Redmine-v{version}.zip";

const TYPE_ORDER: &[&str] = &[
    "Feature", "Added", "Fix", "Fixed", "Changed", "Update", "General",
];

/// Shared state.
#[derive(Clone)]
pub struct VersionsState {
    pub pool: PgPool,
}

impl VersionsState {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Build the versions router (`/api/versions/*`).
pub fn router(state: VersionsState) -> Router {
    Router::new()
        .route("/api/versions", get(list_versions).post(create_version))
        .route("/api/versions/latest", get(latest_version))
        .route("/api/versions/compare", post(compare))
        .route("/api/versions/:id", get(get_version))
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

// ---------------------------------------------------------------------------
// Version comparison (PEP440-ish subset)
// ---------------------------------------------------------------------------

fn parse_version(s: &str) -> Vec<u64> {
    let s = s.trim();
    let s = s
        .strip_prefix('v')
        .or_else(|| s.strip_prefix('V'))
        .unwrap_or(s);
    // Drop pre-release / build metadata for the numeric comparison.
    let core = s.split(['-', '+']).next().unwrap_or(s);
    core.split('.')
        .map(|p| p.trim().parse::<u64>().unwrap_or(0))
        .collect()
}

fn compare_versions(a: &str, b: &str) -> Ordering {
    let pa = parse_version(a);
    let pb = parse_version(b);
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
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
        other => {
            // Title-case each '-'-separated word.
            other
                .split('-')
                .map(|w| {
                    let mut c = w.chars();
                    match c.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
    }
}

fn build_download_url(version_number: &str, product_slug: &str) -> String {
    let slug = resolve_product(product_slug, None);
    let (org, repo, pattern) = match slug.as_str() {
        "backlog2redmine" => (B2R_GITHUB_ORG, B2R_GITHUB_REPO, B2R_ASSET_PATTERN),
        "table-schema" => ("conghiep1997", "table-schema", "tableschema-v{version}.zip"),
        _ => (
            B2R_GITHUB_ORG,
            Box::leak(slug.clone().into_boxed_str()) as &str,
            Box::leak(format!("{slug}-v{{version}}.zip").into_boxed_str()) as &str,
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
    // Preserve TYPE_ORDER ordering via an ordered Vec of (key, items).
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

async fn load_full(pool: &PgPool, row: VersionRow) -> Result<VersionResponse, sqlx::Error> {
    let cl = repo::changelog(pool, row.id).await?;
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
    let rows = match repo::list(&state.pool, slug.as_deref()).await {
        Ok(r) => r,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };

    // Sort by semver desc (mirrors the Python service).
    let mut sorted = rows;
    sorted.sort_by(|a, b| compare_versions(&b.version_number, &a.version_number));

    let limit = q.limit.clamp(1, 200);
    let page: Vec<VersionRow> = sorted.into_iter().skip(q.offset).take(limit).collect();

    let mut out = Vec::with_capacity(page.len());
    for row in page {
        match load_full(&state.pool, row).await {
            Ok(v) => out.push(v),
            Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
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
    let row = match repo::latest(&state.pool, &slug).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "No latest version found"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };

    // Backfill download_url when missing.
    let row = if row.download_url.is_none() {
        let url = build_download_url(&row.version_number, &slug);
        match repo::update(
            &state.pool,
            row.id,
            &VersionPatch {
                download_url: Some(url),
                ..Default::default()
            },
            None,
        )
        .await
        {
            Ok(Some(updated)) => updated,
            _ => row,
        }
    } else {
        row
    };

    match load_full(&state.pool, row).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    }
}

async fn get_version(State(state): State<VersionsState>, Path(id): Path<i32>) -> Response {
    let row = match repo::get(&state.pool, id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };
    match load_full(&state.pool, row).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    }
}

async fn download_info(State(state): State<VersionsState>, Path(id): Path<i32>) -> Response {
    let row = match repo::get(&state.pool, id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Version not found"),
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };
    let changelog_rows = match repo::changelog(&state.pool, row.id).await {
        Ok(c) => c,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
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

fn default_product() -> String {
    "backlog2redmine".to_string()
}

async fn create_version(
    State(state): State<VersionsState>,
    Json(body): Json<CreateVersionRequest>,
) -> Response {
    let product_slug = resolve_product(&body.product_slug, Some(&body.name));
    let canonical_name = format!("{} v{}", product_prefix(&product_slug), body.version_number);
    let canonical_url = build_download_url(&body.version_number, &product_slug);

    // Existing row?
    let existing =
        match repo::get_by_product_and_number(&state.pool, &product_slug, &body.version_number)
            .await
        {
            Ok(r) => r,
            Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
        };

    if let Some(existing) = existing {
        // Force canonical name + url; preserve existing release_date when present.
        let release_date = if existing.release_date.is_some() {
            existing.release_date
        } else {
            body.release_date
        };
        let changelog = body.changelog.as_ref().map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(idx, it)| NewChangelogItem {
                    type_: it.type_.as_deref(),
                    text: &it.text,
                    level: it.level,
                    order_index: idx as i32,
                })
                .collect::<Vec<_>>()
        });
        let patch = VersionPatch {
            product_slug: Some(product_slug.clone()),
            name: Some(canonical_name),
            description: body.description.clone(),
            version_number: None,
            is_latest: Some(body.is_latest),
            release_date,
            download_url: Some(canonical_url),
        };
        let updated = repo::update(&state.pool, existing.id, &patch, changelog.as_deref());
        return match updated.await {
            Ok(Some(row)) => match load_full(&state.pool, row).await {
                Ok(v) => Json(v).into_response(),
                Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
            },
            Ok(None) => fail(StatusCode::NOT_FOUND, "Version not found"),
            Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
        };
    }

    // Auto-unset is_latest if a strictly newer release already holds it.
    let mut is_latest = body.is_latest;
    if is_latest {
        if let Ok(Some(latest)) = repo::latest(&state.pool, &product_slug).await {
            if is_newer(&latest.version_number, &body.version_number) {
                is_latest = false;
            }
        }
    }

    if is_latest {
        if let Err(e) = repo::clear_latest(&state.pool, &product_slug, None).await {
            return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}"));
        }
    }

    // Build owned changelog strings so NewChangelogItem can borrow them.
    let owned_types: Vec<Option<String>> = body
        .changelog
        .as_ref()
        .map(|items| items.iter().map(|it| it.type_.clone()).collect())
        .unwrap_or_default();
    let owned_texts: Vec<String> = body
        .changelog
        .as_ref()
        .map(|items| items.iter().map(|it| it.text.clone()).collect())
        .unwrap_or_default();
    let owned_levels: Vec<i32> = body
        .changelog
        .as_ref()
        .map(|items| items.iter().map(|it| it.level).collect())
        .unwrap_or_default();

    let changelog_refs: Vec<NewChangelogItem> = (0..owned_texts.len())
        .map(|idx| NewChangelogItem {
            type_: owned_types[idx].as_deref(),
            text: &owned_texts[idx],
            level: owned_levels[idx],
            order_index: idx as i32,
        })
        .collect();

    let new_version = NewVersion {
        product_slug: &product_slug,
        name: &canonical_name,
        description: body.description.as_deref(),
        version_number: &body.version_number,
        is_latest,
        release_date: body.release_date,
        download_url: &canonical_url,
    };

    match repo::insert_with_changelog(&state.pool, &new_version, &changelog_refs).await {
        Ok(row) => match load_full(&state.pool, row).await {
            Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
            Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
        },
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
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
    let latest = match repo::latest(&state.pool, &slug).await {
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
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
    };

    let is_up_to_date =
        compare_versions(&body.current_version, &latest.version_number) != Ordering::Less;

    let cl = match repo::changelog(&state.pool, latest.id).await {
        Ok(c) => c,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")),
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

    #[test]
    fn compares_semver_correctly() {
        assert_eq!(compare_versions("1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(compare_versions("1.2.4", "1.2.3"), Ordering::Greater);
        assert_eq!(compare_versions("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("v2.0.0", "1.9.9"), Ordering::Greater);
        assert_eq!(compare_versions("1.2", "1.2.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.2.3-beta", "1.2.3"), Ordering::Equal); // pre-release ignored
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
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
    fn builds_download_urls() {
        let url = build_download_url("1.8.3", "backlog2redmine");
        assert!(url.contains("conghiep1997/b2r"));
        assert!(url.contains("Backlog2Redmine-v1.8.3.zip"));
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
        // First key should be Feature (TYPE_ORDER index 0).
        let first = grouped.keys().next().unwrap();
        assert_eq!(first, "Feature");
    }
}
