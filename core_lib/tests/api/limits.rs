//! Sizes, headers and the shape of a refusal.

use crate::common::TestApp;
use axum::{
    body::{Body, Bytes},
    http::{header, Method, Request, StatusCode},
};
use serde_json::json;

#[tokio::test]
async fn a_body_over_one_megabyte_is_refused_with_or_without_a_length() {
    let app = TestApp::new().await;
    let sam = app.user("sam").await;
    let big = format!(
        "{{\"name\":\"x\",\"description\":\"{}\"}}",
        "x".repeat(1024 * 1024)
    );
    let request = || {
        Request::post("/api/items")
            .header(header::AUTHORIZATION, format!("Bearer {sam}"))
            .header(header::CONTENT_TYPE, "application/json")
    };
    let with_length = app
        .send(request().body(Body::from(big.clone())).unwrap())
        .await;
    let pieces: Vec<Result<Bytes, std::io::Error>> = big
        .as_bytes()
        .chunks(8192)
        .map(|piece| Ok(Bytes::copy_from_slice(piece)))
        .collect();
    let chunked = Body::from_stream(futures_util::stream::iter(pieces));
    let without_length = app.send(request().body(chunked).unwrap()).await;
    let upload = app
        .upload(&sam, "/api/files/upload", "big.txt", big.as_bytes())
        .await;
    for refused in [with_length, without_length, upload] {
        assert_eq!(refused.status, StatusCode::PAYLOAD_TOO_LARGE);
        refused.error();
    }
}

#[tokio::test]
async fn deeply_nested_json_is_refused() {
    let app = TestApp::new().await;
    let sam = app.user("sam").await;
    let nested = format!(
        "{{\"name\":\"x\",\"metadata\":{}1{}}}",
        "{\"a\":".repeat(5000),
        "}".repeat(5000)
    );
    let request = Request::post("/api/items")
        .header(header::AUTHORIZATION, format!("Bearer {sam}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(nested))
        .unwrap();
    assert_eq!(app.send(request).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn every_refusal_has_the_same_shape() {
    let app = TestApp::new().await;
    let sam = app.user("sam").await;
    let post = |content_type: &'static str, body: &'static str| {
        let mut request =
            Request::post("/api/items").header(header::AUTHORIZATION, format!("Bearer {sam}"));
        if !content_type.is_empty() {
            request = request.header(header::CONTENT_TYPE, content_type);
        }
        app.send(request.body(Body::from(body)).unwrap())
    };
    let refusals = [
        (app.get("/nowhere").await, StatusCode::NOT_FOUND),
        (app.get("/api/items/1").await, StatusCode::NOT_FOUND),
        (app.get("/api/items/one").await, StatusCode::BAD_REQUEST),
        (app.get("/api/items?page=x").await, StatusCode::BAD_REQUEST),
        (
            app.get_as(&sam, "/api/files?item=1").await,
            StatusCode::BAD_REQUEST,
        ),
        (app.get("/health/kitchen").await, StatusCode::NOT_FOUND),
        (
            app.request(Method::DELETE, "/api/stats", "", None).await,
            StatusCode::METHOD_NOT_ALLOWED,
        ),
        (app.get("/ws").await, StatusCode::BAD_REQUEST),
        (
            post("application/json", "{\"name\":").await,
            StatusCode::BAD_REQUEST,
        ),
        (post("", "{}").await, StatusCode::UNSUPPORTED_MEDIA_TYPE),
        (
            post("text/plain", "{}").await,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        (app.get_as("x", "/auth/me").await, StatusCode::UNAUTHORIZED),
        (
            app.post(&sam, "/api/jobs", json!({})).await,
            StatusCode::FORBIDDEN,
        ),
        (
            app.post(&sam, "/api/files/upload", json!({})).await,
            StatusCode::BAD_REQUEST,
        ),
    ];
    for (refusal, status) in refusals {
        assert_eq!(refusal.status, status, "{}", refusal.text());
        refusal.error();
    }
}

#[tokio::test]
async fn an_error_inside_stays_inside() {
    let app = TestApp::new().await;
    app.pool().await.close().await;
    sqlx::query("DROP TABLE items")
        .execute(&app.pool().await)
        .await
        .unwrap();
    for path in [
        "/api/items",
        "/api/items/1",
        "/api/stats",
        "/ready",
        "/health",
        "/health/database",
    ] {
        let answer = app.get(path).await;
        assert!(answer.status.is_server_error(), "{path}: {}", answer.status);
        for leak in ["sqlite", "no such table", "items\"", ".db", "/tmp"] {
            assert!(
                !answer.text().to_lowercase().contains(leak),
                "{path} says {leak}: {}",
                answer.text()
            );
        }
    }
}

#[tokio::test]
async fn too_many_requests_are_refused_and_counted_per_minute() {
    let app = TestApp::with(|config| config.rate_limit.requests_per_minute = 5).await;
    for left in (0..5).rev() {
        let answer = app.get("/api/stats").await;
        assert_eq!(
            (answer.status, answer.header("x-ratelimit-remaining")),
            (StatusCode::OK, left.to_string().as_str())
        );
    }
    let refused = app.get("/nowhere").await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(refused.header("retry-after").parse::<u32>().unwrap() >= 1);
    refused.error();
}

#[tokio::test]
async fn every_answer_carries_the_security_headers() {
    let app = TestApp::new().await;
    for path in [
        "/",
        "/dashboard",
        "/websocket-test",
        "/assets/common.js",
        "/api/items",
        "/nowhere",
    ] {
        let answer = app.get(path).await;
        assert_eq!(answer.header("x-content-type-options"), "nosniff", "{path}");
        assert_eq!(answer.header("x-frame-options"), "DENY", "{path}");
        let policy = answer.header("content-security-policy");
        assert!(
            policy.starts_with("default-src 'none'") && !policy.contains("unsafe"),
            "{path}: {policy}"
        );
        assert!(!answer.header("x-request-id").is_empty(), "{path}");
    }
}

/// The page policy blocks scripts and styles inside the HTML, so there can't be any.
#[tokio::test]
async fn the_pages_keep_to_their_own_policy() {
    let app = TestApp::new().await;
    for path in ["/dashboard", "/websocket-test"] {
        let page = app.get(path).await.text();
        for forbidden in [
            "<style", "style=", "onclick", "<script>", "http://", "//cdn",
        ] {
            assert!(!page.contains(forbidden), "{path} has {forbidden}");
        }
        for asset in page.split('"').filter(|part| part.starts_with("/assets/")) {
            assert_eq!(app.get(asset).await.status, StatusCode::OK, "{asset}");
        }
    }
}

#[tokio::test]
async fn other_sites_are_kept_out_unless_the_config_names_them() {
    let ask = |method: Method, origin: &str| {
        Request::builder()
            .method(method)
            .uri("/api/items")
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .body(Body::empty())
            .unwrap()
    };
    let closed = TestApp::new().await;
    for method in [Method::GET, Method::OPTIONS] {
        let answer = closed.send(ask(method, "https://example.com")).await;
        assert_eq!(answer.header("access-control-allow-origin"), "");
    }

    let open =
        TestApp::with(|config| config.cors.allowed_origins = vec!["https://example.com".into()])
            .await;
    let allowed = open.send(ask(Method::OPTIONS, "https://example.com")).await;
    assert_eq!(
        allowed.header("access-control-allow-origin"),
        "https://example.com"
    );
    assert_eq!(allowed.header("access-control-allow-credentials"), "");
    let other = open
        .send(ask(Method::OPTIONS, "https://example.com.evil.net"))
        .await;
    assert_eq!(other.header("access-control-allow-origin"), "");
}
