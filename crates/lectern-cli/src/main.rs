//! `lectern` — one binary, explicit modes.
//!
//! `server`, `worker`, `migrate` and `seed` share one binary so the execution modes stay
//! one codebase. The worker runs in its own process on purpose: untrusted parsing never
//! shares a runtime with public reads (`S-6`).

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use lectern_api::AppState;
use lectern_core::Config;
use lectern_database::{Database, DbConfig};
use lectern_storage::Storage;
use lectern_worker::Worker;

type CliResult = Result<(), Box<dyn std::error::Error>>;

#[tokio::main]
async fn main() -> ExitCode {
    init_tracing();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args.first().map(String::as_str) {
        Some("server") => run_server().await,
        Some("worker") => run_worker().await,
        Some("migrate") => run_migrate().await,
        Some("seed") => run_seed(&args[1..]).await,
        Some("init") => run_init(&args[1..]).await,
        Some("backup") => run_backup(&args[1..]).await,
        Some("restore") => run_restore(&args[1..]).await,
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
    tracing::info!(
        "usage: lectern <init|server|worker|migrate|seed|backup|restore> \
         [--env-file PATH] [--storage-root DIR] [--db PATH] [--bind ADDR] \
         [--admin-password PW] [--force] [--books N] [--to DIR] [--from DIR]"
    );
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

    let storage = Arc::new(Storage::new(&config.storage_root, config.max_upload_bytes));
    storage.ensure_layout().await?;

    let db = Database::open(&config.database_path, db_config(&config))?;
    let state = AppState::new(db, Arc::new(config.clone()), storage);
    let app = lectern_api::app(state);

    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(bind = %config.bind, database = %config.database_path.display(), "lectern listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("shutdown complete");
    Ok(())
}

/// Drains validation jobs until a shutdown signal arrives. One job at a time, bounded
/// memory, and a failed job is recorded rather than retried forever.
async fn run_worker() -> CliResult {
    let config = Config::from_env()?;
    let storage = Arc::new(Storage::new(&config.storage_root, config.max_upload_bytes));
    storage.ensure_layout().await?;
    if let Some(parent) = config.database_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let db = Database::open(&config.database_path, db_config(&config))?;
    let requeued = db.requeue_running().await?;
    tracing::info!(requeued, "worker started");

    let worker = Worker::new(Arc::clone(&db), storage);
    let shutdown = shutdown_signal();
    tokio::pin!(shutdown);

    loop {
        tokio::select! {
            () = &mut shutdown => break,
            outcome = worker.tick() => match outcome {
                Ok(Some(done)) => {
                    if let Some(error) = done.error {
                        tracing::warn!(job_id = done.job_id, book_id = done.book_id, %error, "validation failed");
                    }
                }
                Ok(None) => tokio::time::sleep(Duration::from_millis(500)).await,
                Err(error) => {
                    tracing::error!(%error, "worker tick failed");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            },
        }
    }

    db.checkpoint().await?;
    tracing::info!("worker shutdown complete");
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

/// First-run setup: create the layout, migrate the database, write an environment file with
/// a generated token (or the supplied password), and print the credential once.
///
/// The credential is written with mode 0600. It is never logged after this command.
async fn run_init(args: &[String]) -> CliResult {
    let env_path =
        PathBuf::from(flag_value(args, "--env-file").unwrap_or_else(|| ".env".to_string()));
    let force = args.iter().any(|arg| arg == "--force");
    if env_path.exists() && !force {
        return Err(format!(
            "{} already exists; pass --force to replace it",
            env_path.display()
        )
        .into());
    }

    let storage_root = PathBuf::from(
        flag_value(args, "--storage-root")
            .or_else(|| std::env::var("LECTERN_STORAGE_ROOT").ok())
            .unwrap_or_else(|| "/srv/lectern".to_string()),
    );
    let database_path = PathBuf::from(
        flag_value(args, "--db")
            .or_else(|| std::env::var("LECTERN_DB").ok())
            .unwrap_or_else(|| storage_root.join("db/lectern.sqlite").display().to_string()),
    );
    let bind = flag_value(args, "--bind")
        .or_else(|| std::env::var("LECTERN_BIND").ok())
        .unwrap_or_else(|| "127.0.0.1:8080".to_string());
    let max_upload_bytes: u64 = flag_value(args, "--max-upload-bytes")
        .or_else(|| std::env::var("LECTERN_MAX_UPLOAD_BYTES").ok())
        .unwrap_or_else(|| (200 * 1024 * 1024).to_string())
        .parse()?;

    let (credential_line, password_mode) = match flag_value(args, "--admin-password")
        .or_else(|| std::env::var("LECTERN_ADMIN_PASSWORD").ok())
    {
        Some(password) => {
            if password.len() < 12 {
                return Err("--admin-password must be at least 12 characters".into());
            }
            (format!("LECTERN_ADMIN_PASSWORD={password}"), true)
        }
        None => (
            format!("LECTERN_ADMIN_TOKEN={}", generate_token().await?),
            false,
        ),
    };

    let config = Config {
        bind: bind
            .parse()
            .map_err(|_| format!("invalid --bind address: {bind}"))?,
        database_path: database_path.clone(),
        storage_root: storage_root.clone(),
        static_dir: PathBuf::from("web/dist"),
        read_connections: 8,
        writer_queue: 64,
        max_catalogue_requests: 128,
        max_transfers: 64,
        page_size: 25,
        page_size_max: 100,
        cache_capacity: 2048,
        admin_token: None,
        admin_password: None,
        max_upload_bytes,
    };
    config.validate()?;

    tokio::fs::create_dir_all(&storage_root).await?;
    let storage = Storage::new(&storage_root, max_upload_bytes);
    storage.ensure_layout().await?;
    if let Some(parent) = database_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let db = Database::open(&database_path, db_config(&config))?;
    db.checkpoint().await?;

    let contents = format!(
        "# Generated by `lectern init`\n\
         {credential_line}\n\
         LECTERN_BIND={bind}\n\
         LECTERN_DB={}\n\
         LECTERN_STORAGE_ROOT={}\n\
         LECTERN_STATIC_DIR=web/dist\n\
         LECTERN_MAX_UPLOAD_BYTES={max_upload_bytes}\n",
        database_path.display(),
        storage_root.display()
    );
    // The secret goes to the file only. Printing it would put it in shell history, systemd
    // logs or a CI transcript; the operator can read the file.
    write_private(&env_path, contents.as_bytes()).await?;
    tracing::info!(
        env_file = %env_path.display(),
        database = %database_path.display(),
        credential_kind = if password_mode { "password" } else { "token" },
        "init complete; credentials are in the environment file (mode 0600)"
    );
    Ok(())
}

async fn write_private(path: &Path, bytes: &[u8]) -> CliResult {
    tokio::fs::write(path, bytes).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = tokio::fs::metadata(path).await?.permissions();
        permissions.set_mode(0o600);
        tokio::fs::set_permissions(path, permissions).await?;
    }
    Ok(())
}

async fn generate_token() -> Result<String, Box<dyn std::error::Error>> {
    use std::fmt::Write as _;
    use tokio::io::AsyncReadExt;

    let mut bytes = [0u8; 32];
    tokio::fs::File::open("/dev/urandom")
        .await?
        .read_exact(&mut bytes)
        .await?;
    let mut token = String::with_capacity(64);
    for byte in bytes {
        let _ = write!(token, "{byte:02x}");
    }
    Ok(token)
}

/// Consistent SQLite snapshot plus every published artefact, with a checksum manifest.
async fn run_backup(args: &[String]) -> CliResult {
    let target = flag_value(args, "--to").ok_or_else(|| "backup requires --to DIR".to_string())?;
    let config = Config::from_env()?;
    let storage = Storage::new(&config.storage_root, config.max_upload_bytes);
    storage.ensure_layout().await?;
    if let Some(parent) = config.database_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let db = Database::open(&config.database_path, db_config(&config))?;
    db.checkpoint().await?;
    let report = lectern_backup::create(&db, &storage, Path::new(&target)).await?;
    tracing::info!(
        target = %target,
        database_bytes = report.database_bytes,
        files = report.files,
        bytes = report.bytes,
        "backup complete"
    );
    Ok(())
}

/// Restores the database and published files. Refuses an existing database without
/// `--force`; the runbook requires the units to be stopped first.
async fn run_restore(args: &[String]) -> CliResult {
    let source =
        flag_value(args, "--from").ok_or_else(|| "restore requires --from DIR".to_string())?;
    let force = args.iter().any(|arg| arg == "--force");
    let config = Config::from_env()?;

    let expected = config.storage_root.join("db/lectern.sqlite");
    if config.database_path != expected {
        return Err(format!(
            "restore expects LECTERN_DB={} (the database inside the storage root); got {}",
            expected.display(),
            config.database_path.display()
        )
        .into());
    }

    let storage = Storage::new(&config.storage_root, config.max_upload_bytes);
    let report = lectern_backup::restore(Path::new(&source), &storage, force).await?;
    tracing::info!(
        source = %source,
        files = report.files,
        bytes = report.bytes,
        "restore complete; start the server and worker"
    );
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
