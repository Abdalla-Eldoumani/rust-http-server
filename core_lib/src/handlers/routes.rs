//! Every route, by who may use it.

use crate::{
    error::AppError,
    extractors::Json,
    handlers::{
        auth, cache, files, health,
        items::{self, Version},
        jobs, metrics, pages,
    },
    middleware::{
        auth::{require_admin, require_user},
        rate_limit::login_limit_middleware,
    },
    models::ApiResponse,
    websocket::websocket_handler,
    AppState,
};
use axum::{
    http::{StatusCode, Uri},
    middleware::from_fn_with_state,
    response::IntoResponse,
    routing::{delete, get, post, put},
    Extension, Router,
};
use serde_json::json;

pub fn create_routes(state: &AppState) -> Router<AppState> {
    let anyone = Router::new()
        .route("/", get(root))
        .route("/dashboard", get(pages::dashboard))
        .route("/websocket-test", get(pages::websocket_test))
        .route("/assets/{name}", get(pages::asset))
        .route("/health", get(health::handle_health))
        .route("/health/fast", get(health::handle_fast_health))
        .route("/health/{component}", get(health::handle_component_health))
        .route("/ready", get(health::handle_readiness))
        .route("/live", get(health::handle_liveness))
        .route("/api/stats", get(items::stats))
        .route("/api/metrics", get(metrics::handle_metrics))
        .route("/ws", get(websocket_handler))
        .route("/auth/refresh", post(auth::refresh_token));

    let passwords = Router::new()
        .route("/auth/register", post(auth::register_user))
        .route("/auth/login", post(auth::login_user))
        .route_layer(from_fn_with_state(state.clone(), login_limit_middleware));

    let signed_in = Router::new()
        .route("/auth/logout", post(auth::logout_user))
        .route("/auth/me", get(auth::get_current_user))
        .route("/auth/users/{id}", get(auth::get_user_by_id))
        .route("/api/files", get(files::list_files))
        .route("/api/files/upload", post(files::upload_file))
        .route("/api/files/item/{id}", get(files::get_item_files))
        .route("/api/files/{id}", delete(files::delete_file))
        .route("/api/files/{id}/info", get(files::get_file_info))
        .route("/api/files/{id}/serve", get(files::serve_file))
        .route("/api/files/{id}/download", get(files::download_file))
        .route(
            "/api/files/{id}/associate",
            post(files::associate_file_with_item),
        )
        .route_layer(from_fn_with_state(state.clone(), require_user));

    let admin = Router::new()
        .route("/api/jobs", get(jobs::list_jobs).post(jobs::submit_job))
        .route("/api/jobs/stats", get(jobs::get_queue_stats))
        .route("/api/jobs/cleanup", post(jobs::cleanup_jobs))
        .route("/api/jobs/{id}", get(jobs::get_job))
        .route("/api/jobs/{id}/download", get(jobs::download_job))
        .route("/api/jobs/{id}/cancel", delete(jobs::cancel_job))
        .route("/api/cache/stats", get(cache::get_cache_stats))
        .route("/api/cache/clear", post(cache::clear_cache))
        .route(
            "/api/cache/invalidate",
            post(cache::invalidate_cache_pattern),
        )
        .route("/api/system/metrics", get(metrics::handle_system_metrics))
        .route("/api/system/alerts", get(metrics::handle_resource_alerts))
        .route_layer(from_fn_with_state(state.clone(), require_admin));

    anyone
        .merge(passwords)
        .merge(signed_in)
        .merge(admin)
        .nest("/api/items", item_routes(state, Version::V1))
        .nest("/api/v1/items", item_routes(state, Version::V1))
        .nest("/api/v2/items", item_routes(state, Version::V2))
        .fallback(no_such_route)
        .method_not_allowed_fallback(no_such_method)
}

fn item_routes(state: &AppState, version: Version) -> Router<AppState> {
    let anyone = Router::new()
        .route("/", get(items::list))
        .route("/search", get(items::search))
        .route("/{id}", get(items::get));

    let signed_in = Router::new()
        .route("/", post(items::create))
        .route("/export", get(items::export))
        .route_layer(from_fn_with_state(state.clone(), require_user));

    let admin = Router::new()
        .route(
            "/{id}",
            put(items::replace)
                .patch(items::patch)
                .delete(items::delete),
        )
        .route_layer(from_fn_with_state(state.clone(), require_admin));

    anyone
        .merge(signed_in)
        .merge(admin)
        .layer(Extension(version))
}

async fn root() -> impl IntoResponse {
    Json(ApiResponse::success(json!({
        "app": "Rust HTTP Server",
        "version": env!("CARGO_PKG_VERSION"),
        "source": "https://github.com/Abdalla-Eldoumani/rust-http-server",
        "pages": ["/dashboard", "/websocket-test"],
        "items": ["/api/items", "/api/items/{id}", "/api/items/search", "/api/items/export"],
        "accounts": ["/auth/register", "/auth/login", "/auth/refresh", "/auth/logout", "/auth/me"],
        "files": "/api/files",
        "jobs": "/api/jobs",
        "metrics": "/api/metrics",
        "health": "/health",
        "websocket": "/ws",
    })))
}

async fn no_such_route(uri: Uri) -> AppError {
    AppError::NotFound(format!("There's nothing at {}", uri.path()))
}

async fn no_such_method() -> AppError {
    AppError::Rejected(
        StatusCode::METHOD_NOT_ALLOWED,
        "This route doesn't take that method".into(),
    )
}
