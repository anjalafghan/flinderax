//! `joy [serve]` runs the server. Two one-off commands read the database beside it (they run on the
//! server over `fly ssh`, see `docs/backups.md`):
//!
//! - `joy snapshot <path>`: a consistent, integrity-checked copy of the live database;
//! - `joy errors [--days N]`: server-error counts per day and route (default 7 days, at most 30).
//!
//! Two more serve the 3D keepsakes (`tools/keepsakes3d`): `joy keepsakes` lists the kept dates one can
//! be made for, `joy keepsake <date id> <folder>` puts a finished one on its date (it writes).

use anyhow::{Context, bail};
use joy::{config::Config, db, http, state::AppState};
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

enum Command {
    Serve,
    Snapshot(std::path::PathBuf),
    Errors { days: i64 },
    Keepsakes,
    Keepsake { date: i64, from: std::path::PathBuf },
    Cards,
    CardArt { card: String, from: std::path::PathBuf },
}

fn parse_args(args: &[String]) -> anyhow::Result<Command> {
    match args.first().map(String::as_str) {
        None | Some("serve") => Ok(Command::Serve),
        Some("snapshot") => match &args[1..] {
            [path] if !path.starts_with('-') => Ok(Command::Snapshot(path.into())),
            _ => bail!("usage: joy snapshot <path>"),
        },
        Some("errors") => match &args[1..] {
            [] => Ok(Command::Errors { days: 7 }),
            [flag, n] if flag == "--days" => Ok(Command::Errors { days: n.parse().context("--days needs a number")? }),
            _ => bail!("usage: joy errors [--days N]"),
        },
        Some("keepsakes") if args.len() == 1 => Ok(Command::Keepsakes),
        Some("keepsake") => match &args[1..] {
            [id, from] => Ok(Command::Keepsake { date: id.parse().context("the date id must be a number")?, from: from.into() }),
            _ => bail!("usage: joy keepsake <date id> <folder>"),
        },
        Some("cards") if args.len() == 1 => Ok(Command::Cards),
        Some("card-art") => match &args[1..] {
            [card, from] => Ok(Command::CardArt { card: card.clone(), from: from.into() }),
            _ => bail!("usage: joy card-art <card id> <folder>"),
        },
        Some(other) => bail!("unknown command {other:?}; use `serve`, `snapshot <path>`, `errors [--days N]`, `keepsakes`, `keepsake <date id> <folder>`, `cards` or `card-art <card id> <folder>`"),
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
    let listener = tokio::net::TcpListener::bind((config.host, config.port)).await.with_context(|| format!("could not bind {}:{}", config.host, config.port))?;
    info!("Serving API and web app (from {}) on {}:{}", config.static_dir.display(), config.host, config.port);
    axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await.context("server error")?;
    pool.close().await;
    Ok(())
}

/// `joy snapshot`: needs only the database, so no login key or other secret.
async fn snapshot(path: &std::path::Path) -> anyhow::Result<()> {
    let url = joy::cli::database_url(|k| std::env::var(k).ok())?;
    joy::cli::snapshot(&url, path).await?;
    eprintln!("snapshot written to {}", path.display());
    Ok(())
}

/// `joy errors`: one line per day, status and route, or a line saying there are none.
async fn errors(days: i64) -> anyhow::Result<()> {
    let url = joy::cli::database_url(|k| std::env::var(k).ok())?;
    let offset = joy::config::utc_offset_minutes(|k| std::env::var(k).ok());
    let today = joy::time::local_date(joy::time::now_utc(), offset);
    let rows = joy::cli::errors(&url, days, today).await?;
    if rows.is_empty() {
        println!("no server errors in the last {days} days");
    } else {
        println!("server errors in the last {days} days:");
        for row in rows {
            println!("{}", row.line());
        }
    }
    Ok(())
}

/// `joy keepsakes`: the kept dates a keepsake can be made for, as JSON.
async fn keepsakes() -> anyhow::Result<()> {
    let url = joy::cli::database_url(|k| std::env::var(k).ok())?;
    let offset = joy::config::utc_offset_minutes(|k| std::env::var(k).ok());
    println!("{}", serde_json::to_string(&joy::keepsake::list(&url, offset).await?)?);
    Ok(())
}

/// `joy keepsake`: puts a finished one on its date.
async fn keepsake(date: i64, from: &std::path::Path) -> anyhow::Result<()> {
    let url = joy::cli::database_url(|k| std::env::var(k).ok())?;
    let photos = std::env::var("JOY_PHOTOS_DIR").map(Into::into).unwrap_or_else(|_| joy::config::photos_beside(&url));
    joy::keepsake::put(&url, &photos, date, from).await?;
    println!("keepsake put on date {date}");
    Ok(())
}

/// `joy cards`: the cards 3D pictures can be made for, as JSON.
async fn cards() -> anyhow::Result<()> {
    let url = joy::cli::database_url(|k| std::env::var(k).ok())?;
    println!("{}", serde_json::to_string(&joy::card_art::list(&url).await?)?);
    Ok(())
}

/// `joy card-art`: puts finished pictures on their card.
async fn card_art(card: &str, from: &std::path::Path) -> anyhow::Result<()> {
    let url = joy::cli::database_url(|k| std::env::var(k).ok())?;
    let photos = std::env::var("JOY_PHOTOS_DIR").map(Into::into).unwrap_or_else(|_| joy::config::photos_beside(&url));
    joy::card_art::put(&url, &photos, card, from).await?;
    println!("pictures put on card {card}");
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    joy::memory::give_back_what_is_freed();
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "joy=info,joy=info,tower_http=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();
    dotenvy::dotenv().ok();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args)? {
        Command::Serve => serve().await,
        Command::Snapshot(path) => snapshot(&path).await,
        Command::Errors { days } => errors(days).await,
        Command::Keepsakes => keepsakes().await,
        Command::Keepsake { date, from } => keepsake(date, &from).await,
        Command::Cards => cards().await,
        Command::CardArt { card, from } => card_art(&card, &from).await,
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
        assert!(matches!(parse(&["snapshot", "/tmp/x.db"]), Ok(Command::Snapshot(p)) if p.to_str() == Some("/tmp/x.db")));
        assert!(parse(&["snapshot"]).is_err() && parse(&["snapshot", "a", "b"]).is_err() && parse(&["snapshot", "--help"]).is_err());
        assert!(matches!(parse(&["errors"]), Ok(Command::Errors { days: 7 })));
        assert!(matches!(parse(&["errors", "--days", "30"]), Ok(Command::Errors { days: 30 })));
        assert!(matches!(parse(&["keepsakes"]), Ok(Command::Keepsakes)));
        assert!(matches!(parse(&["keepsake", "67", "/tmp/k"]), Ok(Command::Keepsake { date: 67, .. })));
        assert!(parse(&["keepsake", "x", "/tmp/k"]).is_err() && parse(&["keepsake", "67"]).is_err());
        assert!(parse(&["errors", "--days"]).is_err() && parse(&["errors", "--days", "x"]).is_err() && parse(&["errors", "7"]).is_err());
        assert!(parse(&["import", "--from", "old.db"]).is_err());
        assert!(parse(&["backfill"]).is_err());
    }
}
