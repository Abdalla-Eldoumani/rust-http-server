use crate::common::TestApp;
use axum::http::{Method, StatusCode};
use serde_json::json;

#[tokio::test]
async fn item_reads_are_kept_until_an_item_changes() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let id = app.item(&admin, "Lamp").await;
    let reads = [
        "/api/items".to_string(),
        format!("/api/v2/items/{id}"),
        "/api/v1/items/search?q=lamp".to_string(),
    ];

    let fill = || async {
        for path in &reads {
            app.get(path).await;
            assert_eq!(app.get(path).await.header("x-cache"), "HIT", "{path}");
        }
    };
    let item = format!("/api/items/{id}");
    let writes = [
        (
            Method::POST,
            "/api/v2/items",
            Some(json!({ "name": "Kettle" })),
        ),
        (
            Method::PATCH,
            item.as_str(),
            Some(json!({ "name": "Desk lamp" })),
        ),
        (Method::PUT, item.as_str(), Some(json!({ "name": "Lamp" }))),
        (Method::DELETE, item.as_str(), None),
    ];
    for (method, path, body) in writes {
        fill().await;
        assert!(app
            .request(method.clone(), path, &admin, body)
            .await
            .status
            .is_success());
        for read in &reads {
            assert_eq!(
                app.get(read).await.header("x-cache"),
                "MISS",
                "{read} after {method}"
            );
        }
    }
}

/// Nothing clears these when they change, so none of them may ever come from the cache.
#[tokio::test]
async fn health_jobs_files_and_numbers_are_never_kept() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    for path in [
        "/",
        "/ready",
        "/live",
        "/health",
        "/health/database",
        "/api/stats",
        "/api/metrics",
        "/api/items/export",
        "/api/files",
        "/api/jobs",
        "/api/jobs/stats",
        "/api/cache/stats",
        "/api/system/metrics",
        "/auth/me",
    ] {
        for token in ["", &admin] {
            app.get_as(token, path).await;
            let again = app.get_as(token, path).await;
            assert_eq!(again.header("x-cache"), "", "{path}");
            assert_eq!(again.header("cache-control"), "no-store", "{path}");
        }
    }
}

#[tokio::test]
async fn an_error_is_not_kept() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    assert_eq!(app.get("/api/items/1").await.status, StatusCode::NOT_FOUND);
    assert_eq!(app.get("/api/items/1").await.header("x-cache"), "MISS");
    app.item(&token, "Lamp").await;
    assert_eq!(app.get("/api/items/1").await.status, StatusCode::OK);
}

#[tokio::test]
async fn an_admin_can_empty_it() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    for path in [
        "/api/items",
        "/api/items/search?q=a",
        "/api/items/search?q=b",
    ] {
        app.get(path).await;
    }
    let stats = app.get_as(&admin, "/api/cache/stats").await.json();
    assert_eq!(stats["cache_stats"]["current_size"], 3);

    let removed = app
        .post(
            &admin,
            "/api/cache/invalidate",
            json!({ "pattern": "search" }),
        )
        .await
        .json();
    assert_eq!(removed["entries_removed"], 2);
    assert_eq!(app.get("/api/items").await.header("x-cache"), "HIT");
    let removed = app
        .request(Method::POST, "/api/cache/clear", &admin, None)
        .await
        .json();
    assert_eq!(removed["entries_removed"], 1);
}
