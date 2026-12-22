//! Remote MCP at `/mcp`, served from Joy's own machine instead of a second Fly app (ported from the
//! old app's `src/mcp_proxy.rs`; money-first cutover Task 6). Settings come from [`Config`].
//!
//! The MCP tools are TypeScript (`mcp/src/http.ts`), so Joy starts them under Bun as a child process
//! listening only on loopback, and forwards `/mcp` to it. The Bun side checks the caller's scoped API
//! token against `/api/token-info` on every request and calls Joy back over loopback with that same
//! token, so scopes, audit rows and the privacy rules all apply exactly as for any other token call.
//!
//! A caller without a live API token gets a 401 here, before Bun is started or the body read: a
//! stranger must not be able to wake the machine's largest process, or keep it awake.
//!
//! Off unless `JOY_MCP_ENTRY` names the script (the Docker image sets it); `/mcp` is then a 404.
//!
//! Bun is started by the first `/mcp` request, not at boot, and stopped after `IDLE` without one: it
//! is the machine's largest steady memory user (~50 MB) for a connector used now and then. The first
//! call after a quiet spell waits for it to start. The MCP server is stateless (no sessions), so
//! stopping it loses nothing.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use tracing::{error, info, warn};

use crate::{config::Config, db::tokens, state::AppState, time::to_rfc3339};

/// Bigger bodies are refused here before they reach Bun (the same limit http.ts applies).
const MAX_BODY: usize = 1_000_000;

/// Headers passed to Bun. Anything else (cookies above all) stays behind: the MCP side only ever
/// authenticates with the Bearer token.
const REQUEST_HEADERS: [HeaderName; 6] = [
    header::AUTHORIZATION,
    header::CONTENT_TYPE,
    header::ACCEPT,
    HeaderName::from_static("mcp-session-id"),
    HeaderName::from_static("mcp-protocol-version"),
    HeaderName::from_static("last-event-id"),
];

const RESPONSE_HEADERS: [HeaderName; 4] = [
    header::CONTENT_TYPE,
    header::WWW_AUTHENTICATE,
    header::ALLOW,
    HeaderName::from_static("mcp-session-id"),
];

/// Everything the Bun child's environment holds: it starts from a cleared one (the server's holds
/// `PASETO_KEY`, `DATES_URL_KEY`, `DATABASE_URL` and the job tokens, none of which the connector
/// needs: it only calls the API back with the caller's own token). `PATH` and `HOME` are passed
/// through for Bun itself; the rest are set here.
const CHILD_ENV: [&str; 7] = ["PATH", "HOME", "PORT", "JOY_MCP_BIND", "JOY_URL", "JOY_MCP_HOSTS", "NODE_ENV"];

/// How long Bun may sit unused before it is stopped.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// How long a request waits for a starting Bun to listen.
const START_WAIT: Duration = Duration::from_secs(15);

struct Sidecar {
    port: u16,
    client: reqwest::Client,
    bun: String,
    entry: String,
    hosts: String,
    joy_url: String,
    /// The running child, if any.
    child: tokio::sync::Mutex<Option<tokio::process::Child>>,
    /// Seconds since `epoch` of the last `/mcp` request.
    last_used: AtomicU64,
    epoch: Instant,
}

static SIDECAR: OnceLock<Sidecar> = OnceLock::new();

impl Sidecar {
    fn touch(&self) {
        self.last_used.store(self.epoch.elapsed().as_secs(), Ordering::Relaxed);
    }

    fn idle_for(&self) -> Duration {
        Duration::from_secs(self.epoch.elapsed().as_secs().saturating_sub(self.last_used.load(Ordering::Relaxed)))
    }

    /// Starts Bun unless it is already running, then waits until it accepts connections.
    async fn ensure_running(&self) -> bool {
        let mut slot = self.child.lock().await;
        if let Some(child) = slot.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                Ok(Some(status)) => warn!("MCP: exited ({status}); starting again"),
                Err(e) => warn!("MCP: lost the process: {e}; starting again"),
            }
        }
        let mut command = tokio::process::Command::new(&self.bun);
        command.env_clear();
        for name in ["PATH", "HOME"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            .arg("run")
            .arg(&self.entry)
            .env("PORT", self.port.to_string())
            .env("JOY_MCP_BIND", "127.0.0.1")
            .env("JOY_URL", &self.joy_url)
            .env("JOY_MCP_HOSTS", &self.hosts)
            .env("NODE_ENV", "production")
            .kill_on_drop(true);
        // Nothing beyond the list may be added here (the environment was cleared above).
        let extra = command.as_std().get_envs().find(|(k, _)| !CHILD_ENV.iter().any(|c| k == c)).map(|(k, _)| k.to_owned());
        if let Some(name) = extra {
            error!("MCP: refusing to pass {name:?} to the connector");
            return false;
        }
        let spawned = command.spawn();
        match spawned {
            Ok(child) => *slot = Some(child),
            Err(e) => {
                error!("MCP: could not start {}: {e}", self.bun);
                *slot = None;
                return false;
            }
        }
        let started = Instant::now();
        while started.elapsed() < START_WAIT {
            if tokio::net::TcpStream::connect(("127.0.0.1", self.port)).await.is_ok() {
                info!("MCP: started on 127.0.0.1:{} in {} ms", self.port, started.elapsed().as_millis());
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        warn!("MCP: not listening after {} s", START_WAIT.as_secs());
        false
    }

    /// Stops Bun when nobody has used `/mcp` for `IDLE`.
    async fn stop_if_idle(&self) {
        if self.idle_for() < IDLE {
            return;
        }
        let mut slot = self.child.lock().await;
        if let Some(mut child) = slot.take() {
            let _ = child.kill().await;
            info!("MCP: stopped after {} min unused", IDLE.as_secs() / 60);
        }
    }
}

/// The host Claude connects to (`joy.fly.dev`, or `localhost:3000` locally), from `PUBLIC_URL`.
/// Bun's DNS-rebinding check only accepts requests whose Host is in this list.
fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split('/').next()?.trim();
    (!host.is_empty()).then(|| host.to_string())
}

