use crate::common::{Answer, TestApp, PASSWORD};
use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{header, Method, Request, StatusCode},
};
use serde_json::{json, Value};
use std::net::SocketAddr;

#[tokio::test]
async fn an_account_can_sign_in_by_name_or_email_and_refresh() {
    let app = TestApp::new().await;
    let created = app.register("sam").await;
    assert_eq!(created.status, StatusCode::CREATED);
    let account = created.json();
    assert_eq!(
        (
            &account["username"],
            &account["role"],
            &account["last_login"]
        ),
        (&json!("sam"), &json!("user"), &Value::Null)
    );

    for name in ["sam", "SAM", "sam@example.com"] {
        let login = app.login(name, PASSWORD).await;
        assert_eq!(login.status, StatusCode::OK, "{name}");
        assert_eq!(
            (&login.json()["token_type"], &login.json()["expires_in"]),
            (&json!("Bearer"), &json!(3600))
        );
    }

    let login = app.login("sam", PASSWORD).await.json();
    let refreshed = app
        .post(
            "",
            "/auth/refresh",
            json!({ "refresh_token": login["refresh_token"] }),
        )
        .await
        .json();
    let me = app
        .get_as(refreshed["access_token"].as_str().unwrap(), "/auth/me")
        .await;
    assert_eq!(me.json()["username"], "sam");
    assert!(me.json()["last_login"].is_string());
}

#[tokio::test]
async fn a_bad_registration_is_refused() {
    let app = TestApp::with(|config| config.rate_limit.logins_per_minute = 11).await;
    app.register("sam").await;
    let good = json!({
        "username": "kim", "email": "kim@example.com", "password": PASSWORD, "password_confirmation": PASSWORD,
    });
    for (field, value) in [
        ("username", json!("k")),
        ("username", json!("kim lee")),
        ("username", json!("sam")),
        ("username", json!("Sam")),
        ("email", json!("kim")),
        ("email", json!("SAM@example.com")),
        ("password", json!("short")),
        ("password", json!("x".repeat(2000))),
        ("password_confirmation", json!("Lamp-post-43")),
        ("password", Value::Null),
    ] {
        let mut account = good.clone();
        account[field] = value.clone();
        if field == "password" {
            account["password_confirmation"] = value.clone();
        }
        let refused = app.post("", "/auth/register", account).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{field} = {value}");
        refused.error();
    }
    assert_eq!(
        app.post("", "/auth/register", good).await.status,
        StatusCode::TOO_MANY_REQUESTS,
        "that was the 12th attempt in a minute"
    );
}

#[tokio::test]
async fn a_failed_login_does_not_say_what_was_wrong() {
    let app = TestApp::new().await;
    app.register("sam").await;
    app.register("gone").await;
    sqlx::query("UPDATE users SET is_active = 0 WHERE username = 'gone'")
        .execute(&app.pool().await)
        .await
        .unwrap();

    let answers = [
        app.login("sam", "Wrong-pass-1").await,
        app.login("nobody", PASSWORD).await,
        app.login("gone", PASSWORD).await,
        app.login("sam", &"x".repeat(100_000)).await,
        app.login("' OR 1=1 --", PASSWORD).await,
    ];
    for answer in &answers {
        assert_eq!(
            (answer.status, answer.text()),
            (StatusCode::UNAUTHORIZED, answers[0].text())
        );
    }
}

/// A name that doesn't exist costs a password check too, so the time doesn't give it away.
#[tokio::test]
async fn an_unknown_name_takes_as_long_as_a_wrong_password() {
    let app = TestApp::with(|config| config.rate_limit.enable = false).await;
    app.register("sam").await;
    let mut fastest = [u128::MAX; 2];
    for _ in 0..8 {
        for (i, name) in ["sam", "nobody"].iter().enumerate() {
            let start = std::time::Instant::now();
            app.login(name, "Wrong-pass-1").await;
            fastest[i] = fastest[i].min(start.elapsed().as_micros());
        }
    }
    let [known, unknown] = fastest;
    assert!(
        unknown * 2 > known,
        "known {known} us, unknown {unknown} us"
    );
}

