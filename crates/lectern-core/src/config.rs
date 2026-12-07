//! Process configuration: parsed once at startup, validated before anything binds a port.
//!
//! Environment variables only, so the deployment has one source of truth and no config
//! file parser to audit. Invalid configuration is a startup failure, never a runtime
//! surprise (`O-7`).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{key} is invalid: {value:?} is not a {expected}")]
    Parse {
        key: &'static str,
        expected: &'static str,
        value: String,
    },
    #[error("{0}")]
    Invalid(String),
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Public listener address. Defaults to loopback; the tunnel is the only public path.
    pub bind: SocketAddr,
    pub database_path: PathBuf,
    /// Root of the content layout described in docs/storage.md.
    pub storage_root: PathBuf,
    /// Compiled frontend assets. Missing directory is a 404, not a crash.
    pub static_dir: PathBuf,
    /// Concurrent read connections. Bounded by `validate`.
    pub read_connections: usize,
    /// Bounded queue in front of the single writer thread.
    pub writer_queue: usize,
    /// In-flight catalogue requests allowed before the server answers 503.
    pub max_catalogue_requests: usize,
    /// In-flight PDF transfers. Unused until Phase 6, reserved by config now.
    pub max_transfers: usize,
    pub page_size: u32,
    pub page_size_max: u32,
    /// Bounded metadata cache entries (`N-4`).
    pub cache_capacity: usize,
    /// Bearer token for the admin surface. `None` disables admin routes entirely.
    pub admin_token: Option<String>,
    /// Optional admin password, accepted as the bearer credential instead of a token.
    /// Exactly one of `admin_token` / `admin_password` may be set.
    pub admin_password: Option<String>,
    /// Hard ceiling for a single upload, enforced before and during the byte stream.
    pub max_upload_bytes: u64,
}

impl Config {
    /// Development defaults; every value can be overridden by environment variable.
    pub fn from_env() -> Result<Self, ConfigError> {
        let config = Self {
            bind: env_or("LECTERN_BIND", parse_addr("127.0.0.1:8080"))?,
            database_path: PathBuf::from(env_string(
                "LECTERN_DB",
                "/srv/lectern/db/lectern.sqlite",
            )),
            storage_root: PathBuf::from(env_string("LECTERN_STORAGE_ROOT", "/srv/lectern")),
            static_dir: PathBuf::from(env_string("LECTERN_STATIC_DIR", "web/dist")),
            read_connections: env_or("LECTERN_READ_CONNECTIONS", 8)?,
            writer_queue: env_or("LECTERN_WRITER_QUEUE", 64)?,
            max_catalogue_requests: env_or("LECTERN_MAX_CATALOGUE_REQUESTS", 128)?,
            max_transfers: env_or("LECTERN_MAX_TRANSFERS", 64)?,
            page_size: env_or("LECTERN_PAGE_SIZE", 25)?,
            page_size_max: env_or("LECTERN_PAGE_SIZE_MAX", 100)?,
            cache_capacity: env_or("LECTERN_CACHE_CAPACITY", 2048)?,
            admin_token: env_string_opt("LECTERN_ADMIN_TOKEN"),
            admin_password: env_string_opt("LECTERN_ADMIN_PASSWORD"),
            max_upload_bytes: env_or("LECTERN_MAX_UPLOAD_BYTES", 200 * 1024 * 1024)?,
        };
        config.validate()?;
        Ok(config)
    }

    /// Constraints that protect the memory and concurrency budgets in docs/performance-budget.md.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.page_size == 0 {
            return Err(ConfigError::Invalid("page_size must be at least 1".into()));
        }
        if self.page_size_max > 500 {
            return Err(ConfigError::Invalid(format!(
                "page_size_max is {}; the catalogue query plan is only verified up to 500",
                self.page_size_max
            )));
        }
        if self.page_size > self.page_size_max {
            return Err(ConfigError::Invalid(format!(
                "page_size ({}) exceeds page_size_max ({})",
                self.page_size, self.page_size_max
            )));
        }
        if self.read_connections == 0 || self.read_connections > 128 {
            return Err(ConfigError::Invalid(format!(
                "read_connections must be 1..=128, got {}",
                self.read_connections
            )));
        }
        if self.writer_queue == 0 || self.writer_queue > 4096 {
            return Err(ConfigError::Invalid(format!(
                "writer_queue must be 1..=4096, got {}",
                self.writer_queue
            )));
        }
        if self.max_catalogue_requests == 0 {
            return Err(ConfigError::Invalid(
                "max_catalogue_requests must be at least 1".into(),
            ));
        }
        if self.cache_capacity == 0 {
            return Err(ConfigError::Invalid(
                "cache_capacity must be at least 1".into(),
            ));
        }
        if self.max_upload_bytes == 0 || self.max_upload_bytes > 2 * 1024 * 1024 * 1024 {
            return Err(ConfigError::Invalid(format!(
                "max_upload_bytes must be 1..=2147483648, got {}",
                self.max_upload_bytes
            )));
        }
        if let Some(token) = self.admin_token.as_deref() {
            if token.len() < 16 {
                return Err(ConfigError::Invalid(
                    "admin_token must be at least 16 characters when set".into(),
                ));
            }
        }
        if let Some(password) = self.admin_password.as_deref() {
            if password.len() < 12 {
                return Err(ConfigError::Invalid(
                    "admin_password must be at least 12 characters when set".into(),
                ));
            }
        }
        if self.admin_token.is_some() && self.admin_password.is_some() {
            return Err(ConfigError::Invalid(
                "set only one of LECTERN_ADMIN_TOKEN and LECTERN_ADMIN_PASSWORD".into(),
            ));
        }
        Ok(())
    }
}

fn env_string(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_string_opt(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|value| !value.is_empty())
}

fn parse_addr(value: &str) -> SocketAddr {
    // Fall back to loopback rather than a public bind: fail-safe by default.
    value
        .parse()
        .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 8080)))
}

fn env_or<T>(key: &'static str, default: T) -> Result<T, ConfigError>
where
    T: FromStr,
{
    match std::env::var(key) {
        Ok(raw) => raw.parse().map_err(|_| ConfigError::Parse {
            key,
            expected: "value",
            value: raw,
        }),
        Err(_) => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> Config {
        Config {
            bind: "127.0.0.1:0".parse().expect("addr"),
            database_path: PathBuf::from("test.sqlite"),
            storage_root: PathBuf::from("storage"),
            static_dir: PathBuf::from("web/dist"),
            read_connections: 4,
            writer_queue: 8,
            max_catalogue_requests: 16,
            max_transfers: 8,
            page_size: 20,
            page_size_max: 100,
            cache_capacity: 64,
            admin_token: Some("0123456789abcdef".to_string()),
            admin_password: None,
            max_upload_bytes: 1024,
        }
    }

    #[test]
    fn accepts_a_coherent_configuration() {
        assert!(valid().validate().is_ok());
    }

    #[test]
    fn rejects_page_size_above_maximum() {
        let config = Config {
            page_size: 200,
            ..valid()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn rejects_zero_page_size() {
        let config = Config {
            page_size: 0,
            ..valid()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn rejects_unbounded_read_pool() {
        let config = Config {
            read_connections: 10_000,
            ..valid()
        };
        assert!(config.validate().is_err());
    }
}
