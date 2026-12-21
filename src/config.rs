//! Settings from the environment, under the old app's names, read once at startup. Nothing else in
//! the app reads the environment.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub port: u16,
    /// The built web app (`STATIC_DIR`, default `web/dist`).
    pub static_dir: PathBuf,
    /// Minutes local time is ahead of UTC (`JOY_UTC_OFFSET_MINUTES`; the older
    /// `FLINDERAX_UTC_OFFSET_MINUTES` still works). Default +330, IST.
    pub utc_offset_minutes: i64,
    /// `PASETO_KEY`: standard base64 of exactly 32 bytes, read as the old app reads it, so sessions
    /// it issued keep working.
    pub paseto_key: [u8; 32],
    /// `SIGNUP_CODE`: the code a new account needs. Unset or blank closes sign-ups.
    pub signup_code: String,
    /// The key signed links (photos, calendar invites) are signed with: `DATES_URL_KEY`, else
    /// SHA-256 of the `PASETO_KEY` text, exactly as the old app derives it (see
    /// `jar::api::key_from`), so links it sent keep opening.
    pub url_key: Vec<u8>,
    /// Where the app lives on the web, for links sent to people (`PUBLIC_URL`, default
    /// `https://joy.fly.dev`).
    pub public_url: String,
    /// Where Dates photos live: `JOY_PHOTOS_DIR`, else `joy-photos` beside the database file.
    pub photos_dir: PathBuf,
    /// `WEATHER_FAKE_PERCENT`, for design work: pretend tonight's rain chance is this.
    pub weather_fake_percent: Option<u8>,
    /// `JOY_MCP_ENTRY`: the Claude connector's script (`mcp/src/http.ts`, bundled to `/app/mcp/http.js` in the image). Unset or blank, `/mcp`
    /// is a 404 (`http/mcp_proxy.rs`).
    pub mcp_entry: Option<String>,
    /// `JOY_MCP_BUN`: the Bun that runs it (default `bun`).
    pub mcp_bun: String,
    /// `JOY_MCP_PORT`: the loopback port it listens on (default 3001).
    pub mcp_port: u16,
    /// Where the daily on-volume copy goes (`backup.rs`): `BACKUP_DIR`, else `backups-next` beside
    /// the database file (never the old app's `backups`); `None` for an in-memory database.
    pub backup_dir: Option<PathBuf>,
    /// `BACKUP_KEEP`: how many daily copies are kept (at least 1, default 7).
    pub backup_keep: usize,
    /// The secret the scheduled backup pull sends (`BACKUP_RUN_TOKEN`, else the old app's fallback
    /// `PUSH_RUN_TOKEN`; at least 8 characters). Unset, the `/api/internal` routes are a 404.
    pub backup_run_token: Option<String>,
    /// `PUSH_RUN_TOKEN` (at least 8 characters): the secret of `/api/internal/push/run`. Unset,
    /// that route is a 404.
    pub push_run_token: Option<String>,
    /// `VAPID_PRIVATE_KEY` (base64url) and `VAPID_CONTACT` (`mailto:…`): the push sender's key.
    pub vapid_private_key: Option<String>,
    pub vapid_contact: String,
}

/// The database file a `sqlite:` URL names, or `None` for an in-memory one.
fn database_file(database_url: &str) -> Option<&str> {
    let file = database_url.trim_start_matches("sqlite:").trim_start_matches("//").split('?').next().unwrap_or("");
    let memory = file.is_empty() || file.contains(":memory:") || database_url.contains("mode=memory");
    (!memory).then_some(file)
}

/// `joy-photos` beside the database file a `sqlite:` URL names (`.` when it names none).
fn photos_beside(database_url: &str) -> PathBuf {
    let file = database_url.trim_start_matches("sqlite:").trim_start_matches("//").split('?').next().unwrap_or("");
    std::path::Path::new(file).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("joy-photos")
}

/// `PASETO_KEY` as the old app decodes it: standard base64, 32 bytes.
pub fn parse_paseto_key(text: &str) -> anyhow::Result<[u8; 32]> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| anyhow::anyhow!("Failed to decode PASETO_KEY: {e}"))?;
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| anyhow::anyhow!("PASETO_KEY must decode to exactly 32 bytes"))
}

