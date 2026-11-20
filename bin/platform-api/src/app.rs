//! Sole Composition Root for `platform-api`.
//!
//! Connects the database lazily (`DbPool::from_url`), always mounts all platform
//! and game routers regardless of DB cold-start state, runs migrations + admin
//! seeding + hourly nonce cleanup in the background, and wraps the final router
//! with metrics, security headers, body limits, and the CORS allowlist.

use api_contracts::{HealthStatusDto, ReadyChecksDto, ReadyStatusDto};
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderValue, StatusCode},
    middleware as axum_mw,
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use core_auth::{seed_admin_if_configured, AuthRouterState, AuthService, LoginRateLimiter};
use core_common::EnvConfig;
use core_db::{DbError, DbPool};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::middleware::{
    metrics_middleware, require_configured_db, security_headers_middleware, PlatformMetrics,
};

const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const UNCONFIGURED_LAZY_PG_URL: &str =
    "postgres://unconfigured:unconfigured@127.0.0.1:1/unconfigured";

#[derive(Clone)]
pub struct PlatformAppState {
    pub cfg: EnvConfig,
    pub auth_service: Arc<AuthService>,
    pub db: Option<Arc<DbPool>>,
    pub migrations_applied: Arc<AtomicBool>,
    pub metrics: Arc<PlatformMetrics>,
    pub login_limiter: Arc<LoginRateLimiter>,
    pub bm_state: Arc<bm_realtime::AppState>,
}

/// Build the shared application state without blocking on DB TCP connections.
pub fn build_platform_state(cfg: EnvConfig) -> Result<PlatformAppState, DbError> {
    let auth_service = Arc::new(AuthService::from_config(&cfg));
    let db = match cfg.database_url.as_deref() {
        Some(url) => Some(Arc::new(DbPool::from_url_with_max_connections(
            url,
            cfg.db_max_connections,
        )?)),
        None => None,
    };

    let bm_state =
        bm_realtime::build_bm_state(auth_service.clone(), db.clone(), cfg.cors_origins.clone());

    Ok(PlatformAppState {
        cfg,
        auth_service,
        db,
        migrations_applied: Arc::new(AtomicBool::new(false)),
        metrics: Arc::new(PlatformMetrics::default()),
        login_limiter: Arc::new(LoginRateLimiter::default()),
        bm_state,
    })
}

/// Spawn background simulation ticks, DB migrations, admin seeding, and hourly nonce cleanup.
pub fn spawn_startup_tasks(state: &PlatformAppState) {
    bm_realtime::spawn_background_tasks(state.bm_state.clone());

    if let Some(db) = state.db.clone() {
        let migrations_applied = state.migrations_applied.clone();
        let auth_service = state.auth_service.clone();

        tokio::spawn(async move {
            // Retry migration briefly so Render/Supabase cold-start wakeups recover cleanly.
            for attempt in 1..=3 {
                match db.run_migrations().await {
                    Ok(()) => {
                        migrations_applied.store(true, Ordering::SeqCst);
                        tracing::info!("Database migrations applied");
                        if let Err(err) = seed_admin_if_configured(&db).await {
                            tracing::warn!("Admin seeding skipped/failed: {err}");
                        }
                        match svc_ai_hub::presets::seed_preset_providers(db.pool()).await {
                            Ok(inserted) if inserted > 0 => {
                                tracing::info!("Seeded {inserted} AI Gateway preset providers");
                            }
                            Ok(_) => {}
                            Err(err) => {
                                tracing::warn!("AI Gateway preset seeding skipped/failed: {err}");
                            }
                        }
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(
                            "Background database migration attempt {attempt}/3 failed: {err}"
                        );
                        if attempt < 3 {
                            tokio::time::sleep(Duration::from_secs(2)).await;
                        }
                    }
                }
            }

            let mut interval = tokio::time::interval(Duration::from_secs(3600));
            // Skip immediate first tick; wait one hour before periodic cleanup.
            interval.tick().await;
            loop {
                interval.tick().await;
                match auth_service.cleanup_expired_nonces(&db).await {
                    Ok(removed) => {
                        if removed > 0 {
                            tracing::info!("Cleaned up {removed} expired ticket nonces");
                        }
                    }
                    Err(err) => {
                        tracing::warn!("Hourly nonce cleanup failed: {err}");
                    }
                }
            }
        });
    } else {
        tracing::warn!("DATABASE_URL not set; DB-backed endpoints will return 503");
    }
}

async fn health_check() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(HealthStatusDto {
            status: "ok".to_string(),
            service: "platform-api".to_string(),
        }),
    )
}

