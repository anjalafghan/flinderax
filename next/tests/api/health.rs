use axum::http::StatusCode;
use serde_json::json;

use crate::common::app;

#[tokio::test]
async fn healthz_answers_200_after_select_1() {
    let app = app().await;
    let res = app.get("/healthz").await;
    assert_eq!(res.status, StatusCode::OK);
}

#[tokio::test]
async fn healthz_answers_503_when_the_database_is_gone() {
    let app = app().await;
    app.db.close().await;
    assert_eq!(app.get("/healthz").await.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn unknown_api_path_is_json_404() {
    let app = app().await;
    for res in [app.get("/api/nope").await, app.post("/api/nope/deeper", json!({})).await] {
        assert_eq!(res.status, StatusCode::NOT_FOUND);
        assert_eq!(res.json, json!({"code": "not_found", "message": "Not found", "field": null}));
    }
}

#[tokio::test]
async fn each_test_database_is_migrated_and_independent() {
    let (a, b) = (app().await, app().await);
    a.exec("CREATE TABLE only_in_a (x INTEGER)").await;
    let tables = |name: &'static str| format!("SELECT COUNT(*) FROM sqlite_master WHERE name = '{name}'");
    assert_eq!(a.scalar(&tables("only_in_a")).await, 1);
    assert_eq!(b.scalar(&tables("only_in_a")).await, 0);
    let migrations = a.scalar("SELECT COUNT(*) FROM _sqlx_migrations").await;
    assert_eq!(migrations as usize, sqlx::migrate!().iter().count());
    assert_eq!(a.scalar("PRAGMA foreign_keys").await, 1, "foreign keys stay on in a copy");
}

#[tokio::test]
async fn old_envelope_links_move_to_joy_for_good() {
    let app = app().await;
    let res = app.get("/e/abc_DEF-123").await;
    assert_eq!(res.status, StatusCode::PERMANENT_REDIRECT);
    assert_eq!(res.headers["location"], "/joy/e/abc_DEF-123");
    for bad in ["/e/a.b", "/e/%2F%2Fevil.example", "/e/a%20b"] {
        assert_eq!(app.get(bad).await.status, StatusCode::NOT_FOUND, "{bad}");
    }
}

#[tokio::test]
async fn the_spa_answers_pages_from_index_html_and_404s_missing_files() {
    let dir = std::env::temp_dir().join(format!("joy-next-spa-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><title>joy</title>").unwrap();
    let app = crate::common::app_with(|mut s| { s.static_dir = dir.clone(); s }, |_| axum::Router::new()).await;
    let page = app.get("/joy/slips").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("<title>joy</title>"));
    assert_eq!(app.get("/missing-12345678.js").await.status, StatusCode::NOT_FOUND);
}

/// `/mcp` is the connector's door, and closed unless `JOY_MCP_ENTRY` names the connector
/// (`http/mcp_proxy.rs`): never the web app's page, never a 5xx.
#[tokio::test]
async fn mcp_is_404_without_an_entry() {
    let app = app().await;
    for res in [app.get("/mcp").await, app.post("/mcp", json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).await] {
        assert_eq!(res.status, StatusCode::NOT_FOUND, "{}", res.text);
    }
}

/// The deploy config (`fly.toml`) and the image's entrypoint pin what the cutover relies on: the
/// same Fly app and volume as the old app, local time as IST both ways (serve refuses to start when
/// they differ), next's own database file (never the old app's), and an entrypoint that imports only
/// on the cutover boot, from a copy of the old file (T11-I1), through a temp file renamed on success
/// (preflight F-C2), never twice (a done marker, T11-I2), and ends in an
/// `exec` of a real binary, not of a shell function (F-I1: that exits 127).
#[test]
fn fly_config_matches_the_app() {
    let fly = include_str!("../../fly.toml");
    for line in ["app = 'joy'", "primary_region = 'sin'", "TZ = 'Asia/Kolkata'", "JOY_UTC_OFFSET_MINUTES = '330'", "source = 'joy_data'", "destination = '/data'", "path = '/healthz'", "JOY_OLD_DB_FILE = '/data/joy-app.db'", "BACKUP_DIR = '/data/backups-next'"] {
        assert!(fly.lines().any(|l| l.trim() == line), "fly.toml lacks {line:?}");
    }
    let value = |key: &str| {
        let prefix = format!("{key} = '");
        fly.lines().find_map(|l| l.trim().strip_prefix(&prefix).and_then(|v| v.strip_suffix('\''))).unwrap_or_else(|| panic!("fly.toml has no {key}")).to_string()
    };
    let db_file = value("JOY_DB_FILE");
    assert_eq!(db_file, "/data/next.db");
    assert_eq!(value("DATABASE_URL"), format!("sqlite://{db_file}?mode=rwc"), "the server opens the file the entrypoint checks");
    assert!(!fly.contains("JOY_CUTOVER_IMPORT ="), "the import flag is never in fly.toml: only the cutover deploy passes it (-e)");
    for secret in ["PASETO_KEY =", "DATES_URL_KEY =", "VAPID", "BACKUP_RUN_TOKEN ="] {
        assert!(!fly.contains(secret), "{secret} is a Fly secret, never in fly.toml");
    }

    let entry = include_str!("../../docker-entrypoint.sh");
    for needed in ["JOY_CUTOVER_IMPORT", "refusing to start an empty app", ".importing", "mv ", "/data/next.cutover-done", "refusing to import again", "/data/next-import-src", "--from \"$SRC\""] {
        assert!(entry.contains(needed), "the entrypoint lacks {needed:?}");
    }
    assert!(!entry.contains("--from \"$OLD\""), "the import never opens the old file itself, only its copy");
    assert!(!entry.contains("-shm\" \"$SRC"), "the old -shm is never copied");
    assert!(fly.lines().any(|l| l.trim() == "kill_timeout = '30s'"), "a stop gives the server time to close its database");
    let last = entry.lines().map(str::trim).rev().find(|l| !l.is_empty() && !l.starts_with('#')).unwrap();
    assert!(last.starts_with("exec /usr/local/bin/joy"), "the last line execs the binary itself: {last:?}");
    let execs: Vec<&str> = entry.lines().map(str::trim).filter(|l| l.starts_with("exec ")).collect();
    assert!(execs.iter().all(|l| l.starts_with("exec setpriv ") || l.starts_with("exec /usr/local/bin/joy")), "exec only a real binary: {execs:?}");
}
