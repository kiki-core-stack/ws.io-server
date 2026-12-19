use anyhow::Context;

pub(crate) mod apis;
pub(crate) mod mongodb;
pub(crate) mod redis;

pub(crate) async fn init() -> anyhow::Result<()> {
    apis::init().context("failed to initialize API clients")?;
    mongodb::init().await.context("failed to initialize mongodb")?;
    redis::init().await.context("failed to initialize redis")?;
    Ok(())
}
