use crate::common::TestApp;
use axum::http::StatusCode;
use serde_json::{json, Value};

async fn with_items() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    for (name, description, tags) in [
        ("Lamp cable", "Two metres", vec!["cable"]),
        ("wi-fi router", "Goes under the desk", vec!["network"]),
        ("C++ book", "Third edition", vec!["book"]),
        (
            "Desk",
            "Has a lamp on it, and beside the lamp a second lamp",
            vec!["furniture"],
        ),
        ("v2.1 board", "", vec!["board", "network"]),
        ("Lamp", "Brass", vec!["light"]),
    ] {
        let item = json!({ "name": name, "description": description, "tags": tags });
        assert_eq!(
            app.post(&token, "/api/items", item).await.status,
            StatusCode::CREATED
        );
    }
    (app, token)
}

async fn search(app: &TestApp, query: &str) -> Vec<String> {
    let found = app.get(&format!("/api/items/search?{query}")).await;
    assert_eq!(found.status, StatusCode::OK, "{query}: {}", found.text());
    let items = found.data()["items"].clone();
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["item"]["name"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn a_search_returns_what_matches_and_nothing_else() {
    let (app, _) = with_items().await;
    assert_eq!(search(&app, "q=wi-fi").await, ["wi-fi router"]);
    assert_eq!(search(&app, "q=C%2B%2B").await, ["C++ book"]);
    assert_eq!(search(&app, "q=v2.1").await, ["v2.1 board"]);
    assert_eq!(search(&app, "q=lamp%20cable").await, ["Lamp cable"]);
    assert_eq!(search(&app, "q=nothing-here").await, Vec::<String>::new());
    // Words FTS5 would read as operators, and characters it would choke on.
    for q in [
        "%22",
        "-",
        "%2B",
        "*",
        "lamp%20OR%20desk",
        "NEAR(",
        "name:lamp",
        "%27--",
        "()",
    ] {
        assert!(search(&app, &format!("q={q}")).await.len() <= 1, "{q}");
    }
}

#[tokio::test]
async fn the_best_match_comes_first() {
    let (app, _) = with_items().await;
    let found = app.get("/api/items/search?q=lamp").await.data();
    let entries = found["items"].as_array().unwrap();
    let scores: Vec<f64> = entries
        .iter()
        .map(|entry| entry["relevance_score"].as_f64().unwrap())
        .collect();
    assert_eq!(entries.len(), 3);
    assert!(
        scores.is_sorted_by(|a, b| a >= b) && scores[2] > 0.0,
        "{scores:?}"
    );
    assert_eq!(entries[0]["item"]["name"], "Lamp");

    let matched = |name: &str| {
        entries
            .iter()
            .find(|entry| entry["item"]["name"] == name)
            .map(|entry| entry["matched_fields"].clone())
    };
    assert_eq!(matched("Lamp cable"), Some(json!(["name"])));
    assert_eq!(matched("Desk"), Some(json!(["description"])));

    let least = format!("q=lamp&min_relevance={}", scores[0]);
    assert_eq!(search(&app, &least).await, ["Lamp"]);
    let worst_first = search(&app, "q=lamp&sort_by=relevance&sort_order=asc").await;
    assert_eq!(worst_first.last().unwrap(), "Lamp");
}

#[tokio::test]
async fn sorting_and_filters_work_without_search_text() {
    let (app, _) = with_items().await;
    assert_eq!(
        search(&app, "sort_by=name&sort_order=asc").await,
        [
            "C++ book",
            "Desk",
            "Lamp",
            "Lamp cable",
            "v2.1 board",
            "wi-fi router"
        ]
    );
    assert_eq!(search(&app, "").await[0], "Lamp", "newest first");
    assert_eq!(
        search(&app, "tags=network,book&sort_by=name&sort_order=asc").await,
        ["C++ book", "v2.1 board", "wi-fi router"]
    );
    assert_eq!(search(&app, "tags=net").await, Vec::<String>::new());

    let page = app.get("/api/items/search?limit=4&offset=4").await.data();
    assert_eq!(
        (
            page["items"].as_array().unwrap().len(),
            &page["total_count"],
            &page["has_more"]
        ),
        (2, &json!(6), &json!(false))
    );
}

/// The first two are the same moment. As text the second one is smaller.
#[tokio::test]
async fn dates_are_compared_as_times() {
    let (app, _) = with_items().await;
    let pool = app.pool().await;
    for (id, created_at) in [
        (1, "2026-01-01T12:00:00Z"),
        (2, "2026-01-01T12:00:00+00:00"),
        (3, "2025-06-01T12:00:00Z"),
    ] {
        sqlx::query("UPDATE items SET created_at = ? WHERE id = ?")
            .bind(created_at)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let on_time = "created_after=2026-01-01T14:00:00%2B02:00&created_before=2026-01-01T12:00:00Z&sort_by=created_at&sort_order=asc";
    assert_eq!(search(&app, on_time).await, ["Lamp cable", "wi-fi router"]);
    assert_eq!(
        search(&app, "created_before=2025-12-31T00:00:00Z").await,
        ["C++ book"]
    );
}

#[tokio::test]
async fn a_new_item_is_found_by_a_search_that_ran_before() {
    let (app, token) = with_items().await;
    assert_eq!(search(&app, "q=kettle").await, Vec::<String>::new());
    app.item(&token, "Kettle").await;
    assert_eq!(search(&app, "q=kettle").await, ["Kettle"]);
}

#[tokio::test]
async fn a_search_that_fails_says_so() {
    let (app, _) = with_items().await;
    for query in [
        "sort_by=price",
        "sort_order=up",
        "fuzzy=true",
        "limit=-1",
        "created_after=yesterday",
        "sort_by=relevance",
        "min_relevance=1",
        "q=a%00b",
        &format!("q={}", "x".repeat(501)),
        &format!("tags={}", "x,".repeat(21)),
    ] {
        let refused = app.get(&format!("/api/items/search?{query}")).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{query}");
        refused.error();
    }

    sqlx::query("DROP TABLE items_fts")
        .execute(&app.pool().await)
        .await
        .unwrap();
    let broken = app.get("/api/items/search?q=lamp").await;
    assert_eq!(broken.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        broken.json(),
        json!({ "error": "Internal server error", "status": 500 }) as Value
    );
}
