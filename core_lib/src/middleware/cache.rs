use axum::{
    body::{to_bytes, Body, HttpBody},
    extract::{Request, State},
    http::{header::AUTHORIZATION, HeaderName, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{cache::CachedResponse, AppError, AppState};

const X_CACHE: HeaderName = HeaderName::from_static("x-cache");
const MAX_RESPONSE: usize = 1024 * 1024;

pub async fn cache_middleware(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let cache = &state.cache_manager;
    let Some(key) = cache_key(&request) else {
        return next.run(request).await;
    };

    if let Some(CachedResponse { headers, body }) = cache.get(&key) {
        return (headers, [(X_CACHE, "HIT")], body).into_response();
    }

    let generation = cache.generation();
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(X_CACHE, HeaderValue::from_static("MISS"));

    let small = response
        .body()
        .size_hint()
        .upper()
        .is_some_and(|size| size <= MAX_RESPONSE as u64);
    if response.status() != StatusCode::OK || !small {
        return response;
    }

    let (parts, body) = response.into_parts();
    let body = match to_bytes(body, MAX_RESPONSE).await {
        Ok(body) => body,
        Err(e) => return AppError::Internal(format!("response body: {e}")).into_response(),
    };
    cache.put(
        key,
        CachedResponse {
            headers: parts.headers.clone(),
            body: body.clone(),
        },
        generation,
    );
    Response::from_parts(parts, Body::from(body))
}

/// Only item writes clear this cache, so only item reads go in it. An export is too big to be worth keeping.
fn cache_key(request: &Request) -> Option<String> {
    let uri = request.uri();
    let is_item_read = request.method() == Method::GET
        && ["/api/items", "/api/v1/items", "/api/v2/items"]
            .iter()
            .any(|base| {
                uri.path()
                    .strip_prefix(base)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            })
        && !uri.path().ends_with("/export");

    (is_item_read && !request.headers().contains_key(AUTHORIZATION))
        .then(|| uri.path_and_query().map(|p| p.to_string()))
        .flatten()
}
