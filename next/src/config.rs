//! Settings from the environment, under the old app's names. Later stages add the keys, photo
//! folder and the Jar's settings here.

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
        let utc_offset_minutes = ["JOY_UTC_OFFSET_MINUTES", "FLINDERAX_UTC_OFFSET_MINUTES"]
            .iter()
            .find_map(|k| get(k).and_then(|v| v.parse().ok()))
            .unwrap_or(330);
        Ok(Config {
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

    #[test]
    fn defaults_and_old_names() {
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "sqlite://x.db")])).unwrap();
        assert_eq!((c.port, c.utc_offset_minutes, c.static_dir.to_str().unwrap()), (3000, 330, "web/dist"));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("FLINDERAX_UTC_OFFSET_MINUTES", "60"), ("PORT", "3300")])).unwrap();
        assert_eq!((c.port, c.utc_offset_minutes), (3300, 60));
        let c = Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("JOY_UTC_OFFSET_MINUTES", "0"), ("FLINDERAX_UTC_OFFSET_MINUTES", "60")])).unwrap();
        assert_eq!(c.utc_offset_minutes, 0, "the new name wins");
    }

    #[test]
    fn missing_database_or_bad_port_is_an_error() {
        assert!(Config::from_lookup(lookup(&[])).is_err());
        assert!(Config::from_lookup(lookup(&[("DATABASE_URL", "d"), ("PORT", "web")])).is_err());
    }
}
