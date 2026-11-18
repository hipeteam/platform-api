use core_common::{init_tracing, EnvConfig};
use platform_api::app::{build_app, build_platform_state, spawn_startup_tasks};
use std::net::SocketAddr;
use std::sync::Arc;
use tracing::info;

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
    info!("Shutdown signal received; draining connections");
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let cfg = EnvConfig::from_env();
    if let Err(err) = cfg.validate_for_production() {
        tracing::error!("Production configuration error: {err}");
        anyhow::bail!(err);
    }

    info!("CORS allowlist: {}", cfg.cors_origins.join(", "));
    let port = cfg.server_port;

    let state = Arc::new(build_platform_state(cfg)?);
    spawn_startup_tasks(&state);

    let bm_state = state.bm_state.clone();
    let app = build_app(state);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    info!("platform-api listening on {}", listener.local_addr()?);

    let shutdown = async move {
        shutdown_signal().await;
        info!("Graceful shutdown: stopping new Bonkimals rooms and draining (10s)");
        bm_realtime::graceful_shutdown(bm_state, std::time::Duration::from_secs(10)).await;
        info!("Graceful shutdown: Bonkimals drain phase completed");
    };

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await?;

    Ok(())
}
