//! Aftermind entry point.

use anyhow::Result;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "aftermind=info".into()),
        )
        .init();

    let config = aftermind::config::Config::load()?;
    aftermind::bot::run(config).await
}
