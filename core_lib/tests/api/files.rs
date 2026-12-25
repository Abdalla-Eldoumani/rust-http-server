use crate::common::TestApp;
use axum::http::{Method, StatusCode};
use serde_json::json;
use std::path::Path;

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| if path.is_dir() { files_in(&path) } else { 1 })
        .sum()
}

#[tokio::test]
async fn a_file_can_be_uploaded_read_attached_and_deleted() {
    let app = TestApp::new().await;
    let sam = app.user("sam").await;
    let item = app.item(&sam, "Lamp").await;

    let uploaded = app
        .upload(
            &sam,
            "/api/files/upload",
            "résumé 1.txt",
            "Hello".as_bytes(),
        )
        .await;
    assert_eq!(uploaded.status, StatusCode::CREATED);
    let file = uploaded.json();
    assert_eq!(
        (&file["original_filename"], &file["size"]),
        (&json!("résumé 1.txt"), &json!(5))
    );
    assert!(file.get("path").is_none());
    let path = format!("/api/files/{}", file["id"].as_str().unwrap());

    let served = app.get_as(&sam, &format!("{path}/serve")).await;
    assert_eq!(
        (served.text().as_str(), served.header("content-disposition")),
        ("Hello", "inline")
    );
    assert_eq!(served.header("content-type"), "text/plain; charset=utf-8");
    let downloaded = app.get_as(&sam, &format!("{path}/download")).await;
    assert_eq!(downloaded.text(), "Hello");
    assert_eq!(
        downloaded.header("content-disposition"),
        "attachment; filename=\"r_sum_ 1.txt\"; filename*=UTF-8''r%C3%A9sum%C3%A9%201.txt"
    );

    let attached = app
        .post(
            &sam,
            &format!("{path}/associate"),
            json!({ "item_id": item }),
        )
        .await;
    assert_eq!(attached.json()["item_id"], item);
    assert_eq!(
        app.get_as(&sam, &format!("/api/files/item/{item}"))
            .await
            .json()["total"],
        1
    );
    let nowhere = app
        .post(
            &sam,
            &format!("{path}/associate"),
            json!({ "item_id": 999 }),
        )
        .await;
    assert_eq!(nowhere.status, StatusCode::BAD_REQUEST);

    assert_eq!(app.delete(&sam, &path).await.status, StatusCode::NO_CONTENT);
    assert_eq!(
        app.get_as(&sam, &format!("{path}/info")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(files_in(&app.config.files.upload_dir), 0);
}

#[tokio::test]
async fn somebody_elses_file_looks_like_no_file_at_all() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let sam = app.user("sam").await;
    let kim = app.user("kim").await;
    let item = app.item(&sam, "Lamp").await;
    let upload = format!("/api/files/upload?item_id={item}");
    let id = app
        .upload(&sam, &upload, "secret.txt", b"secret")
        .await
        .json()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let requests = [
        (Method::GET, format!("/api/files/{id}/info"), None),
        (Method::GET, format!("/api/files/{id}/serve"), None),
        (Method::GET, format!("/api/files/{id}/download"), None),
        (
            Method::POST,
            format!("/api/files/{id}/associate"),
            Some(json!({ "item_id": null })),
        ),
        (Method::DELETE, format!("/api/files/{id}"), None),
    ];
    for (method, path, body) in requests {
        let answer = app.request(method.clone(), &path, &kim, body).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    assert_eq!(app.get_as(&kim, "/api/files").await.json()["total"], 0);
    assert_eq!(
        app.get_as(&kim, &format!("/api/files/item/{item}"))
            .await
            .json()["total"],
        0
    );

    assert_eq!(
        app.get_as(&sam, "/api/files").await.json()["files"][0]["id"],
        id
    );
    assert_eq!(
        app.get_as(&admin, &format!("/api/files/{id}/serve"))
            .await
            .text(),
        "secret"
    );
}

#[tokio::test]
async fn a_refused_upload_leaves_nothing_on_the_disk() {
    let app = TestApp::with(|config| config.files.megabytes_per_user = 1).await;
    let sam = app.user("sam").await;
    let png = b"\x89PNG\r\n\x1a\nrest";
    for (name, contents, path) in [
        (
            "page.html",
            b"<script>alert(1)</script>".as_slice(),
            "/api/files/upload",
        ),
        ("logo.svg", b"<svg onload=alert(1)>", "/api/files/upload"),
        (
            "photo.png",
            b"<script>alert(1)</script>",
            "/api/files/upload",
        ),
        ("photo.png.exe", png, "/api/files/upload"),
        ("", b"hello", "/api/files/upload"),
        ("notes.txt", b"\0\0", "/api/files/upload"),
        ("photo.png", png, "/api/files/upload?item_id=999"),
        ("photo.png", png, "/api/files/upload?item=1"),
    ] {
        let refused = app.upload(&sam, path, name, contents).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{name} to {path}");
        refused.error();
    }
    assert_eq!(
        app.upload("", "/api/files/upload", "notes.txt", b"hello")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(files_in(&app.config.files.upload_dir), 0);

    let half = vec![b'x'; 600 * 1024];
    assert_eq!(
        app.upload(&sam, "/api/files/upload", "half.txt", &half)
            .await
            .status,
        StatusCode::CREATED
    );
    let full = app
        .upload(&sam, "/api/files/upload", "half.txt", &half)
        .await;
    assert_eq!(
        (full.status, full.error()),
        (
            StatusCode::BAD_REQUEST,
            "Your 1 MB are full, delete a file first".into()
        )
    );
    assert_eq!(files_in(&app.config.files.upload_dir), 1);
}

#[tokio::test]
async fn a_name_cannot_put_a_file_anywhere_else() {
    let app = TestApp::new().await;
    let sam = app.user("sam").await;
    for name in [
        "../../escape.txt",
        "/tmp/escape.txt",
        "..\\escape.txt",
        "%2e%2e%2fescape.txt",
        "CON.txt",
    ] {
        let uploaded = app.upload(&sam, "/api/files/upload", name, b"hello").await;
        assert_eq!(uploaded.status, StatusCode::CREATED, "{name}");
        let stored = uploaded.json()["filename"].as_str().unwrap().to_string();
        assert_eq!(
            stored,
            format!("{}.txt", uploaded.json()["id"].as_str().unwrap())
        );
    }
    assert_eq!(files_in(&app.config.files.upload_dir), 5);
    assert_eq!(
        files_in(app.folder.path()),
        5 + 3,
        "the uploads and the three files of the database"
    );

    for path in [
        "/assets/..%2f..%2fCargo.toml",
        "/assets/%2fetc%2fpasswd",
        "/api/files/..%2f..%2ftest.db/serve",
        "/health/..%2f",
    ] {
        let answer = app.get_as(&sam, path).await.status;
        assert!(
            [StatusCode::NOT_FOUND, StatusCode::BAD_REQUEST].contains(&answer),
            "{path}: {answer}"
        );
    }
}

#[tokio::test]
async fn a_file_a_browser_might_run_goes_out_as_a_download() {
    let app = TestApp::new().await;
    let sam = app.user("sam").await;
    let xml = b"<html xmlns='http://www.w3.org/1999/xhtml'><script>alert(1)</script></html>";
    let id = app
        .upload(&sam, "/api/files/upload", "page.xml", xml)
        .await
        .json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let served = app.get_as(&sam, &format!("/api/files/{id}/serve")).await;
    assert!(served
        .header("content-disposition")
        .starts_with("attachment;"));
    assert_eq!(served.header("x-content-type-options"), "nosniff");
    assert!(served.header("content-security-policy").contains("sandbox"));
}
