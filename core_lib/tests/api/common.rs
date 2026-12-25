use axum::{
    body::{to_bytes, Body, Bytes},
    http::{header, HeaderMap, Method, Request, StatusCode},
    Router,
};
use core_lib::{
    auth::UserRepository, create_app, database::get_database_pool, AppConfig, AppState,
};
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

pub const PASSWORD: &str = "Lamp-post-42";
pub const JWT_SECRET: &str = "a key that is only used by the tests";

/// The whole server on a database of its own, without the network. The folder goes when this does.
pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub config: AppConfig,
    pub folder: TempDir,
}

pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.text()))
    }

    pub fn data(&self) -> Value {
        self.json()["data"].clone()
    }

    pub fn error(&self) -> String {
        let json = self.json();
        assert_eq!(
            json["status"],
            self.status.as_u16(),
            "every error has the same shape: {json}"
        );
        json["error"]
            .as_str()
            .expect("an error message")
            .to_string()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }
}

impl TestApp {
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    pub async fn with(change: impl FnOnce(&mut AppConfig)) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config.database.url = format!("sqlite:{}", folder.path().join("test.db").display());
        config.files.upload_dir = folder.path().join("uploads");
        config.files.export_dir = folder.path().join("exports");
        change(&mut config);
        let state = AppState::new(&config, JWT_SECRET).await.unwrap();
        Self {
            router: create_app(state.clone(), &config),
            state,
            config,
            folder,
        }
    }

    pub async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> Answer {
        let mut request = Request::builder().method(method).uri(path);
        if !token.is_empty() {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = match body {
            Some(json) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        self.send(request.body(body).unwrap()).await
    }

    pub async fn get(&self, path: &str) -> Answer {
        self.request(Method::GET, path, "", None).await
    }

    pub async fn get_as(&self, token: &str, path: &str) -> Answer {
        self.request(Method::GET, path, token, None).await
    }

    pub async fn post(&self, token: &str, path: &str, body: Value) -> Answer {
        self.request(Method::POST, path, token, Some(body)).await
    }

    pub async fn delete(&self, token: &str, path: &str) -> Answer {
        self.request(Method::DELETE, path, token, None).await
    }

    pub async fn upload(&self, token: &str, path: &str, name: &str, contents: &[u8]) -> Answer {
        let mut body = format!(
            "--edge\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(contents);
        body.extend_from_slice(b"\r\n--edge--\r\n");
        let mut request =
            Request::post(path).header(header::CONTENT_TYPE, "multipart/form-data; boundary=edge");
        if !token.is_empty() {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        self.send(request.body(Body::from(body)).unwrap()).await
    }

    pub async fn register(&self, username: &str) -> Answer {
        let account = json!({
            "username": username,
            "email": format!("{username}@example.com"),
            "password": PASSWORD,
            "password_confirmation": PASSWORD,
        });
        self.post("", "/auth/register", account).await
    }

    pub async fn login(&self, name: &str, password: &str) -> Answer {
        self.post(
            "",
            "/auth/login",
            json!({ "username_or_email": name, "password": password }),
        )
        .await
    }

    /// Makes an account and returns its access token.
    pub async fn user(&self, username: &str) -> String {
        assert_eq!(self.register(username).await.status, StatusCode::CREATED);
        self.login(username, PASSWORD).await.json()["access_token"]
            .as_str()
            .unwrap()
            .to_string()
    }

    pub async fn admin(&self) -> String {
        let token = self.user("admin").await;
        self.users().await.make_admin("admin").await.unwrap();
        token
    }

    pub async fn users(&self) -> UserRepository {
        UserRepository::new(self.pool().await)
    }

    pub async fn pool(&self) -> sqlx::SqlitePool {
        get_database_pool(&self.config.database.url).await.unwrap()
    }

    pub async fn item(&self, token: &str, name: &str) -> i64 {
        let created = self
            .post(token, "/api/items", json!({ "name": name }))
            .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
        created.data()["id"].as_i64().unwrap()
    }
}