#[tokio::test]
async fn a_refresh_token_is_not_an_access_token() {
    let app = TestApp::new().await;
    app.register("sam").await;
    let login = app.login("sam", PASSWORD).await.json();
    let refresh = login["refresh_token"].as_str().unwrap();
    assert_eq!(
        app.get_as(refresh, "/auth/me").await.status,
        StatusCode::UNAUTHORIZED
    );
    let swapped = app
        .post(
            "",
            "/auth/refresh",
            json!({ "refresh_token": login["access_token"] }),
        )
        .await;
    assert_eq!(swapped.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn signing_out_ends_every_token_of_the_account() {
    let app = TestApp::new().await;
    let first = app.user("sam").await;
    let other = app.user("kim").await;
    let second = app.login("sam", PASSWORD).await.json();
    assert_eq!(
        app.request(Method::POST, "/auth/logout", &first, None)
            .await
            .status,
        StatusCode::OK
    );

    for token in [first.as_str(), second["access_token"].as_str().unwrap()] {
        assert_eq!(
            app.get_as(token, "/auth/me").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let refresh = app
        .post(
            "",
            "/auth/refresh",
            json!({ "refresh_token": second["refresh_token"] }),
        )
        .await;
    assert_eq!(refresh.status, StatusCode::UNAUTHORIZED);
    assert_eq!(app.get_as(&other, "/auth/me").await.status, StatusCode::OK);
    assert_eq!(app.login("sam", PASSWORD).await.status, StatusCode::OK);
}

async fn guess(app: &TestApp, address: &str, forwarded_for: &str) -> Answer {
    let guess = json!({ "username_or_email": "sam", "password": "Wrong-pass-1" });
    let request = Request::post("/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", forwarded_for)
        .extension(ConnectInfo(SocketAddr::new(
            address.parse().unwrap(),
            40000,
        )))
        .body(Body::from(guess.to_string()))
        .unwrap();
    app.send(request).await
}

#[tokio::test]
async fn guessing_passwords_is_cut_off_long_before_the_general_limit() {
    let app = TestApp::with(|config| config.rate_limit.logins_per_minute = 3).await;
    app.register("sam").await;
    for i in 0..3 {
        // A made-up X-Forwarded-For doesn't make it a different client.
        let answer = guess(&app, "192.0.2.1", &format!("203.0.113.{i}")).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let refused = guess(&app, "192.0.2.1", "203.0.113.9").await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!((1..=60).contains(&refused.header("retry-after").parse::<u32>().unwrap()));
    assert_eq!(refused.header("x-ratelimit-limit"), "3");
    refused.error();

    assert_eq!(
        guess(&app, "192.0.2.2", "").await.status,
        StatusCode::UNAUTHORIZED,
        "somebody else can still try"
    );
    let read = Request::get("/api/items")
        .extension(ConnectInfo(SocketAddr::new(
            "192.0.2.1".parse().unwrap(),
            40000,
        )))
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.send(read).await.status,
        StatusCode::OK,
        "and the same address can still read"
    );
}

#[tokio::test]
async fn clients_behind_a_trusted_proxy_are_told_apart() {
    let app = TestApp::with(|config| {
        config.rate_limit.logins_per_minute = 1;
        config.server.trusted_proxies = vec!["10.0.0.1".parse().unwrap()];
    })
    .await;
    assert_eq!(
        guess(&app, "10.0.0.1", "203.0.113.1").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        guess(&app, "10.0.0.1", "203.0.113.2").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        guess(&app, "10.0.0.1", "203.0.113.1").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        guess(&app, "10.0.0.1", "1.2.3.4, 203.0.113.2").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
}
