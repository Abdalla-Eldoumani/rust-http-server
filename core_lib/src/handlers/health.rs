use axum::{
    extract::State,
    http::{header::CONTENT_TYPE, StatusCode},
    response::IntoResponse,
};
use serde_json::json;
use time::OffsetDateTime;

use crate::{
    error::{AppError, Result},
    extractors::{Json, Path},
    health::{HealthChecker, HealthStatus},
    models::ApiResponse,
    AppState,
};

fn status_code(status: HealthStatus) -> StatusCode {
    match status {
        HealthStatus::Healthy | HealthStatus::Degraded => StatusCode::OK,
        HealthStatus::Unhealthy => StatusCode::SERVICE_UNAVAILABLE,
    }
}

pub async fn handle_health(State(state): State<AppState>) -> impl IntoResponse {
    let health = state.health_checker.check_all().await;
    (
        status_code(health.overall_status),
        Json(ApiResponse::success(health)),
    )
}

pub async fn handle_component_health(
    State(state): State<AppState>,
    Path(component): Path<String>,
) -> Result<impl IntoResponse> {
    let health = state
        .health_checker
        .check_component(&component)
        .await
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "The components are {}",
                HealthChecker::COMPONENTS.join(", ")
            ))
        })?;
    Ok((
        status_code(health.status),
        Json(ApiResponse::success(health)),
    ))
}

/// Whether to send this server traffic: no while the database or a folder is out of reach.
pub async fn handle_readiness(State(state): State<AppState>) -> Result<impl IntoResponse> {
    let health = state.health_checker.check_all().await;
    let failing: Vec<&str> = health
        .components
        .iter()
        .filter(|(_, component)| component.status == HealthStatus::Unhealthy)
        .map(|(name, _)| *name)
        .collect();
    if !failing.is_empty() {
        return Err(AppError::Rejected(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("Not ready: {}", failing.join(", ")),
        ));
    }
    Ok(now("ready"))
}

/// Whether to restart it. Answering at all is the answer.
pub async fn handle_liveness() -> impl IntoResponse {
    now("alive")
}

fn now(status: &str) -> impl IntoResponse + use<> {
    let timestamp = OffsetDateTime::now_utc().unix_timestamp();
    Json(ApiResponse::success(
        json!({ "status": status, "timestamp": timestamp }),
    ))
}

pub async fn handle_fast_health() -> impl IntoResponse {
    ([(CONTENT_TYPE, "application/json")], r#"{"status":"ok"}"#)
}
