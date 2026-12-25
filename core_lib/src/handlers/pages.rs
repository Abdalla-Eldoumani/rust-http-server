//! The two pages and what they load. Everything is compiled into the binary.

use axum::{
    extract::Path,
    http::{
        header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE},
        HeaderValue,
    },
    response::IntoResponse,
};

use crate::error::{AppError, Result};

/// Only this server's own files run, and nothing typed into an item can add to them.
const PAGE_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
                           connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub async fn dashboard() -> impl IntoResponse {
    page(include_str!("../pages/dashboard.html"))
}

pub async fn websocket_test() -> impl IntoResponse {
    page(include_str!("../pages/websocket-test.html"))
}

fn page(html: &'static str) -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, "text/html; charset=utf-8"),
            (CONTENT_SECURITY_POLICY, PAGE_POLICY),
        ],
        html,
    )
}

pub async fn asset(Path(name): Path<String>) -> Result<impl IntoResponse> {
    let (content_type, body) = match name.as_str() {
        "style.css" => (
            "text/css; charset=utf-8",
            include_str!("../pages/style.css"),
        ),
        "common.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../pages/common.js"),
        ),
        "dashboard.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../pages/dashboard.js"),
        ),
        "websocket-test.js" => (
            "text/javascript; charset=utf-8",
            include_str!("../pages/websocket-test.js"),
        ),
        "icon.svg" => ("image/svg+xml", include_str!("../pages/icon.svg")),
        _ => return Err(AppError::NotFound("There's nothing here".into())),
    };
    Ok((
        [
            (CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        body,
    ))
}
