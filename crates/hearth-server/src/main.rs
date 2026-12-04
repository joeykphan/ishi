use anyhow::Context;
use hearth_server::config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let config = Config::from_env().context("reading configuration")?;
    let pool = hearth_server::db::open(&config.database_path).await?;
    tracing::info!(db = %config.database_path.display(), "database ready");
    pool.close().await;
    Ok(())
}
