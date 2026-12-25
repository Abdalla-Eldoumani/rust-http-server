//! Runs the real program: kills it halfway through an export, starts it with bad settings, stops
//! it with Ctrl+C.

use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const ITEMS: i64 = 100_000;
const SECRET: &str = "a key that is only used by the tests";

fn program(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_server"));
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.starts_with("APP_") || ["CONFIG_FILE", "LOG_FORMAT", "RUST_LOG"].contains(&&*text) {
            command.env_remove(&name);
        }
    }
    command
        .current_dir(folder)
        .env("JWT_SECRET", SECRET)
        .env("APP_RATE_LIMIT_ENABLE", "false")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    command
}

struct Server {
    process: Child,
    port: u16,
}

impl Server {
    fn start(folder: &Path) -> Self {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let log = File::options()
            .create(true)
            .append(true)
            .open(folder.join("server.log"))
            .unwrap();
        let process = program(folder)
            .env("APP_SERVER_PORT", port.to_string())
            .stdout(log)
            .spawn()
            .unwrap();
        let server = Self { process, port };
        wait_until("the server answers", || {
            TcpStream::connect(("127.0.0.1", port))
                .is_ok()
                .then_some(())
        });
        server
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> (u16, Vec<u8>) {
        let body = body.map(|json| json.to_string()).unwrap_or_default();
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nAuthorization: Bearer {token}\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a whole header")
            + 4;
        let status = std::str::from_utf8(&answer[9..12])
            .unwrap()
            .parse()
            .unwrap();
        (status, answer.split_off(end))
    }

    fn json(&self, method: &str, path: &str, token: &str, body: Option<Value>) -> Value {
        let (status, body) = self.request(method, path, token, body);
        assert!(
            status < 300,
            "{method} {path}: {status} {}",
            String::from_utf8_lossy(&body)
        );
        serde_json::from_slice(&body).unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn wait_until<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        if let Some(found) = check() {
            return found;
        }
        sleep(Duration::from_millis(20));
    }
    panic!("waited five minutes until {what}");
}

fn query<T: Send + 'static>(folder: &Path, run: impl AsyncFnOnce(sqlx::SqlitePool) -> T) -> T {
    let url = format!("sqlite:{}", folder.join("data/app.db").display());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime
        .block_on(async { run(core_lib::database::get_database_pool(&url).await.unwrap()).await })
}

#[test]
fn an_export_survives_the_server_being_killed() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    let server = Server::start(folder);

    let password = "Lamp-post-42";
    let account = json!({
        "username": "boss", "email": "boss@example.com", "password": password, "password_confirmation": password,
    });
    server.json("POST", "/auth/register", "", Some(account));
    assert!(program(folder)
        .args(["make-admin", "boss"])
        .status()
        .unwrap()
        .success());
    let login = json!({ "username_or_email": "boss", "password": password });
    let token = server.json("POST", "/auth/login", "", Some(login))["access_token"]
        .as_str()
        .unwrap()
        .to_string();

    query(folder, async |pool| {
        sqlx::query(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?)
             INSERT INTO items (name, created_at, updated_at)
             SELECT 'Item ' || i, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z' FROM n",
        )
        .bind(ITEMS)
        .execute(&pool)
        .await
        .unwrap();
    });

    let job = json!({ "job_type": "BulkExport", "payload": { "format": "json" } });
    let id = server.json("POST", "/api/jobs", &token, Some(job))["data"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = format!("/api/jobs/{id}");
    wait_until("a third of it is written", || {
        let job = server.json("GET", &path, &token, None)["data"].clone();
        (job["items"].as_i64().unwrap() > ITEMS / 3).then_some(())
    });
    drop(server);

    let (status, saved): (String, i64) = query(folder, async |pool| {
        sqlx::query_as("SELECT status, items FROM jobs")
            .fetch_one(&pool)
            .await
            .unwrap()
    });
    assert_eq!(status, "Running");
    assert!(
        0 < saved && saved < ITEMS,
        "it was killed after {saved} items, which isn't the middle"
    );

    let server = Server::start(folder);
    let finished = wait_until("the export finishes", || {
        let job = server.json("GET", &path, &token, None)["data"].clone();
        (job["status"] == "Completed").then_some(job)
    });
    assert_eq!(finished["items"], ITEMS);
    let (status, file) = server.request("GET", &format!("{path}/download"), &token, None);
    assert_eq!(
        (status, file.len() as u64),
        (200, finished["bytes"].as_u64().unwrap())
    );
    let items: Vec<Value> = serde_json::from_slice(&file).unwrap();
    assert!(
        items
            .iter()
            .map(|item| item["id"].as_i64().unwrap())
            .eq(1..=ITEMS),
        "an item is missing or there twice"
    );
    println!(
        "killed after {saved} of {ITEMS} items, and the file has all {}",
        items.len()
    );
}

#[test]
fn the_log_has_requests_in_it_and_no_secrets() {
    let folder = tempfile::tempdir().unwrap();
    let server = Server::start(folder.path());
    let secrets = [
        "Secret-pass-1",
        "secret-in-the-url",
        "secret-in-the-header",
        "secret-in-the-body",
    ];
    let login = json!({ "username_or_email": "nobody", "password": secrets[0] });
    server.request("POST", "/auth/login", "", Some(login));
    server.request("GET", "/ws?token=secret-in-the-url", "", None);
    server.request("GET", "/auth/me", secrets[2], None);
    let refresh = json!({ "refresh_token": secrets[3] });
    server.request("POST", "/auth/refresh", "", Some(refresh));

    let log = wait_until("the log is written", || {
        let log = std::fs::read_to_string(folder.path().join("server.log")).unwrap();
        log.contains("/auth/refresh").then_some(log)
    });
    assert!(
        log.contains("address=127.0.0.1 method=POST path=\"/auth/login\"}: answered status=401"),
        "{log}"
    );
    for secret in secrets.iter().chain([&SECRET]) {
        assert!(!log.contains(secret), "{secret} is in the log:\n{log}");
    }
}

#[test]
fn it_will_not_start_with_settings_it_cannot_honour() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    std::fs::write(folder.join("typo.toml"), "[server]\nprot = 4000\n").unwrap();
    let refusal = |command: &mut Command| {
        let Output { status, stderr, .. } = command.stderr(Stdio::piped()).output().unwrap();
        assert!(!status.success());
        String::from_utf8(stderr).unwrap()
    };
    assert!(refusal(program(folder).env("JWT_SECRET", "secret")).contains("at least 32 characters"));
    assert!(refusal(program(folder).env("CONFIG_FILE", "missing.toml")).contains("missing.toml"));
    assert!(refusal(program(folder).env("CONFIG_FILE", "typo.toml")).contains("prot"));
    assert!(refusal(program(folder).env("APP_SERVER_PORT", "many")).contains("port"));
    assert!(
        refusal(program(folder).args(["make-admin", "nobody"])).contains("no user called nobody")
    );
    assert!(refusal(program(folder).arg("--help")).contains("usage"));
}

#[cfg(unix)]
#[test]
fn ctrl_c_stops_it_cleanly() {
    let folder = tempfile::tempdir().unwrap();
    let mut server = Server::start(folder.path());
    let pid = server.process.id().to_string();
    assert!(Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .unwrap()
        .success());
    let status = wait_until("it stops", || server.process.try_wait().unwrap());
    assert!(status.success(), "{status}");
}
