//! The two guards. A route behind one of them can take `Extension<AuthUser>`.

use crate::auth::AuthUser;
use crate::error::{AppError, Result};
use crate::AppState;
use axum::{
    extract::{Request, State},
    http::{header::AUTHORIZATION, HeaderMap},
    middleware::Next,
    response::Response,
};

pub async fn require_user(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response> {
    let user = signed_in(&state, request.headers()).await?;
    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}

pub async fn require_admin(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response> {
    let user = signed_in(&state, request.headers()).await?;
    if !user.is_admin() {
        return Err(AppError::Authorization(
            "This needs an admin account".into(),
        ));
    }
    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}

async fn signed_in(state: &AppState, headers: &HeaderMap) -> Result<AuthUser> {
    let token =
        bearer_token(headers).ok_or_else(|| AppError::Authentication("Sign in first".into()))?;
    state.auth_service.authenticate(token).await
}

pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let (scheme, token) = headers.get(AUTHORIZATION)?.to_str().ok()?.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}