/// The Hosts Bun accepts: `PUBLIC_URL`'s, and `localhost:<port>` for a local run (next's
/// `PUBLIC_URL` always has a value, so the old "else localhost" fallback would never apply). A
/// rebinding attack arrives under the attacker's own host name, never `localhost`.
fn allowed_hosts(public_url: &str, joy_port: u16) -> String {
    let local = format!("localhost:{joy_port}");
    match host_of(public_url) {
        Some(h) if h != local => format!("{h},{local}"),
        _ => local,
    }
}

/// Readies the Bun MCP server: it is started by the first `/mcp` request and stopped when idle.
/// Off (and `/mcp` a 404) unless `JOY_MCP_ENTRY` is set. Bun calls Joy back over loopback on
/// `config.port`.
pub fn start(config: &Config) {
    let Some(entry) = config.mcp_entry.clone() else { return };
    let client = match reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(55)).build() {
        Ok(c) => c,
        Err(e) => {
            error!("MCP: could not build the loopback client: {e}");
            return;
        }
    };
    let sidecar = Sidecar {
        port: config.mcp_port,
        client,
        bun: config.mcp_bun.clone(),
        entry,
        hosts: allowed_hosts(&config.public_url, config.port),
        joy_url: format!("http://127.0.0.1:{}", config.port),
        child: tokio::sync::Mutex::new(None),
        last_used: AtomicU64::new(0),
        epoch: Instant::now(),
    };
    if SIDECAR.set(sidecar).is_err() {
        return;
    }
    tokio::spawn(async {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if let Some(s) = SIDECAR.get() {
                s.stop_if_idle().await;
            }
        }
    });
}

/// Whether the request carries an API token that is live now (Bun checks it again, with its scopes).
async fn has_live_token(state: &AppState, headers: &HeaderMap) -> sqlx::Result<bool> {
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    let Some(token) = given.filter(|t| t.starts_with("joy_")) else { return Ok(false) };
    Ok(tokens::live(&state.db, &tokens::hash_token(token), &to_rfc3339(state.now())).await?.is_some())
}

