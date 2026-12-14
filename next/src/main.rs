//! `joy [serve]` runs the server; `joy import --from <old.db> --to <new.db> [--archive <dir>]`
//! copies the old app's data into a new database, archiving what it does not copy into `<dir>`
//! (default: `backups` beside the new database).

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use joy_next::{config::Config, db, http, state::AppState};
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

enum Command {
    Serve,
    Import { from: PathBuf, to: PathBuf, archive: PathBuf },
}

fn parse_args(args: &[String]) -> anyhow::Result<Command> {
    match args.first().map(String::as_str) {
        None | Some("serve") => Ok(Command::Serve),
        Some("import") => {
            let value = |flag: &str| {
                args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned().with_context(|| format!("import needs {flag} <file>"))
            };
            let to = PathBuf::from(value("--to")?);
            let archive = match args.iter().any(|a| a == "--archive") {
                true => PathBuf::from(value("--archive")?),
                false => to.parent().unwrap_or(Path::new(".")).join("backups"),
            };
            Ok(Command::Import { from: value("--from")?.into(), to, archive })
        }
        Some(other) => bail!("unknown command {other:?}; use `serve` or `import --from <old.db> --to <new.db> [--archive <dir>]`"),
    }
}

/// Resolves on Ctrl-C or SIGTERM (what Fly sends on deploy/stop), so in-flight requests finish and
/// the pool closes cleanly, which checkpoints the WAL into the main file.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

async fn serve() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    let pool = db::connect_and_migrate(&config.database_url).await.context("opening the database")?;
    info!("Database connected and migrated");
    db::check_process_offset(db::process_offset_minutes(&pool).await?, config.utc_offset_minutes)?;
    // The unknown-user Argon2 hash, made now rather than by the first wrong name.
    tokio::task::spawn_blocking(http::auth::dummy_hash).await?;
    let app = http::build_router(AppState::new(pool.clone(), &config));
    // The Claude connector at /mcp (a Bun child on loopback, started on first use); off unless
    // JOY_MCP_ENTRY is set.
    http::mcp_proxy::start(&config);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await.with_context(|| format!("could not bind port {}", config.port))?;
    info!("Serving API and web app (from {}) on port {}", config.static_dir.display(), config.port);
    axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await.context("server error")?;
    pool.close().await;
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "joy=info,joy_next=info,tower_http=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();
    dotenvy::dotenv().ok();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args)? {
        Command::Serve => serve().await,
        Command::Import { from, to, archive } => {
            // The only setting the import needs: the local day that names its archives.
            let offset = joy_next::config::utc_offset_minutes(|k| std::env::var(k).ok());
            let today = joy_next::time::today_local(offset);
            let report = joy_next::import::run(&from, &to, &archive, today).await?;
            println!("Imported {} into {}\n\n{report}", from.display(), to.display());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> anyhow::Result<Command> {
        parse_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn commands() {
        assert!(matches!(parse(&[]), Ok(Command::Serve)));
        assert!(matches!(parse(&["serve"]), Ok(Command::Serve)));
        let Ok(Command::Import { from, to, archive }) = parse(&["import", "--to", "data/new.db", "--from", "old.db"]) else { panic!() };
        assert_eq!((from.to_str().unwrap(), to.to_str().unwrap(), archive.to_str().unwrap()), ("old.db", "data/new.db", "data/backups"));
        let Ok(Command::Import { archive, .. }) = parse(&["import", "--from", "o.db", "--to", "n.db", "--archive", "/b"]) else { panic!() };
        assert_eq!(archive.to_str().unwrap(), "/b");
        assert!(parse(&["import", "--from", "o.db", "--to", "n.db", "--archive"]).is_err());
        assert!(parse(&["import", "--from", "old.db"]).is_err());
        assert!(parse(&["backfill"]).is_err());
    }
}
