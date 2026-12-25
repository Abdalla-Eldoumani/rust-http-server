use crate::error::AppError;
use axum::{
    extract::Request,
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Covers the time a client takes to send its body, which is where a slow one would sit.
pub async fn timeout_middleware(request: Request, next: Next) -> Response {
    match tokio::time::timeout(REQUEST_TIMEOUT, next.run(request)).await {
        Ok(response) => response,
        Err(_) => AppError::Rejected(
            StatusCode::REQUEST_TIMEOUT,
            "The request took too long".into(),
        )
        .into_response(),
    }
}
