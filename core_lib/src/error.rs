//! What a request can fail with, and what the caller gets to read about it.

use axum::{
    extract::{
        multipart::{MultipartError, MultipartRejection},
        rejection::{JsonRejection, PathRejection, QueryRejection},
        ws::rejection::WebSocketUpgradeRejection,
    },
    http::{header::WWW_AUTHENTICATE, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),

    #[error("{0}")]
    Authentication(String),

    #[error("{0}")]
    Authorization(String),

    #[error("{0}")]
    NotFound(String),

    #[error("{1}")]
    Rejected(StatusCode, String),

    /// The text goes to the log. The caller only hears that something broke.
    #[error("{0}")]
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            AppError::Authentication(message) => (StatusCode::UNAUTHORIZED, message),
            AppError::Authorization(message) => (StatusCode::FORBIDDEN, message),
            AppError::NotFound(message) => (StatusCode::NOT_FOUND, message),
            AppError::Rejected(status, message) => (status, message),
            AppError::Internal(detail) => {
                tracing::error!("{detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error".to_string(),
                )
            }
        };
        let mut response = (
            status,
            Json(json!({ "error": message, "status": status.as_u16() })),
        )
            .into_response();
        if status == StatusCode::UNAUTHORIZED {
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

macro_rules! internal {
    ($($error:ty => $what:literal),* $(,)?) => {
        $(impl From<$error> for AppError {
            fn from(error: $error) -> Self {
                AppError::Internal(format!(concat!($what, ": {}"), error))
            }
        })*
    };
}

internal! {
    sqlx::Error => "database",
    std::io::Error => "file system",
    serde_json::Error => "json",
    argon2::password_hash::Error => "password hash",
    argon2::password_hash::phc::Error => "stored password hash",
    jsonwebtoken::errors::Error => "token",
    tokio::task::JoinError => "task",
}

/// A body axum couldn't read is the caller's mistake, so its reason goes back as it is.
fn unreadable(status: StatusCode, reason: String) -> AppError {
    match status {
        StatusCode::UNPROCESSABLE_ENTITY => AppError::BadRequest(reason),
        status if status.is_server_error() => AppError::Internal(reason),
        status => AppError::Rejected(status, reason),
    }
}

macro_rules! refused {
    ($($rejection:ty),* $(,)?) => {
        $(impl From<$rejection> for AppError {
            fn from(rejection: $rejection) -> Self {
                unreadable(rejection.status(), rejection.body_text())
            }
        })*
    };
}

refused!(
    JsonRejection,
    QueryRejection,
    MultipartRejection,
    MultipartError,
    WebSocketUpgradeRejection
);

impl From<PathRejection> for AppError {
    fn from(rejection: PathRejection) -> Self {
        unreadable(rejection.status(), "That isn't a valid id".to_string())
    }
}
