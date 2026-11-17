use core_common::init_tracing;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();
    bm_realtime::server::run().await
}
