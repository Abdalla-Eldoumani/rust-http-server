use axum::{extract::State, response::IntoResponse};
use serde_json::json;

use crate::{
    error::Result,
    extractors::Json,
    metrics::MetricsSnapshot,
    models::ApiResponse,
    monitoring::{SystemMetrics, SystemMonitor},
    AppState,
};

pub async fn handle_metrics(State(state): State<AppState>) -> Json<ApiResponse<MetricsSnapshot>> {
    Json(ApiResponse::success(state.metrics.snapshot()))
}

pub async fn handle_system_metrics(
    State(state): State<AppState>,
) -> Result<Json<ApiResponse<SystemMetrics>>> {
    Ok(Json(ApiResponse::success(
        state.system_monitor.collect_metrics()?,
    )))
}

pub async fn handle_resource_alerts(State(state): State<AppState>) -> Result<impl IntoResponse> {
    let alerts = SystemMonitor::check_resource_alerts(&state.system_monitor.collect_metrics()?);
    Ok(Json(ApiResponse::success(
        json!({ "alert_count": alerts.len(), "alerts": alerts }),
    )))
}
