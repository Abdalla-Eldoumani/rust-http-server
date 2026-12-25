use axum::{extract::State, http::StatusCode, Extension};
use serde_json::{json, Value};

use crate::{
    auth::{
        AuthUser, LoginRequest, LoginResponse, RefreshTokenRequest, RefreshTokenResponse,
        RegisterRequest, UserResponse,
    },
    error::{AppError, Result},
    extractors::{Json, Path},
    AppState,
};

pub async fn register_user(
    State(state): State<AppState>,
    Json(request): Json<RegisterRequest>,
) -> Result<(StatusCode, Json<UserResponse>)> {
    Ok((
        StatusCode::CREATED,
        Json(state.auth_service.register(request).await?),
    ))
}

pub async fn login_user(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> Result<Json<LoginResponse>> {
    Ok(Json(state.auth_service.login(request).await?))
}

pub async fn refresh_token(
    State(state): State<AppState>,
    Json(request): Json<RefreshTokenRequest>,
) -> Result<Json<RefreshTokenResponse>> {
    Ok(Json(
        state.auth_service.refresh(&request.refresh_token).await?,
    ))
}

pub async fn logout_user(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<Value>> {
    state.auth_service.logout(user.user_id).await?;
    state.websocket_manager.disconnect_user(user.user_id).await;
    Ok(Json(json!({ "message": "Signed out everywhere" })))
}

pub async fn get_current_user(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
) -> Result<Json<UserResponse>> {
    Ok(Json(state.auth_service.user(user.user_id).await?))
}

/// Your own account, or any account for an admin. The answer is the same for an account that
/// belongs to somebody else and one that doesn't exist.
pub async fn get_user_by_id(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<i64>,
) -> Result<Json<UserResponse>> {
    if id != user.user_id && !user.is_admin() {
        return Err(AppError::NotFound(format!("There's no user {id}")));
    }
    Ok(Json(state.auth_service.user(id).await?))
}
