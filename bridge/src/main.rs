use antigravity_mobile_bridge::{
    antigravity::{spawn_transcript_watcher, AntigravityClient},
    config::BridgeConfig,
    events::EventBus,
    quota::QuotaManager,
    resign::ResignManager,
    routes::{build_router, AppState},
};
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,antigravity_mobile_bridge=debug")),
        )
        .init();

    let config = BridgeConfig::load_or_create()?;
    let bind_addr = config.bind_addr()?;
    let events = EventBus::new(256);

    let antigravity = AntigravityClient::new(config.clone())?;
    let quota = QuotaManager::new(config.clone(), events.clone())?;
    let resign = ResignManager::new(config.clone(), events.clone())?;

    spawn_transcript_watcher(config.antigravity_brain_dir(), events.clone());
    quota.clone().spawn_background_poller();
    resign.clone().spawn_scheduler();

    let agy_status = antigravity.status().await;
    info!(
        connected = agy_status.connected,
        address = ?agy_status.address,
        version = ?agy_status.ls_version,
        "Antigravity desktop status"
    );

    info!("Bridge listening on http://{bind_addr}");
    info!("Pairing page: {}/pair", config.resolved_base_url());
    info!("AltStore/SideStore source: {}/ios/source.json", config.resolved_base_url());
    info!("Pairing URI: {}", config.pairing_uri());

    let state = AppState {
        config,
        antigravity,
        quota,
        resign,
        events,
    };

    let app = build_router(state);
    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
