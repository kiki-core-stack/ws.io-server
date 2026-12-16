use std::{
    sync::LazyLock,
    time::Duration,
};

use anyhow::Context;
use axum::{
    Router,
    serve,
};
use dotenvy::from_filename;
use kikiutils::{
    env,
    global_allocator::GlobalAllocator,
    logger::{
        init_logger,
        options::LoggerInitOptions,
    },
    task::manager::TaskManager,
};
use tokio::net::TcpListener;

mod clients;
mod collections;
mod libs;
mod namespaces;
mod utils;
mod ws_io;

use self::{
    clients::init_clients,
    libs::auth::{
        realm::init_auth_origins,
        service::init_service_auth_keys,
    },
    utils::http::init_trusted_proxies,
    ws_io::{
        WS_IO_SERVER,
        init_ws_io_and_get_tower_layer,
    },
};

// Constants/Statics
static APP_TASK_MANAGER: LazyLock<TaskManager> = LazyLock::new(TaskManager::new);

#[global_allocator]
static GLOBAL: GlobalAllocator = GlobalAllocator;

// Main
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Production gets its environment from the container.
    if cfg!(debug_assertions) {
        from_filename("./.env.development.local").context("failed to load development environment file")?;
    }

    let logger_guard = init_logger(LoggerInitOptions::from_env()?).context("failed to initialize logger")?;
    tracing::info!(component = "env", "loaded");

    init_auth_origins();
    init_service_auth_keys();
    init_trusted_proxies();
    init_clients().await?;

    let host = env::required("SERVER_HOST")?;
    let port: u16 = env::required_parse("SERVER_PORT")?;
    let listener = TcpListener::bind((host.as_str(), port))
        .await
        .with_context(|| format!("failed to bind {host}:{port}"))?;

    tracing::info!(component = "server", addr = %listener.local_addr()?, "listening");

    let server_task = APP_TASK_MANAGER.spawn_critical(async move |token| {
        let app = Router::new().layer(init_ws_io_and_get_tower_layer());
        // Close ws.io connections before Axum stops accepting new connections.
        let shutdown = async move {
            token.cancelled().await;
            WS_IO_SERVER.shutdown().await;
        };

        serve(listener, app).with_graceful_shutdown(shutdown).await
    });

    // Keep the grace period below the container's stop timeout (10 seconds by default in Docker)
    APP_TASK_MANAGER
        .shutdown_on_signal_or_exit(Duration::from_secs(5), &logger_guard)
        .await?;

    server_task.await??;
    tracing::info!(component = "shutdown", "complete");
    Ok(())
}