/// Minutes local time is ahead of UTC: `JOY_UTC_OFFSET_MINUTES`, else the older
/// `FLINDERAX_UTC_OFFSET_MINUTES`, else +330 (IST).
pub fn utc_offset_minutes(get: impl Fn(&str) -> Option<String>) -> i64 {
    ["JOY_UTC_OFFSET_MINUTES", "FLINDERAX_UTC_OFFSET_MINUTES"].iter().find_map(|k| get(k).and_then(|v| v.parse().ok())).unwrap_or(330)
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// `from_env` over any lookup, so tests need not touch the process environment.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let database_url = get("DATABASE_URL").ok_or_else(|| anyhow::anyhow!("DATABASE_URL missing"))?;
        let port = match get("PORT") {
            Some(p) => p.parse().map_err(|_| anyhow::anyhow!("PORT must be a port number, not {p:?}"))?,
            None => 3000,
        };
        let utc_offset_minutes = utc_offset_minutes(&get);
        let paseto_text = get("PASETO_KEY").ok_or_else(|| anyhow::anyhow!("PASETO_KEY missing"))?;
        let paseto_key = parse_paseto_key(&paseto_text)?;
        // PASETO_KEY is set (checked above), so the derivation always yields a key.
        let url_key = crate::jar::api::key_from(get("DATES_URL_KEY"), Some(paseto_text)).unwrap_or_default();
        let photos_dir = get("JOY_PHOTOS_DIR").map(PathBuf::from).unwrap_or_else(|| photos_beside(&database_url));
        Ok(Config {
            public_url: get("PUBLIC_URL").unwrap_or_else(|| "https://joy.fly.dev".into()),
            photos_dir,
            weather_fake_percent: get("WEATHER_FAKE_PERCENT").and_then(|v| v.parse().ok()),
            mcp_entry: get("JOY_MCP_ENTRY").filter(|e| !e.trim().is_empty()),
            mcp_bun: get("JOY_MCP_BUN").unwrap_or_else(|| "bun".into()),
            mcp_port: get("JOY_MCP_PORT").and_then(|p| p.parse().ok()).unwrap_or(3001),
            backup_dir: get("BACKUP_DIR").filter(|d| !d.trim().is_empty()).map(PathBuf::from).or_else(|| {
                database_file(&database_url).map(|f| std::path::Path::new(f).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).join("backups-next"))
            }),
            backup_keep: get("BACKUP_KEEP").and_then(|v| v.parse().ok()).filter(|n| *n >= 1).unwrap_or(7),
            backup_run_token: ["BACKUP_RUN_TOKEN", "PUSH_RUN_TOKEN"].iter().find_map(|k| get(k).filter(|t| t.len() >= 8)),
            push_run_token: get("PUSH_RUN_TOKEN").filter(|t| t.len() >= 8),
            vapid_private_key: get("VAPID_PRIVATE_KEY").filter(|k| !k.trim().is_empty()),
            vapid_contact: get("VAPID_CONTACT").unwrap_or_else(|| "mailto:admin@joy.fly.dev".into()),
            url_key,
            paseto_key,
            signup_code: get("SIGNUP_CODE").unwrap_or_default(),
            database_url,
            port,
            static_dir: get("STATIC_DIR").unwrap_or_else(|| "web/dist".into()).into(),
            utc_offset_minutes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(name, _)| *name == k).map(|(_, v)| v.to_string())
    }

    /// base64 of bytes 0..32.
    const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

    #[test]
    fn defaults_and_old_names() {
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "sqlite://x.db"), ("PASETO_KEY", KEY)])).unwrap();
        assert_eq!((c.port, c.utc_offset_minutes, c.static_dir.to_str().unwrap()), (3000, 330, "web/dist"));
        assert_eq!((c.paseto_key, c.signup_code.as_str()), (core::array::from_fn(|i| i as u8), ""));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY), ("FLINDERAX_UTC_OFFSET_MINUTES", "60"), ("PORT", "3300"), ("SIGNUP_CODE", "x")])).unwrap();
        assert_eq!((c.port, c.utc_offset_minutes, c.signup_code.as_str()), (3300, 60, "x"));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY), ("JOY_UTC_OFFSET_MINUTES", "0"), ("FLINDERAX_UTC_OFFSET_MINUTES", "60")])).unwrap();
        assert_eq!(c.utc_offset_minutes, 0, "the new name wins");
    }

    #[test]
    fn the_link_key_is_dates_url_key_else_derived_from_the_login_key_text() {
        use sha2::{Digest, Sha256};
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY)])).unwrap();
        assert_eq!(c.url_key, Sha256::digest(KEY.as_bytes()).to_vec(), "the old derivation: sha256 of the key's text");
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY), ("DATES_URL_KEY", "links")])).unwrap();
        assert_eq!(c.url_key, b"links");
    }

    #[test]
    fn the_jar_settings_are_read_once_here() {
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "sqlite://data/joy.db?mode=rwc"), ("PASETO_KEY", KEY)])).unwrap();
        assert_eq!((c.public_url.as_str(), c.photos_dir.to_str().unwrap(), c.weather_fake_percent), ("https://joy.fly.dev", "data/joy-photos", None));
        let c = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "sqlite://x.db"),
            ("PASETO_KEY", KEY),
            ("PUBLIC_URL", "http://localhost:3300"),
            ("JOY_PHOTOS_DIR", "/photos"),
            ("WEATHER_FAKE_PERCENT", "80"),
        ]))
        .unwrap();
        assert_eq!((c.public_url.as_str(), c.photos_dir.to_str().unwrap(), c.weather_fake_percent), ("http://localhost:3300", "/photos", Some(80)));
        assert_eq!(photos_beside("sqlite::memory:").to_str().unwrap(), "./joy-photos");
    }

    #[test]
    fn the_connector_settings() {
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY)])).unwrap();
        assert_eq!((c.mcp_entry.as_deref(), c.mcp_bun.as_str(), c.mcp_port), (None, "bun", 3001));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY), ("JOY_MCP_ENTRY", "/app/mcp/src/http.ts"), ("JOY_MCP_BUN", "/usr/local/bin/bun"), ("JOY_MCP_PORT", "3101")])).unwrap();
        assert_eq!((c.mcp_entry.as_deref(), c.mcp_bun.as_str(), c.mcp_port), (Some("/app/mcp/src/http.ts"), "/usr/local/bin/bun", 3101));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY), ("JOY_MCP_ENTRY", " "), ("JOY_MCP_PORT", "web")])).unwrap();
        assert_eq!((c.mcp_entry, c.mcp_port), (None, 3001), "a blank entry is off; a bad port is the default, as the old app read it");
    }

    #[test]
    fn the_backup_settings() {
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "sqlite:///data/next.db?mode=rwc"), ("PASETO_KEY", KEY)])).unwrap();
        assert_eq!((c.backup_dir.as_deref().and_then(|d| d.to_str()), c.backup_keep, c.backup_run_token), (Some("/data/backups-next"), 7, None));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "sqlite:next.db"), ("PASETO_KEY", KEY), ("BACKUP_KEEP", "0"), ("PUSH_RUN_TOKEN", "short")])).unwrap();
        assert_eq!((c.backup_dir.as_deref().and_then(|d| d.to_str()), c.backup_keep, c.backup_run_token), (Some("./backups-next"), 7, None), "keep is at least 1; a short secret is no secret");
        let c = Config::from_lookup(lookup(&[
            ("DATABASE_URL", "sqlite::memory:"),
            ("PASETO_KEY", KEY),
            ("BACKUP_KEEP", "3"),
            ("BACKUP_RUN_TOKEN", "backup-secret"),
            ("PUSH_RUN_TOKEN", "push-secret"),
        ]))
        .unwrap();
        assert_eq!((c.backup_dir, c.backup_keep, c.backup_run_token.as_deref()), (None, 3, Some("backup-secret")), "in memory: no copies");
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "sqlite::memory:"), ("PASETO_KEY", KEY), ("BACKUP_DIR", "/b"), ("PUSH_RUN_TOKEN", "push-secret")])).unwrap();
        assert_eq!((c.backup_dir.as_deref().and_then(|d| d.to_str()), c.backup_run_token.as_deref()), (Some("/b"), Some("push-secret")), "the old fallback secret");
    }

    #[test]
    fn missing_database_or_bad_port_is_an_error() {
        assert!(Config::from_lookup(lookup(&[("PASETO_KEY", KEY)])).is_err());
        assert!(Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PASETO_KEY", KEY), ("PORT", "web")])).is_err());
    }

    #[test]
    fn the_login_key_is_required_and_must_be_32_bytes_of_base64() {
        assert!(Config::from_lookup(lookup(&[("DATABASE_URL", "d")])).is_err());
        assert!(parse_paseto_key("not base64!").is_err());
        assert!(parse_paseto_key("AAEC").is_err(), "3 bytes");
        assert!(parse_paseto_key(KEY).is_ok());
    }
}
