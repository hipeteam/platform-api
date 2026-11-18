//! Unified production binary for the Pure Rust backend.
//!
//! Mounts every HTTP and WebSocket router (currently Bonkimals / Bonkimals) on a
//! single port. Additional game and platform routers are composed into
//! [`bm_realtime::server::build_router`] as they are ported.

use core_common::init_tracing;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    bm_realtime::server::run().await
}
