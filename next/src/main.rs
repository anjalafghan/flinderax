//! `joy [serve]` runs the server.

use anyhow::{Context, bail};
use joy_next::{config::Config, db, http, state::AppState};
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

enum Command {
    Serve,
}

fn parse_args(args: &[String]) -> anyhow::Result<Command> {
    match args.first().map(String::as_str) {
        None | Some("serve") => Ok(Command::Serve),
        Some(other) => bail!("unknown command {other:?}; use `serve`"),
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
        assert!(parse(&["import", "--from", "old.db"]).is_err());
        assert!(parse(&["backfill"]).is_err());
    }
}
