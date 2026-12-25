use crate::common::TestApp;
use axum::http::{Method, StatusCode};
use core_lib::jobs::JobRepository;
use serde_json::{json, Value};
use std::time::Duration;

async fn add_items(app: &TestApp, count: i64) {
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?)
         INSERT INTO items (name, created_at, updated_at) SELECT 'Item ' || i, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z' FROM n",
    )
    .bind(count)
    .execute(&app.pool().await)
    .await
    .unwrap();
}

async fn submit(app: &TestApp, admin: &str, format: &str) -> String {
    let job = json!({ "job_type": "BulkExport", "payload": { "format": format } });
    let submitted = app.post(admin, "/api/jobs", job).await;
    assert_eq!(submitted.status, StatusCode::CREATED);
    assert_eq!(submitted.data()["status"], "Pending");
    submitted.data()["id"].as_str().unwrap().to_string()
}

async fn wait_for(app: &TestApp, admin: &str, id: &str, status: &str) -> Value {
    for _ in 0..400 {
        let job = app.get_as(admin, &format!("/api/jobs/{id}")).await.data();
        if job["status"] == status {
            return job;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!(
        "job {id} never became {status}: {}",
        app.get_as(admin, "/api/jobs").await.text()
    );
}

#[tokio::test]
async fn an_export_job_writes_every_item_to_a_file_you_can_download() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    add_items(&app, 1200).await;
    app.state.job_queue.start_workers(2).await.unwrap();

    for format in ["json", "csv", "yaml"] {
        let id = submit(&app, &admin, format).await;
        let job = wait_for(&app, &admin, &id, "Completed").await;
        let file = app
            .get_as(&admin, &format!("/api/jobs/{id}/download"))
            .await;
        assert_eq!(
            file.text(),
            app.get_as(&admin, &format!("/api/items/export?format={format}"))
                .await
                .text()
        );
        assert_eq!(
            (&job["items"], &job["bytes"]),
            (&json!(1200), &json!(file.body.len()))
        );
        assert!(file
            .header("content-disposition")
            .contains(&format!("items-{id}.{format}")));
    }
}

/// What a kill leaves behind: a row that says Running, and a file that is longer than its last
/// checkpoint because the page after it was half written.
#[tokio::test]
async fn a_job_cut_off_by_a_restart_carries_on_from_its_checkpoint() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    add_items(&app, 1700).await;
    let whole = app
        .get_as(&admin, "/api/items/export?format=csv")
        .await
        .text();

    let id = submit(&app, &admin, "csv").await;
    let jobs = JobRepository::new(app.pool().await);
    let mut job = jobs.claim().await.unwrap().unwrap();
    let written: usize = whole.lines().take(1 + 500).map(|line| line.len() + 1).sum();
    (job.last_id, job.items, job.bytes) = (500, 500, written as i64);
    assert!(jobs.save_progress(&job).await.unwrap());
    let part = app.config.files.export_dir.join(format!("{id}.part"));
    std::fs::write(&part, format!("{}501,\"half a ro", &whole[..written])).unwrap();

    app.state.job_queue.start_workers(1).await.unwrap();
    let finished = wait_for(&app, &admin, &id, "Completed").await;
    assert_eq!(
        app.get_as(&admin, &format!("/api/jobs/{id}/download"))
            .await
            .text(),
        whole
    );
    assert_eq!(
        (&finished["items"], &finished["bytes"]),
        (&json!(1700), &json!(whole.len()))
    );
    assert!(!part.exists());
}

#[tokio::test]
async fn a_job_whose_file_went_missing_starts_again() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    add_items(&app, 700).await;
    let id = submit(&app, &admin, "json").await;
    let jobs = JobRepository::new(app.pool().await);
    let mut job = jobs.claim().await.unwrap().unwrap();
    (job.last_id, job.items, job.bytes) = (500, 500, 12345);
    jobs.save_progress(&job).await.unwrap();

    app.state.job_queue.start_workers(1).await.unwrap();
    wait_for(&app, &admin, &id, "Completed").await;
    let file = app
        .get_as(&admin, &format!("/api/jobs/{id}/download"))
        .await
        .json();
    assert_eq!(file.as_array().unwrap().len(), 700);
}

