//! `lectern` — one binary, explicit modes.
//!
//! `lectern server` and `lectern worker` will eventually share this crate so the two
//! execution modes stay one codebase (Phase 7 adds `worker`). Today: `server`, `migrate`,
//! `seed`.

#![forbid(unsafe_code)]

use std::process::ExitCode;
use std::sync::Arc;

use lectern_api::AppState;
use lectern_core::Config;
use lectern_database::{Database, DbConfig};

type CliResult = Result<(), Box<dyn std::error::Error>>;

#[tokio::main]
async fn main() -> ExitCode {
    init_tracing();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args.first().map(String::as_str) {
        Some("server") => run_server().await,
        Some("migrate") => run_migrate().await,
        Some("seed") => run_seed(&args[1..]).await,
        _ => {
            usage();
            return ExitCode::from(2);
        }
    };

    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "command failed");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();
}

fn usage() {
    tracing::info!("usage: lectern <server|migrate|seed> [--books N]");
}

fn db_config(config: &Config) -> DbConfig {
    DbConfig {
        read_connections: config.read_connections,
        writer_queue: config.writer_queue,
        cache_capacity: config.cache_capacity,
    }
}

async fn run_server() -> CliResult {
    let config = Config::from_env()?;
    tokio::fs::create_dir_all(&config.storage_root).await?;
    if let Some(parent) = config.database_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let db = Database::open(&config.database_path, db_config(&config))?;
    let state = AppState::new(db, Arc::new(config.clone()));
    let app = lectern_api::app(state);

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(bind = %config.bind, database = %config.database_path.display(), "lectern listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("shutdown complete");
    Ok(())
}

async fn run_migrate() -> CliResult {
    let config = Config::from_env()?;
    if let Some(parent) = config.database_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let db = Database::open(&config.database_path, db_config(&config))?;
    db.health().await?;
    db.checkpoint().await?;
    tracing::info!(database = %config.database_path.display(), "schema up to date");
    Ok(())
}

async fn run_seed(args: &[String]) -> CliResult {
    let config = Config::from_env()?;
    if let Some(parent) = config.database_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let count = match flag_value(args, "--books") {
        Some(raw) => raw.parse::<usize>()?,
        None => 1_000,
    };
    let db = Database::open(&config.database_path, db_config(&config))?;
    let books = lectern_database::seed::generate(count, 0x5EED_1234);
    let inserted = db.insert_seed_batch(books).await?;
    tracing::info!(inserted, database = %config.database_path.display(), "seed complete");
    Ok(())
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1).cloned())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::warn!(error = %error, "cannot install Ctrl-C handler");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::warn!(error = %error, "cannot install SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
