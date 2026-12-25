use crate::common::TestApp;
use axum::http::StatusCode;
use serde_json::{json, Value};

#[tokio::test]
async fn an_export_has_every_item() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    // More than two of the pages it is read in.
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1234)
         INSERT INTO items (name, created_at, updated_at) SELECT 'Item ' || i, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z' FROM n",
    )
    .execute(&app.pool().await)
    .await
    .unwrap();
    let total = app.get("/api/stats").await.data()["total_items"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(total, 1234);

    let json = app.get_as(&token, "/api/items/export").await;
    assert_eq!(
        json.header("content-disposition"),
        "attachment; filename=\"items_export.json\"; filename*=UTF-8''items_export.json"
    );
    let ids: Vec<i64> = json
        .json()
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, (1..=1234).collect::<Vec<i64>>());

    let csv = app.get_as(&token, "/api/items/export?format=csv").await;
    assert_eq!(csv.text().lines().count(), total + 1);
    let yaml = app.get_as(&token, "/api/items/export?format=yaml").await;
    assert_eq!(
        yaml.text()
            .lines()
            .filter(|line| line.starts_with("- id: "))
            .count(),
        total
    );

    let unknown = app.get_as(&token, "/api/items/export?format=xml").await;
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST);
    unknown.error();
}

#[tokio::test]
async fn a_comma_in_a_name_does_not_move_the_columns() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    let item =
        json!({ "name": "Cable, USB-C", "description": "2 m, \"braided\"", "tags": ["a", "b"] });
    app.post(&token, "/api/items", item).await;
    let csv = app
        .get_as(&token, "/api/items/export?format=csv")
        .await
        .text();
    let row = csv.lines().nth(1).unwrap();
    assert!(
        row.starts_with(r#"1,"Cable, USB-C","2 m, ""braided""","a;b","#),
        "{row}"
    );
}

#[tokio::test]
async fn an_empty_export_is_still_a_whole_file() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    assert_eq!(
        app.get_as(&token, "/api/items/export").await.json(),
        Value::Array(vec![])
    );
    assert_eq!(
        app.get_as(&token, "/api/items/export?format=yaml")
            .await
            .text(),
        "[]\n"
    );
    assert_eq!(
        app.get_as(&token, "/api/items/export?format=csv")
            .await
            .text()
            .lines()
            .count(),
        1
    );
}
