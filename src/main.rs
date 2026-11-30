use std::{
    env,
    process,
    time::Duration,
};

use anyhow::Context;
use axum::{
    Router,
    serve,
};
use dotenvy::from_filename;
use kikiutils::{
    global_allocator::GlobalAllocator,
    logger::{
        init_logger,
        options::LoggerInitOptions,
    },
    task::manager::{
        ShutdownOutcome,
        TaskManager,
    },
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

    // Drop the guard before `exit` so the queued logs are flushed
    let logger_guard = init_logger(LoggerInitOptions::from_env()?).context("failed to initialize logger")?;
    tracing::info!(component = "env", "loaded");

    // Load the auth settings; panics when any is missing
    init_auth_origins();
    init_service_auth_keys();

    // Connect to the APIs, MongoDB and Redis
    init_clients().await?;

    let server_host = env::var("SERVER_HOST").context("SERVER_HOST is not set")?;
    let server_port_value = env::var("SERVER_PORT").context("SERVER_PORT is not set")?;
    let server_port = server_port_value
        .parse::<u16>()
        .with_context(|| format!("invalid SERVER_PORT: {server_port_value}"))?;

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
    let outcome = tasks.shutdown_on_signal(Duration::from_secs(5)).await?;
    if !matches!(outcome, ShutdownOutcome::Completed) {
        tracing::warn!(component = "shutdown", ?outcome, "shutdown did not complete");
        drop(logger_guard);
        process::exit(130);
    }

    server.await??;
    tracing::info!(component = "shutdown", "complete");
    Ok(())
}
