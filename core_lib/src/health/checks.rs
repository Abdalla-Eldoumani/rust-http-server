use crate::config::FileConfig;
use serde::Serialize;
use sqlx::SqlitePool;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use time::OffsetDateTime;
use tracing::error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Healthy,
    Degraded,
    Unhealthy,
}

/// Anyone can read this, so the message is one of ours. The real error goes to the log.
#[derive(Debug, Clone, Serialize)]
pub struct ComponentHealth {
    pub status: HealthStatus,
    pub message: &'static str,
    pub response_time_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemHealth {
    pub overall_status: HealthStatus,
    pub components: BTreeMap<&'static str, ComponentHealth>,
    #[serde(with = "time::serde::rfc3339")]
    pub timestamp: OffsetDateTime,
    pub uptime_seconds: u64,
    pub version: &'static str,
}

/// Every check does the thing it reports on, so each of them can fail.
#[derive(Clone)]
pub struct HealthChecker {
    database: SqlitePool,
    uploads: PathBuf,
    exports: PathBuf,
    started: Instant,
}

impl HealthChecker {
    pub const COMPONENTS: [&'static str; 3] = ["database", "exports", "uploads"];

    pub fn new(database: SqlitePool, files: &FileConfig) -> Self {
        Self {
            database,
            uploads: files.upload_dir.clone(),
            exports: files.export_dir.clone(),
            started: Instant::now(),
        }
    }

    pub async fn check_all(&self) -> SystemHealth {
        let mut components = BTreeMap::new();
        for name in Self::COMPONENTS {
            if let Some(health) = self.check_component(name).await {
                components.insert(name, health);
            }
        }
        SystemHealth {
            overall_status: components
                .values()
                .map(|health| health.status)
                .max()
                .unwrap_or(HealthStatus::Healthy),
            components,
            timestamp: OffsetDateTime::now_utc(),
            uptime_seconds: self.started.elapsed().as_secs(),
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    pub async fn check_component(&self, name: &str) -> Option<ComponentHealth> {
        let start = Instant::now();
        let (worked, message) = match name {
            "database" => (
                self.query().await,
                ["Answering", "Answering slowly", "Not answering"],
            ),
            "uploads" => (
                write_to(&self.uploads).await,
                ["Writable", "Writable, slowly", "Not writable"],
            ),
            "exports" => (
                write_to(&self.exports).await,
                ["Writable", "Writable, slowly", "Not writable"],
            ),
            _ => return None,
        };
        let took = start.elapsed();

        let status = match worked {
            Err(e) => {
                error!("health check of {name}: {e}");
                HealthStatus::Unhealthy
            }
            Ok(()) if took.as_secs() >= 1 => HealthStatus::Degraded,
            Ok(()) => HealthStatus::Healthy,
        };
        Some(ComponentHealth {
            status,
            message: message[status as usize],
            response_time_ms: took.as_millis() as u64,
        })
    }

    async fn query(&self) -> Result<(), String> {
        sqlx::query("SELECT 1 FROM items LIMIT 1")
            .fetch_optional(&self.database)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

async fn write_to(directory: &Path) -> Result<(), String> {
    let probe = directory.join(format!(".health-{}", Uuid::new_v4()));
    let written = async {
        tokio::fs::write(&probe, b"").await?;
        tokio::fs::remove_file(&probe).await
    };
    written
        .await
        .map_err(|e| format!("{}: {e}", directory.display()))
}
