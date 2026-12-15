use std::sync::Arc;

use my_notes_api::{
    ai::AiState, chat::ChatHub, config::Config, db, login_limit::LoginLimiter, routes,
    turnstile::Turnstile, vault::VaultState,
};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Arc::new(Config::load()?);
    init_tracing(&config.log_level);

    let pool = db::connect(&config).await?;
    // Every request is scoped to an account, so the server is unusable
    // without an owner. The add-user CLI can repair this state.
    db::require_owner_account(&pool).await?;
    let vault = VaultState::load(&config.vault_key_file, &pool).await?;
    let turnstile = config
        .turnstile
        .as_ref()
        .map(Turnstile::new)
        .transpose()?
        .map(Arc::new);
    if turnstile.is_some() {
        tracing::info!("cloudflare turnstile enabled for login");
    }
    let ai = Arc::new(AiState::new(config.ai.clone()));
    if ai.is_ready() {
        tracing::info!(
            providers = config.ai.enabled_providers().count(),
            "AI assistant enabled"
        );
    }
    let state = routes::AppState {
        pool,
        config: Arc::clone(&config),
        vault: Arc::new(vault),
        turnstile,
        login_limiter: Arc::new(LoginLimiter::default()),
        vault_unlock_limiter: Arc::new(LoginLimiter::default()),
        chat: Arc::new(ChatHub::new()),
        ai,
    };
    let app = routes::router(state);

    let listener = TcpListener::bind(config.http_addr).await?;
    tracing::info!(addr = %config.http_addr, "my-notes api listening");

    axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

fn init_tracing(level: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .compact()
        .init();
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("shutting down");
}
