//! Switchback API server entrypoint.

use std::sync::Arc;

use anyhow::Context as _;
use switchback_server::build_router;
use switchback_server::config::AppConfig;
use switchback_server::integration::build_app_state;
use switchback_server::telemetry::init_telemetry;
use tokio::net::TcpListener;
use tokio::signal;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    // Install aws-lc-rs TLS provider once before constructing any HTTP clients.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    let config = Arc::new(AppConfig::from_env().context("failed to load configuration")?);
    let telemetry_guard = init_telemetry(&config).context("failed to initialize telemetry")?;

    if config.used_ephemeral_kek {
        tracing::warn!(
            "MASTER_KEK_BASE64 is unset in local mode; generated an ephemeral in-memory KEK"
        );
    }

    let shutdown = CancellationToken::new();
    let state = build_app_state(Arc::clone(&config), shutdown.clone()).await?;
    let app = build_router(state);
    let bind_addr = format!("0.0.0.0:{}", config.port);
    let listener = TcpListener::bind(&bind_addr)
        .await
        .with_context(|| format!("failed to bind TCP listener on {bind_addr}"))?;

    tracing::info!(
        addr = %bind_addr,
        env = %config.app_env.as_str(),
        storage = %config.storage_mode.as_str(),
        provider = %config.provider_mode.as_str(),
        ai = %config.ai_mode.as_str(),
        "switchback-server listening"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(shutdown))
        .await
        .context("HTTP server exited with error")?;

    telemetry_guard.shutdown();
    Ok(())
}

async fn shutdown_signal(token: CancellationToken) {
    let ctrl_c = async {
        if let Err(err) = signal::ctrl_c().await {
            tracing::error!(error = %err, "failed to install SIGINT handler");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to install SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("SIGINT received, shutting down gracefully"),
        () = terminate => tracing::info!("SIGTERM received, shutting down gracefully"),
    }
    token.cancel();
}
