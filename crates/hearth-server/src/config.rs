//! Server configuration, parsed once from environment variables at startup.

use std::net::SocketAddr;
use std::num::NonZeroU64;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, bail};

/// Paths to the PEM client certificate and key that Teller requires outside sandbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TellerIdentity {
    /// `TELLER_CERT_PATH`.
    pub cert_path: PathBuf,
    /// `TELLER_KEY_PATH`.
    pub key_path: PathBuf,
}

/// Everything the server reads from the environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// `BIND_ADDR`, default `127.0.0.1:8080`.
    pub bind: SocketAddr,
    /// `DATABASE_PATH`, default `hearth.db`. Created if missing.
    pub database_path: PathBuf,
    /// `WEB_DIST`, default `web/dist`. Served with an SPA fallback.
    pub web_dist: PathBuf,
    /// `TELLER_BASE_URL`, default `https://api.teller.io`, without a trailing slash.
    pub teller_base_url: String,
    /// `TELLER_CERT_PATH` and `TELLER_KEY_PATH`. Both or neither.
    pub teller_identity: Option<TellerIdentity>,
    /// `SYNC_INTERVAL_MINUTES`, default 60. `0` disables the background sync.
    pub sync_interval: Option<Duration>,
}

impl Config {
    /// Reads the process environment.
    ///
    /// # Errors
    ///
    /// Returns an error naming the variable that failed to parse.
    pub fn from_env() -> anyhow::Result<Config> {
        Config::from_lookup(|key| std::env::var(key).ok())
    }

    /// Parses configuration from a lookup function, so tests need not touch the environment.
    ///
    /// # Errors
    ///
    /// Returns an error naming the variable that failed to parse.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Config> {
        let bind = match get("BIND_ADDR") {
            Some(v) => v
                .parse()
                .with_context(|| format!("BIND_ADDR={v:?} is not host:port"))?,
            None => SocketAddr::from(([127, 0, 0, 1], 8080)),
        };
        let teller_identity = match (get("TELLER_CERT_PATH"), get("TELLER_KEY_PATH")) {
            (Some(cert), Some(key)) => Some(TellerIdentity {
                cert_path: cert.into(),
                key_path: key.into(),
            }),
            (None, None) => None,
            _ => bail!("set both TELLER_CERT_PATH and TELLER_KEY_PATH, or neither"),
        };
        let minutes = match get("SYNC_INTERVAL_MINUTES") {
            Some(v) => v
                .parse::<u64>()
                .with_context(|| format!("SYNC_INTERVAL_MINUTES={v:?} is not a whole number"))?,
            None => 60,
        };
        let teller_base_url =
            get("TELLER_BASE_URL").unwrap_or_else(|| "https://api.teller.io".to_owned());
        if !(teller_base_url.starts_with("http://") || teller_base_url.starts_with("https://")) {
            bail!("TELLER_BASE_URL={teller_base_url:?} must start with http:// or https://");
        }
        Ok(Config {
            bind,
            database_path: get("DATABASE_PATH")
                .unwrap_or_else(|| "hearth.db".to_owned())
                .into(),
            web_dist: get("WEB_DIST")
                .unwrap_or_else(|| "web/dist".to_owned())
                .into(),
            teller_base_url: teller_base_url.trim_end_matches('/').to_owned(),
            teller_identity,
            sync_interval: NonZeroU64::new(minutes).map(|m| Duration::from_secs(m.get() * 60)),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn parse(vars: &[(&str, &str)]) -> anyhow::Result<Config> {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults() {
        let c = parse(&[]).unwrap();
        assert_eq!(c.bind.to_string(), "127.0.0.1:8080");
        assert_eq!(c.teller_base_url, "https://api.teller.io");
        assert_eq!(c.sync_interval, Some(Duration::from_secs(3600)));
        assert_eq!(c.teller_identity, None);
    }

    #[test]
    fn rejects_half_an_identity_and_bad_numbers() {
        assert!(parse(&[("TELLER_CERT_PATH", "cert.pem")]).is_err());
        assert!(parse(&[("SYNC_INTERVAL_MINUTES", "soon")]).is_err());
        assert!(parse(&[("BIND_ADDR", "localhost")]).is_err());
        assert!(parse(&[("TELLER_BASE_URL", "api.teller.io")]).is_err());
    }

    #[test]
    fn zero_interval_disables_background_sync() {
        let c = parse(&[
            ("SYNC_INTERVAL_MINUTES", "0"),
            ("TELLER_BASE_URL", "http://127.0.0.1:8787/"),
        ])
        .unwrap();
        assert_eq!(c.sync_interval, None);
        assert_eq!(c.teller_base_url, "http://127.0.0.1:8787");
    }
}
