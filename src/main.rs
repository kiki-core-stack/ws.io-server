use std::time::Duration;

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
    ws_io::{
        WS_IO_SERVER,
        init_ws_io_and_get_tower_layer,
    },
};

// Constants/Statics
#[global_allocator]
static GLOBAL: GlobalAllocator = GlobalAllocator;

// Main
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Load the env file in development; production gets its variables from the container
    if cfg!(debug_assertions) {
        from_filename("./.env.development.local").context("failed to load development environment file")?;
    }

    // Keep the guard alive until shutdown finishes so the queued logs are flushed
    let logger_guard = init_logger(LoggerInitOptions::from_env()?).context("failed to initialize logger")?;
    tracing::info!(component = "env", "loaded");

    // Load the auth settings; panics when any is missing
    init_auth_origins();
    init_service_auth_keys();

    // Connect to the APIs, MongoDB and Redis
    init_clients().await?;

    let server_host = env::required("SERVER_HOST")?;
    let server_port: u16 = env::required_parse("SERVER_PORT")?;

    let listener = TcpListener::bind((server_host.as_str(), server_port))
        .await
        .with_context(|| format!("failed to bind {server_host}:{server_port}"))?;

    tracing::info!(component = "server", addr = %listener.local_addr()?, "listening");

    // The server ending for any reason cancels the whole manager; on shutdown, close the ws.io connections before
    // stopping accepting
    let tasks = TaskManager::new();
    let server = tasks.spawn_critical(async move |token| {
        serve(listener, Router::new().layer(init_ws_io_and_get_tower_layer()))
            .with_graceful_shutdown(async move {
                token.cancelled().await;
                WS_IO_SERVER.shutdown().await;
            })
            .await
    });

    // Keep the grace period below the container's stop timeout (10 seconds by default in Docker)
    tasks
        .shutdown_on_signal_or_exit(Duration::from_secs(5), &logger_guard)
        .await?;

    server.await??;
    tracing::info!(component = "shutdown", "complete");
    Ok(())
}