/// `GET | POST | DELETE /mcp`: passed to the Bun server with the original Host.
pub async fn proxy(State(state): State<AppState>, req: Request) -> Response {
    let Some(sidecar) = SIDECAR.get() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match has_live_token(&state, req.headers()).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")], "Unauthorized").into_response(),
        Err(e) => return crate::http::error::AppError::from(e).into_response(),
    }
    sidecar.touch();
    if !sidecar.ensure_running().await {
        return (StatusCode::SERVICE_UNAVAILABLE, "MCP is starting, try again").into_response();
    }
    let (parts, body) = req.into_parts();
    let Ok(body) = axum::body::to_bytes(body, MAX_BODY).await else {
        return (StatusCode::PAYLOAD_TOO_LARGE, "Request too large").into_response();
    };
    let mut out = sidecar
        .client
        .request(parts.method.clone(), format!("http://127.0.0.1:{}/mcp", sidecar.port))
        .body(body);
    for name in REQUEST_HEADERS.iter().chain([&header::HOST]) {
        if let Some(value) = parts.headers.get(name) {
            out = out.header(name, value);
        }
    }
    let res = match out.send().await {
        Ok(r) => {
            sidecar.touch();
            r
        }
        Err(e) => {
            // Never log the request: the URL is fixed, and the headers carry the token.
            warn!("MCP: sidecar unreachable: {}", if e.is_timeout() { "timeout" } else { "connect" });
            return (StatusCode::SERVICE_UNAVAILABLE, "MCP is starting, try again").into_response();
        }
    };
    let status = res.status();
    let mut builder = Response::builder().status(status);
    for name in &RESPONSE_HEADERS {
        if let Some(value) = res.headers().get(name) {
            builder = builder.header(name, value);
        }
    }
    let bytes = match res.bytes().await {
        Ok(b) => b,
        Err(_) => return (StatusCode::BAD_GATEWAY, "MCP response failed").into_response(),
    };
    builder.body(Body::from(bytes)).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for `bun run <entry>`: a tiny HTTP server on `$PORT`.
    fn fake_bun(dir: &std::path::Path) -> String {
        let path = dir.join("fake-bun.sh");
        // It records the environment it was given, then serves.
        std::fs::write(&path, "#!/bin/sh\nenv > \"$(dirname \"$0\")/env.txt\"\nexec python3 -m http.server \"$PORT\" --bind 127.0.0.1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn the_sidecar_starts_on_first_use_and_stops_when_idle() {
        let dir = std::env::temp_dir().join(format!("joy-mcp-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let s = Sidecar {
            port,
            client: reqwest::Client::new(),
            bun: fake_bun(&dir),
            entry: "unused".into(),
            hosts: "localhost".into(),
            joy_url: "http://127.0.0.1:1".into(),
            child: tokio::sync::Mutex::new(None),
            last_used: AtomicU64::new(0),
            epoch: Instant::now(),
        };
        assert!(s.child.lock().await.is_none(), "nothing runs before the first request");
        s.touch();
        assert!(s.ensure_running().await, "started on demand");
        assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok());
        // The child gets a cleared environment plus only what it needs: no server secret (the
        // login key, the link key, the database, the backup and push tokens) ever reaches it.
        let env = std::fs::read_to_string(dir.join("env.txt")).unwrap();
        let keys: Vec<&str> = env.lines().filter_map(|l| l.split_once('=').map(|(k, _)| k)).collect();
        // `sh` itself adds PWD, SHLVL and `_`.
        let shell = ["PWD", "OLDPWD", "SHLVL", "_"];
        for k in &keys {
            assert!(CHILD_ENV.contains(k) || shell.contains(k), "{k} reached the MCP child");
        }
        for secret in ["PASETO_KEY", "DATES_URL_KEY", "DATABASE_URL", "SIGNUP_CODE", "BACKUP_RUN_TOKEN", "PUSH_RUN_TOKEN", "VAPID_PRIVATE_KEY", "FLY_API_TOKEN"] {
            assert!(!keys.contains(&secret), "{secret}");
        }
        assert!(env.contains("JOY_URL=http://127.0.0.1:1\n") && keys.contains(&"PATH"), "{env}");
        assert!(s.ensure_running().await, "a second request reuses it");
        // Used a moment ago: kept.
        s.stop_if_idle().await;
        assert!(s.child.lock().await.is_some());
        // Unused for longer than IDLE: stopped.
        let s = Sidecar { epoch: Instant::now() - IDLE - Duration::from_secs(5), last_used: AtomicU64::new(0), ..s };
        s.stop_if_idle().await;
        assert!(s.child.lock().await.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn only_a_live_api_token_reaches_the_connector() {
        let db = crate::test_support::db().await;
        sqlx::query("INSERT INTO users (user_id, user_name, user_password, user_role) VALUES ('u', 'u', 'x', 'user')").execute(&db).await.unwrap();
        for (id, token, expires, revoked) in [("a", "joy_live", None, None), ("b", "joy_old", Some("2026-01-01T00:00:00Z"), None), ("c", "joy_off", None, Some("2026-01-01T00:00:00Z"))] {
            sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes, created_at, expires_at, revoked_at) VALUES (?, 'u', 't', ?, '[]', '2025-12-01T00:00:00Z', ?, ?)")
                .bind(id).bind(tokens::hash_token(token)).bind(expires).bind(revoked).execute(&db).await.unwrap();
        }
        let state = AppState::for_tests(db);
        for (auth, want) in [(None, false), (Some("Bearer joy_live"), true), (Some("Bearer joy_old"), false), (Some("Bearer joy_off"), false), (Some("Bearer joy_made_up"), false), (Some("joy_live"), false), (Some("Bearer v4.local.x"), false)] {
            let mut h = HeaderMap::new();
            if let Some(a) = auth {
                h.insert(header::AUTHORIZATION, a.parse().unwrap());
            }
            assert_eq!(has_live_token(&state, &h).await.unwrap(), want, "{auth:?}");
        }
    }

    #[test]
    fn host_of_strips_scheme_and_path() {
        assert_eq!(super::host_of("https://joy.fly.dev/").as_deref(), Some("joy.fly.dev"));
        assert_eq!(super::host_of("http://localhost:3050").as_deref(), Some("localhost:3050"));
        assert_eq!(super::host_of("https://"), None);
    }

    #[test]
    fn hosts_are_the_public_one_and_localhost() {
        assert_eq!(allowed_hosts("https://joy.fly.dev", 8080), "joy.fly.dev,localhost:8080");
        assert_eq!(allowed_hosts("http://localhost:3300", 3300), "localhost:3300");
        assert_eq!(allowed_hosts("https://", 3000), "localhost:3000");
    }
}