async fn ready_check(State(state): State<Arc<PlatformAppState>>) -> impl IntoResponse {
    let database_status = match state.db.as_deref() {
        Some(db) => match db.health_check().await {
            Ok(()) => "ok",
            Err(error) => {
                tracing::warn!("Readiness database check failed: {error}");
                "unavailable"
            }
        },
        None => "not_configured",
    };

    let migrations_ok = state.migrations_applied.load(Ordering::SeqCst);
    let migrations_status = if migrations_ok {
        "applied"
    } else {
        "unavailable"
    };
    let ready = database_status == "ok" && migrations_ok;
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (
        status,
        Json(ReadyStatusDto {
            status: if ready {
                "ready".to_string()
            } else {
                "not_ready".to_string()
            },
            checks: ReadyChecksDto {
                database: database_status.to_string(),
                migrations: migrations_status.to_string(),
            },
        }),
    )
}

async fn metrics_endpoint(State(state): State<Arc<PlatformAppState>>) -> Response {
    let migrations_ok = state.migrations_applied.load(Ordering::SeqCst);
    let active_rooms = state.bm_state.room_manager.list_rooms().len();
    let body = state.metrics.render_prometheus(migrations_ok, active_rooms);
    let mut resp = (StatusCode::OK, body).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
    );
    resp
}

fn guard_db_router(router: Router, db_configured: bool) -> Router {
    if db_configured {
        router
    } else {
        router.route_layer(axum_mw::from_fn_with_state(false, require_configured_db))
    }
}

/// Compose ALL platform and game routers unconditionally at boot.
pub fn build_app(state: Arc<PlatformAppState>) -> Router {
    let db_configured = state.db.is_some();

    let shared_db = match state.db.clone() {
        Some(db) => db,
        None => Arc::new(
            DbPool::from_url(UNCONFIGURED_LAZY_PG_URL)
                .expect("static unconfigured lazy postgres URL must parse"),
        ),
    };
    let pool = shared_db.pool().clone();

    let auth_state = Arc::new(AuthRouterState::new(
        state.auth_service.clone(),
        state.db.clone(),
        state.login_limiter.clone(),
        state.cfg.trusted_proxies.clone(),
        state.cfg.is_production(),
    ));

    let gateway_state = svc_ai_hub::gateway::AiHubState::from_env(pool.clone());
    let ai_gateway = guard_db_router(
        svc_ai_hub::gateway::router(gateway_state.clone()),
        db_configured,
    );
    let ai_admin = guard_db_router(
        svc_ai_hub::admin_router(svc_ai_hub::AiHubAdminState::with_gateway(
            pool.clone(),
            state.auth_service.clone(),
            gateway_state,
        )),
        db_configured,
    );
    let agentflow = guard_db_router(
        svc_agentflow::router(svc_agentflow::AgentFlowState::new(
            pool.clone(),
            state.auth_service.clone(),
        )),
        db_configured,
    );
    let love_lab = guard_db_router(
        svc_love_lab::router(
            svc_love_lab::LoveLabState::new(shared_db, state.auth_service.clone())
                .with_secure_cookies(state.cfg.is_production())
                .with_trusted_proxies(state.cfg.trusted_proxies.clone()),
        ),
        db_configured,
    );
    let versions = guard_db_router(
        svc_versions::router(svc_versions::VersionsState::with_auth(
            pool.clone(),
            state.auth_service.clone(),
        )),
        db_configured,
    );
    let assets = guard_db_router(
        svc_assets::router(svc_assets::AssetsState::new(state.auth_service.clone())),
        db_configured,
    );
    let anima = guard_db_router(
        anima_arena::router(anima_arena::AnimaState::with_security(
            pool.clone(),
            state.auth_service.clone(),
            state.cfg.cors_origins.clone(),
        )),
        db_configured,
    );
    let slither = guard_db_router(
        slither_arena::router(slither_arena::SlitherState::with_security(
            pool,
            state.auth_service.clone(),
            state.cfg.cors_origins.clone(),
        )),
        db_configured,
    );

    let core_routes = Router::new()
        .route("/api/health", get(health_check))
        .route("/api/ready", get(ready_check))
        .route("/metrics", get(metrics_endpoint))
        .with_state(state.clone());

    let app = core_routes
        .merge(core_auth::router(auth_state))
        .merge(bm_realtime::build_bm_router(state.bm_state.clone()))
        .merge(ai_gateway)
        .merge(agentflow)
        .merge(love_lab)
        .merge(versions)
        .merge(assets)
        .merge(anima)
        .merge(slither)
        // Mounted as fallback so `core_auth`'s `/api/ai-hub/auth/me` (which checks cookies +
        // DB revocation) takes precedence without colliding with `svc_ai_hub::admin_router`.
        .fallback_service(ai_admin)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(axum_mw::from_fn(security_headers_middleware))
        .layer(axum_mw::from_fn_with_state(
            state.metrics.clone(),
            metrics_middleware,
        ));

    crate::cors::apply(app, &state.cfg.cors_origins)
}
