use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, net::IpAddr, path::PathBuf};
use toml::{Table, Value};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub files: FileConfig,
    pub cors: CorsConfig,
    pub rate_limit: RateLimitConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub max_connections: u32,
    pub max_connections_per_address: usize,
    /// Proxies whose X-Forwarded-For is believed. From anyone else the header is ignored.
    pub trusted_proxies: Vec<IpAddr>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DatabaseConfig {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FileConfig {
    pub upload_dir: PathBuf,
    pub export_dir: PathBuf,
    pub megabytes_per_user: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CorsConfig {
    pub allowed_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RateLimitConfig {
    pub enable: bool,
    pub requests_per_minute: usize,
    pub logins_per_minute: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 3000,
            max_connections: 1000,
            max_connections_per_address: 100,
            trusted_proxies: Vec::new(),
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: "sqlite:./data/app.db".into(),
        }
    }
}

impl Default for FileConfig {
    fn default() -> Self {
        Self {
            upload_dir: "./uploads".into(),
            export_dir: "./exports".into(),
            megabytes_per_user: 100,
        }
    }
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            enable: true,
            requests_per_minute: 600,
            logins_per_minute: 10,
        }
    }
}

impl AppConfig {
    /// Defaults, then the file, then `APP_<SECTION>_<KEY>` from the environment.
    pub fn load() -> Result<Self> {
        let named = std::env::var("CONFIG_FILE").ok();
        let path = named.as_deref().unwrap_or("config.toml");
        let file = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound && named.is_none() => String::new(),
            Err(e) => return Err(AppError::Internal(format!("can't read {path}: {e}"))),
        };
        let variables = std::env::vars_os().filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        });
        Self::from_sources(&file, variables).map_err(|e| {
            AppError::Internal(format!("the settings from {path} and APP_ variables: {e}"))
        })
    }

    pub fn from_sources(
        file: &str,
        variables: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self> {
        let invalid = |e: &dyn std::fmt::Display| AppError::Internal(e.to_string());
        let mut settings: Table = file.parse().map_err(|e| invalid(&e))?;

        let known = Table::try_from(AppConfig::default()).map_err(|e| invalid(&e))?;
        for (name, raw) in variables {
            let Some(name) = name.strip_prefix("APP_").map(str::to_lowercase) else {
                continue;
            };
            // `rate_limit` has an underscore too, so the name can't just be cut at the first one.
            let found = known.keys().find_map(|section| {
                let key = name.strip_prefix(section.as_str())?.strip_prefix('_')?;
                Some((section.clone(), key.to_string()))
            });
            let Some((section, key)) = found else {
                continue;
            };
            let table = settings
                .entry(section)
                .or_insert_with(|| Value::Table(Table::new()));
            if let Some(table) = table.as_table_mut() {
                table.insert(key, parse_value(&raw));
            }
        }

        let config: AppConfig = settings.try_into().map_err(|e| invalid(&e))?;
        config.check()?;
        Ok(config)
    }

    fn check(&self) -> Result<()> {
        let limits = [
            (
                "server.max_connections",
                self.server.max_connections as usize,
            ),
            (
                "server.max_connections_per_address",
                self.server.max_connections_per_address,
            ),
            (
                "rate_limit.requests_per_minute",
                self.rate_limit.requests_per_minute,
            ),
            (
                "rate_limit.logins_per_minute",
                self.rate_limit.logins_per_minute,
            ),
        ];
        if let Some((name, _)) = limits.iter().find(|(_, limit)| *limit == 0) {
            return Err(AppError::Internal(format!("{name} must be above 0")));
        }
        if !self.database.url.starts_with("sqlite:") {
            return Err(AppError::Internal(
                "database.url has to start with sqlite:".into(),
            ));
        }
        for origin in &self.cors.allowed_origins {
            let is_origin = origin.parse::<axum::http::Uri>().is_ok_and(|uri| {
                uri.scheme().is_some() && uri.authority().is_some() && !origin.ends_with('/')
            });
            if !is_origin {
                return Err(AppError::Internal(format!(
                    "cors.allowed_origins has {origin:?}, which isn't an origin like https://example.com"
                )));
            }
        }
        Ok(())
    }
}

/// `8080`, `false` and `["a", "b"]` mean what they mean in TOML. Anything else is a string.
fn parse_value(raw: &str) -> Value {
    format!("value = {raw}")
        .parse::<Table>()
        .ok()
        .and_then(|mut table| table.remove("value"))
        .unwrap_or_else(|| Value::String(raw.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(file: &str, env: &[(&str, &str)]) -> Result<AppConfig> {
        let variables = env
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()));
        AppConfig::from_sources(file, variables)
    }

    #[test]
    fn the_environment_beats_the_file_and_the_file_beats_the_defaults() {
        let file = "[server]\nport = 4000\n[rate_limit]\nrequests_per_minute = 50\n";
        let env = [
            ("APP_SERVER_PORT", "5000"),
            ("APP_DATABASE_URL", "sqlite:/tmp/x.db"),
            ("APP_RATE_LIMIT_LOGINS_PER_MINUTE", "3"),
            ("APP_SERVER_TRUSTED_PROXIES", r#"["10.0.0.1"]"#),
        ];
        let config = load(file, &env).unwrap();
        assert_eq!(config.server.port, 5000);
        assert_eq!(config.rate_limit.requests_per_minute, 50);
        assert_eq!(config.rate_limit.logins_per_minute, 3);
        assert_eq!(config.database.url, "sqlite:/tmp/x.db");
        assert_eq!(
            config.server.trusted_proxies,
            ["10.0.0.1".parse::<IpAddr>().unwrap()]
        );
        assert_eq!(config.server.host, "127.0.0.1");
    }

    #[test]
    fn a_misspelt_key_or_a_useless_limit_stops_the_server() {
        assert!(load("[rate_limit]\nrequests_per_minuit = 5\n", &[]).is_err());
        assert!(load("", &[("APP_RATE_LIMIT_ENABEL", "false")]).is_err());
        assert!(load("", &[("APP_ENV", "production")]).is_ok());
        assert!(load("[rate_limit]\nlogins_per_minute = 0\n", &[]).is_err());
        assert!(load("[database]\nurl = \"postgres://localhost\"\n", &[]).is_err());
        assert!(load("[cors]\nallowed_origins = [\"example.com\"]\n", &[]).is_err());
        assert!(load("[cors]\nallowed_origins = [\"https://example.com\"]\n", &[]).is_ok());
    }

    #[test]
    fn the_config_in_the_repository_loads() {
        load(include_str!("../../../config.toml"), &[]).unwrap();
    }
}
