use crate::common::TestApp;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

/// SQLite hands a RETURNING row back before it commits, and an answer sent at that moment names
/// an item nobody can read yet.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_item_can_be_read_straight_away() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    for i in 0..150 {
        let id = app.item(&token, &format!("Item {i}")).await;
        let read = app.get(&format!("/api/items/{id}")).await;
        assert_eq!(
            read.status,
            StatusCode::OK,
            "item {id} was created and then not found"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_renamed_item_never_shows_its_old_name() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let path = format!("/api/items/{}", app.item(&admin, "Name 0").await);
    for i in 1..100 {
        let name = format!("Name {i}");
        assert_eq!(
            app.get(&path).await.data()["name"],
            format!("Name {}", i - 1)
        );
        let renamed = app
            .request(Method::PATCH, &path, &admin, Some(json!({ "name": name })))
            .await;
        assert_eq!(renamed.data()["name"], name);
        assert_eq!(app.get(&path).await.data()["name"], name);
    }
}

#[tokio::test]
async fn put_replaces_an_item_and_patch_changes_what_it_is_sent() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let whole = json!({ "name": "Lamp", "description": "Brass", "tags": ["desk"], "metadata": { "watts": 9 } });
    let created = app.post(&admin, "/api/items", whole.clone()).await.data();
    let path = format!("/api/items/{}", created["id"]);
    let fields = |item: &Value| {
        json!({
            "name": item["name"], "description": item["description"], "tags": item["tags"], "metadata": item["metadata"],
        })
    };
    assert_eq!(fields(&created), whole);

    let patch = |body| app.request(Method::PATCH, &path, &admin, Some(body));
    let renamed = patch(json!({ "name": "Desk lamp" })).await.data();
    assert_eq!(
        fields(&renamed),
        json!({ "name": "Desk lamp", "description": "Brass", "tags": ["desk"], "metadata": { "watts": 9 } })
    );
    assert_eq!(renamed["created_at"], created["created_at"]);

    let cleared = patch(json!({ "description": null, "metadata": null }))
        .await
        .data();
    assert_eq!(
        fields(&cleared),
        json!({ "name": "Desk lamp", "description": null, "tags": ["desk"], "metadata": {} })
    );

    let replaced = app
        .request(
            Method::PUT,
            &path,
            &admin,
            Some(json!({ "name": "Kettle" })),
        )
        .await
        .data();
    assert_eq!(
        fields(&replaced),
        json!({ "name": "Kettle", "description": null, "tags": [], "metadata": {} })
    );

    assert_eq!(
        app.delete(&admin, &path).await.status,
        StatusCode::NO_CONTENT
    );
    for (method, body) in [
        (Method::GET, None),
        (Method::DELETE, None),
        (Method::PUT, Some(json!({ "name": "x" }))),
        (Method::PATCH, Some(json!({ "name": "x" }))),
    ] {
        let gone = app.request(method.clone(), &path, &admin, body).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND, "{method}");
    }
}

#[tokio::test]
async fn a_bad_item_is_refused_and_nothing_is_saved() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let bad = [
        json!({}),
        json!({ "name": "" }),
        json!({ "name": "   " }),
        json!({ "name": 5 }),
        json!({ "name": "x".repeat(256) }),
        json!({ "name": "a\u{0}b" }),
        json!({ "name": "x", "description": "x".repeat(2001) }),
        json!({ "name": "x", "tags": "desk" }),
        json!({ "name": "x", "tags": [""] }),
        json!({ "name": "x", "tags": ["x".repeat(51)] }),
        json!({ "name": "x", "tags": vec!["x"; 51] }),
        json!({ "name": "x", "metadata": [1, 2] }),
        json!({ "name": "x", "metadata": { "k": "x".repeat(10_000) } }),
    ];
    for body in bad {
        let refused = app.post(&admin, "/api/items", body.clone()).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{body}");
        refused.error();
    }
    assert_eq!(app.get("/api/stats").await.data()["total_items"], 0);

    let path = format!("/api/items/{}", app.item(&admin, "Lamp").await);
    for body in [
        json!({}),
        json!({ "nmae": "x" }),
        json!({ "name": "" }),
        json!({ "tags": "x" }),
        json!({ "id": 9 }),
    ] {
        let refused = app
            .request(Method::PATCH, &path, &admin, Some(body.clone()))
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(app.get(&path).await.data()["name"], "Lamp");
}

#[tokio::test]
async fn text_that_looks_like_an_attack_is_only_text() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    for name in [
        "Drop table lamp",
        "'; DROP TABLE items; --",
        "online = yes",
        "<script>alert(1)</script>",
        "O'Brien",
        "../../etc",
    ] {
        let created = app
            .post(
                &token,
                "/api/items",
                json!({ "name": name, "tags": [name] }),
            )
            .await;
        assert_eq!(created.status, StatusCode::CREATED, "{name}");
        let read = app
            .get(&format!("/api/items/{}", created.data()["id"]))
            .await
            .data();
        assert_eq!(
            (&read["name"], &read["tags"][0]),
            (&json!(name), &json!(name))
        );
    }
}

#[tokio::test]
async fn the_list_is_newest_first_and_a_page_has_a_limit() {
    let app = TestApp::new().await;
    let token = app.user("sam").await;
    for name in ["one", "two", "three"] {
        app.item(&token, name).await;
    }
    let names = |list: Value| -> Vec<String> {
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        names(app.get("/api/items").await.data()),
        ["three", "two", "one"]
    );
    assert_eq!(
        names(app.get("/api/items?page_size=2&page=2").await.data()),
        ["one"]
    );
    assert_eq!(
        names(
            app.get("/api/items?page_size=100&page=4294967295")
                .await
                .data()
        ),
        Vec::<String>::new()
    );

    for query in [
        "page=0",
        "page_size=0",
        "page_size=101",
        "page=-1",
        "page=x",
        "sort_by=name",
    ] {
        let refused = app.get(&format!("/api/items?{query}")).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{query}");
        refused.error();
    }
}

#[tokio::test]
async fn v2_puts_the_item_beside_its_version() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let created = app
        .post(&admin, "/api/v2/items", json!({ "name": "Lamp" }))
        .await
        .data();
    assert_eq!(
        (&created["api_version"], &created["item"]["name"]),
        (&json!("2.0"), &json!("Lamp"))
    );

    let id = &created["item"]["id"];
    let path = format!("/api/v2/items/{id}");
    let patched = app
        .request(
            Method::PATCH,
            &path,
            &admin,
            Some(json!({ "name": "Kettle" })),
        )
        .await
        .data();
    assert_eq!(patched["item"]["name"], "Kettle");
    assert_eq!(app.get("/api/v2/items").await.data()["api_version"], "2.0");
    assert_eq!(
        app.get(&format!("/api/v1/items/{id}")).await.data(),
        app.get(&format!("/api/items/{id}")).await.data()
    );
}
