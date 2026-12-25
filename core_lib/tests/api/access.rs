//! Who may do what.

use crate::common::{TestApp, PASSWORD};
use axum::http::{Method, StatusCode};
use serde_json::json;

const ANY_ID: &str = "7f8d0e9c-3b1a-4c5d-8e6f-0a1b2c3d4e5f";

fn signed_in_routes() -> Vec<(Method, String)> {
    let mut routes = vec![
        (Method::POST, "/auth/logout".into()),
        (Method::GET, "/auth/me".into()),
        (Method::GET, "/auth/users/1".into()),
        (Method::GET, "/api/files".into()),
        (Method::GET, "/api/files/item/1".into()),
        (Method::POST, "/api/files/upload".into()),
        (Method::DELETE, format!("/api/files/{ANY_ID}")),
        (Method::GET, format!("/api/files/{ANY_ID}/info")),
        (Method::GET, format!("/api/files/{ANY_ID}/serve")),
        (Method::GET, format!("/api/files/{ANY_ID}/download")),
        (Method::POST, format!("/api/files/{ANY_ID}/associate")),
    ];
    for base in ["/api/items", "/api/v1/items", "/api/v2/items"] {
        routes.push((Method::POST, base.into()));
        routes.push((Method::GET, format!("{base}/export")));
    }
    routes
}

fn admin_routes() -> Vec<(Method, String)> {
    let mut routes = vec![
        (Method::GET, "/api/jobs".into()),
        (Method::POST, "/api/jobs".into()),
        (Method::GET, "/api/jobs/stats".into()),
        (Method::POST, "/api/jobs/cleanup".into()),
        (Method::GET, format!("/api/jobs/{ANY_ID}")),
        (Method::GET, format!("/api/jobs/{ANY_ID}/download")),
        (Method::DELETE, format!("/api/jobs/{ANY_ID}/cancel")),
        (Method::GET, "/api/cache/stats".into()),
        (Method::POST, "/api/cache/clear".into()),
        (Method::POST, "/api/cache/invalidate".into()),
        (Method::GET, "/api/system/metrics".into()),
        (Method::GET, "/api/system/alerts".into()),
    ];
    for base in ["/api/items", "/api/v1/items", "/api/v2/items"] {
        for method in [Method::PUT, Method::PATCH, Method::DELETE] {
            routes.push((method, format!("{base}/1")));
        }
    }
    routes
}

#[tokio::test]
async fn every_guarded_route_turns_away_the_wrong_people() {
    let app = TestApp::with(|config| config.rate_limit.enable = false).await;
    let admin = app.admin().await;
    let user = app.user("kim").await;
    app.item(&admin, "Lamp").await;

    for (method, path) in signed_in_routes().into_iter().chain(admin_routes()) {
        for token in ["", "nonsense", "a.b.c"] {
            let refused = app
                .request(method.clone(), &path, token, Some(json!({})))
                .await;
            assert_eq!(
                refused.status,
                StatusCode::UNAUTHORIZED,
                "{method} {path} with {token:?}"
            );
            assert_eq!(refused.header("www-authenticate"), "Bearer");
            refused.error();
        }
    }
    for (method, path) in admin_routes() {
        let refused = app
            .request(method.clone(), &path, &user, Some(json!({})))
            .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method} {path}");
        refused.error();
        let allowed = app
            .request(method.clone(), &path, &admin, Some(json!({})))
            .await
            .status;
        assert!(
            ![StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(&allowed),
            "{method} {path}: {allowed}"
        );
    }
    assert_eq!(
        app.get("/api/items/1").await.status,
        StatusCode::NOT_FOUND,
        "the admin's last DELETE went through"
    );
}

#[tokio::test]
async fn nobody_can_make_themselves_an_admin() {
    let app = TestApp::new().await;
    let account = json!({
        "username": "sam", "email": "sam@example.com", "password": PASSWORD, "password_confirmation": PASSWORD,
        "role": "admin", "id": 99, "is_active": true,
    });
    let created = app.post("", "/auth/register", account).await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(
        (&created.json()["role"], &created.json()["id"]),
        (&json!("user"), &json!(1))
    );
    let token = app.login("sam", PASSWORD).await.json()["access_token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        app.get_as(&token, "/api/jobs").await.status,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn a_role_that_is_taken_away_is_gone_at_once() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    assert_eq!(app.get_as(&admin, "/api/jobs").await.status, StatusCode::OK);

    let pool = app.pool().await;
    sqlx::query("UPDATE users SET role = 'user'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        app.get_as(&admin, "/api/jobs").await.status,
        StatusCode::FORBIDDEN
    );
    sqlx::query("UPDATE users SET is_active = 0")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        app.get_as(&admin, "/auth/me").await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn an_account_is_private_to_its_owner_and_admins() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let sam = app.user("sam").await;
    assert_eq!(
        app.get_as(&sam, "/auth/users/2").await.json()["email"],
        "sam@example.com"
    );
    assert_eq!(
        app.get_as(&admin, "/auth/users/2").await.json()["email"],
        "sam@example.com"
    );

    let someone = app.get_as(&sam, "/auth/users/1").await;
    let nobody = app.get_as(&sam, "/auth/users/99").await;
    assert_eq!(
        (someone.status, nobody.status),
        (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND)
    );
    assert!(!app
        .get_as(&admin, "/auth/users/2")
        .await
        .text()
        .contains("argon2"));
}

#[tokio::test]
async fn an_item_remembers_who_made_it_without_telling_everyone() {
    let app = TestApp::new().await;
    app.user("kim").await;
    let sam = app.user("sam").await;
    let id = app.item(&sam, "Lamp").await;
    let created_by: i64 = sqlx::query_scalar("SELECT created_by FROM items WHERE id = ?")
        .bind(id)
        .fetch_one(&app.pool().await)
        .await
        .unwrap();
    assert_eq!(created_by, 2);
    assert!(app.get("/api/items").await.data()["items"][0]
        .get("created_by")
        .is_none());
}
