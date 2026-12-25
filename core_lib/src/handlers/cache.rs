use axum::extract::State;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    cache::{memory::TIME_TO_LIVE, CacheStats},
    error::Result,
    extractors::Json,
    validation::check_text,
    AppState,
};

pub async fn get_cache_stats(State(state): State<AppState>) -> Json<Value> {
    let stats: CacheStats = state.cache_manager.stats();
    Json(json!({ "cache_stats": stats, "ttl_seconds": TIME_TO_LIVE.as_secs() }))
}

pub async fn clear_cache(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "entries_removed": state.cache_manager.clear() }))
}

#[derive(Deserialize)]
pub struct InvalidateRequest {
    pattern: String,
}

pub async fn invalidate_cache_pattern(
    State(state): State<AppState>,
    Json(request): Json<InvalidateRequest>,
) -> Result<Json<Value>> {
    check_text("pattern", &request.pattern, 1..=500)?;
    let removed = state.cache_manager.remove_matching(&request.pattern);
    Ok(Json(
        json!({ "pattern": request.pattern, "entries_removed": removed }),
    ))
}