#[tokio::test]
async fn a_cancelled_job_never_runs_and_a_finished_one_cannot_be_cancelled() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let cancelled = submit(&app, &admin, "json").await;
    let kept = submit(&app, &admin, "json").await;
    assert_eq!(
        app.delete(&admin, &format!("/api/jobs/{cancelled}/cancel"))
            .await
            .data()["status"],
        "Cancelled"
    );

    app.state.job_queue.start_workers(1).await.unwrap();
    wait_for(&app, &admin, &kept, "Completed").await;
    let job = app
        .get_as(&admin, &format!("/api/jobs/{cancelled}"))
        .await
        .data();
    assert_eq!(
        (&job["status"], &job["started_at"]),
        (&json!("Cancelled"), &Value::Null)
    );

    for id in [&cancelled, &kept] {
        let refused = app.delete(&admin, &format!("/api/jobs/{id}/cancel")).await;
        assert_eq!(refused.status, StatusCode::CONFLICT);
    }
    let no_file = app
        .get_as(&admin, &format!("/api/jobs/{cancelled}/download"))
        .await;
    assert_eq!(
        (no_file.status, no_file.error()),
        (
            StatusCode::CONFLICT,
            "There's no file, the job is Cancelled".into()
        )
    );

    let stats = app.get_as(&admin, "/api/jobs/stats").await.data();
    assert_eq!(
        (&stats["completed_jobs"], &stats["cancelled_jobs"]),
        (&json!(1), &json!(1))
    );
    let list = app
        .get_as(&admin, "/api/jobs?status=completed")
        .await
        .data();
    assert_eq!(
        (&list["total"], &list["jobs"][0]["id"]),
        (&json!(1), &json!(kept))
    );
}

/// Cancelling between two pages is what `save_progress` finds out about.
#[tokio::test]
async fn cancelling_a_running_job_stops_it_and_removes_its_file() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    let id = submit(&app, &admin, "json").await;
    let jobs = JobRepository::new(app.pool().await);
    let running = jobs.claim().await.unwrap().unwrap();
    assert!(jobs.save_progress(&running).await.unwrap());
    assert_eq!(
        app.delete(&admin, &format!("/api/jobs/{id}/cancel"))
            .await
            .status,
        StatusCode::OK
    );
    assert!(!jobs.save_progress(&running).await.unwrap());
    assert!(jobs.complete(&running).await.unwrap().is_none());
}

#[tokio::test]
async fn a_job_that_cannot_write_fails_with_a_reason() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    app.state.job_queue.start_workers(1).await.unwrap();
    std::fs::remove_dir(&app.config.files.export_dir).unwrap();
    let id = submit(&app, &admin, "json").await;
    let job = wait_for(&app, &admin, &id, "Failed").await;
    assert!(
        job["error_message"]
            .as_str()
            .unwrap()
            .contains("file system"),
        "{job}"
    );

    std::fs::create_dir(&app.config.files.export_dir).unwrap();
    let next = submit(&app, &admin, "json").await;
    wait_for(&app, &admin, &next, "Completed").await;
}

#[tokio::test]
async fn old_jobs_are_cleaned_up_with_their_files() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    app.state.job_queue.start_workers(1).await.unwrap();
    let old = submit(&app, &admin, "json").await;
    let new = submit(&app, &admin, "json").await;
    wait_for(&app, &admin, &old, "Completed").await;
    wait_for(&app, &admin, &new, "Completed").await;
    sqlx::query("UPDATE jobs SET completed_at = '2020-01-01T00:00:00Z' WHERE id = ?")
        .bind(&old)
        .execute(&app.pool().await)
        .await
        .unwrap();

    let cleaned = app
        .request(Method::POST, "/api/jobs/cleanup", &admin, None)
        .await
        .data();
    assert_eq!(cleaned["deleted_count"], 1);
    let left: Vec<String> = std::fs::read_dir(&app.config.files.export_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(left, [format!("items-{new}.json")]);
}

#[tokio::test]
async fn a_job_nobody_wrote_is_refused() {
    let app = TestApp::new().await;
    let admin = app.admin().await;
    for body in [
        json!({ "job_type": "EmailNotification", "payload": {} }),
        json!({ "job_type": "BulkExport", "payload": { "format": "xml" } }),
        json!({ "job_type": "BulkExport", "payload": { "format": "../../etc/passwd" } }),
        json!({ "job_type": "BulkExport" }),
        json!({}),
    ] {
        let refused = app.post(&admin, "/api/jobs", body.clone()).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{body}");
        refused.error();
    }
    for query in [
        "status=done",
        "sort_by=(select%20password_hash%20from%20users)",
        "limit=x",
    ] {
        assert_eq!(
            app.get_as(&admin, &format!("/api/jobs?{query}"))
                .await
                .status,
            StatusCode::BAD_REQUEST,
            "{query}"
        );
    }
    assert_eq!(app.get_as(&admin, "/api/jobs").await.data()["total"], 0);
}
