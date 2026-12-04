//! Runs fake-teller on `127.0.0.1:$FAKE_TELLER_PORT` (default 8787).

use anyhow::Context;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let port: u16 = match std::env::var("FAKE_TELLER_PORT") {
        Ok(p) => p
            .parse()
            .with_context(|| format!("FAKE_TELLER_PORT={p:?} is not a port"))?,
        Err(_) => 8787,
    };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .with_context(|| format!("binding 127.0.0.1:{port}"))?;
    tracing::info!(addr = %listener.local_addr()?, "fake-teller listening");
    axum::serve(
        listener,
        fake_teller::router(chrono::Local::now().date_naive()),
    )
    .with_graceful_shutdown(async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::warn!(%err, "cannot listen for ctrl-c; stopping");
        }
    })
    .await
    .context("serving fake-teller")
}
