//! Everything the server does. The `http_server` crate only reads the arguments and starts it.

pub mod auth;
pub mod cache;
pub mod config;
pub mod database;
pub mod error;
pub mod export;
pub mod extractors;
pub mod files;
pub mod handlers;
pub mod health;
pub mod jobs;
pub mod metrics;
pub mod middleware;
pub mod models;
pub mod monitoring;
pub mod search;
pub mod server;
pub mod services;
pub mod slots;
pub mod validation;
pub mod websocket;

pub use config::AppConfig;
pub use error::{AppError, Result};

use crate::{
    auth::{AuthService, JwtService, UserRepository},
    cache::CacheManager,
    database::{get_database_pool, run_migrations, ItemRepository},
    files::{create_private_dir, FileManager, FileRepository},
    health::HealthChecker,
    jobs::{JobQueue, JobRepository},
    metrics::MetricsCollector,
    middleware::rate_limit::RateLimiter,
    monitoring::SystemMonitor,
    search::SearchEngine,
    services::ItemService,
    slots::Slots,
    websocket::{WebSocketManager, WebSocketMessage},
};
use axum::{
    extract::DefaultBodyLimit, middleware::from_fn, middleware::from_fn_with_state,
    response::IntoResponse, Router,
};
use std::{future::Future, net::IpAddr, sync::Arc, time::Duration};
use tokio::{net::TcpListener, time::interval};
use tower_http::catch_panic::CatchPanicLayer;
use tracing::info;

const JOB_WORKERS: usize = 2;
const EXPORTS_PER_ADDRESS: usize = 2;
const MAX_BODY: usize = 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub item_service: ItemService,
    pub search_engine: SearchEngine,
    pub auth_service: AuthService,
    pub file_manager: FileManager,
    pub job_queue: JobQueue,
    pub export_slots: Slots,
    pub websocket_manager: WebSocketManager,
    pub cache_manager: CacheManager,
    pub rate_limiter: RateLimiter,
    pub metrics: MetricsCollector,
    pub health_checker: HealthChecker,
    pub system_monitor: SystemMonitor,
    pub trusted_proxies: Arc<[IpAddr]>,
}

impl AppState {
    /// Opens the database and brings it up to date. There's nothing to fall back on when that
    /// fails, so the server doesn't start.
    pub async fn new(config: &AppConfig, jwt_secret: &str) -> Result<Self> {
        let jwt = JwtService::new(jwt_secret)?;
        let pool = get_database_pool(&config.database.url).await?;
        run_migrations(pool.clone()).await?;
        create_private_dir(&config.files.upload_dir)?;
        create_private_dir(&config.files.export_dir)?;

        let items = ItemRepository::new(pool.clone());
        let cache_manager = CacheManager::default();
        let websocket_manager = WebSocketManager::default();

        Ok(Self {
            item_service: ItemService::new(
                items.clone(),
                cache_manager.clone(),
                websocket_manager.clone(),
            ),
            search_engine: SearchEngine::new(pool.clone()),
            auth_service: AuthService::new(UserRepository::new(pool.clone()), jwt)?,
            file_manager: FileManager::new(
                FileRepository::new(pool.clone()),
                websocket_manager.clone(),
                &config.files,
            ),
            job_queue: JobQueue::new(
                JobRepository::new(pool.clone()),
                items,
                websocket_manager.clone(),
                &config.files.export_dir,
            ),
            export_slots: Slots::new(EXPORTS_PER_ADDRESS),
            websocket_manager,
            cache_manager,
            rate_limiter: RateLimiter::new(config.rate_limit.clone()),
            metrics: MetricsCollector::default(),
            health_checker: HealthChecker::new(pool, &config.files),
            system_monitor: SystemMonitor::new()?,
            trusted_proxies: config.server.trusted_proxies.as_slice().into(),
        })
    }
}

/// A request goes through these layers from the last to the first.
pub fn create_app(state: AppState, config: &AppConfig) -> Router {
    let mut app = handlers::routes::create_routes(&state)
        .layer(CatchPanicLayer::custom(|_| {
            AppError::Internal("a handler panicked".into()).into_response()
        }))
        .layer(from_fn_with_state(
            state.clone(),
            middleware::cache::cache_middleware,
        ))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(from_fn(middleware::timeout::timeout_middleware))
        .layer(from_fn_with_state(
            state.clone(),
            middleware::rate_limit::rate_limit_middleware,
        ));
    if !config.cors.allowed_origins.is_empty() {
        app = app.layer(middleware::cors::cors_layer_from_config(&config.cors));
    }
    app.layer(from_fn(middleware::headers::security_headers))
        .layer(from_fn_with_state(
            state.clone(),
            middleware::logging::log_request,
        ))
        .with_state(state)
}

pub async fn run_server(
    state: AppState,
    config: &AppConfig,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
) -> Result<()> {
    state.job_queue.start_workers(JOB_WORKERS).await?;
    tokio::spawn(broadcast_metrics(state.clone()));
    tokio::spawn(forget_quiet_addresses(state.rate_limiter.clone()));

    let app = create_app(state.clone(), config);
    let stop = async {
        stop.await;
        state.websocket_manager.disconnect_all().await;
    };
    info!("listening on http://{}", listener.local_addr()?);
    server::serve(listener, app, &config.server, stop).await;
    info!("stopped");
    Ok(())
}

async fn broadcast_metrics(state: AppState) {
    let mut every_five_seconds = interval(Duration::from_secs(5));
    loop {
        every_five_seconds.tick().await;
        if state.websocket_manager.connection_count().await > 0 {
            state
                .websocket_manager
                .broadcast(WebSocketMessage::MetricsUpdate(state.metrics.snapshot()))
                .await;
        }
    }
}

async fn forget_quiet_addresses(rate_limiter: RateLimiter) {
    let mut every_minute = interval(Duration::from_secs(60));
    loop {
        every_minute.tick().await;
        rate_limiter.cleanup_expired();
    }
}
