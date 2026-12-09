//! Settings from the environment, under the old app's names. The Jar reads its photo folder
//! (`JOY_PHOTOS_DIR`) and `PUBLIC_URL` itself, per request, as the old app did.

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
        Ok(Config {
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
