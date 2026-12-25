//! These go over a real socket, through the server's own accept loop.

use crate::common::TestApp;
use core_lib::run_server;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{net::SocketAddr, time::Duration};
use tokio::{net::TcpListener, net::TcpStream, sync::oneshot, time::timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::StatusCode, Error, Message},
    MaybeTlsStream, WebSocketStream,
};

struct Running {
    app: TestApp,
    address: SocketAddr,
    stop: oneshot::Sender<()>,
}

struct Client(WebSocketStream<MaybeTlsStream<TcpStream>>);

async fn start() -> Running {
    let app = TestApp::with(|config| config.rate_limit.enable = false).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let (state, config) = (app.state.clone(), app.config.clone());
    tokio::spawn(async move {
        run_server(state, &config, listener, async { drop(stopped.await) })
            .await
            .unwrap();
    });
    Running { app, address, stop }
}

impl Running {
    async fn connect(
        &self,
        query: &str,
        header: Option<(&'static str, String)>,
    ) -> Result<Client, Error> {
        let mut request = format!("ws://{}/ws{query}", self.address)
            .into_client_request()
            .unwrap();
        if let Some((name, value)) = header {
            request.headers_mut().insert(name, value.parse().unwrap());
        }
        let mut client = Client(connect_async(request).await?.0);
        assert_eq!(client.next("Connected").await["type"], "Connected");
        Ok(client)
    }

    async fn connect_as(&self, token: &str) -> Client {
        self.connect("", Some(("authorization", format!("Bearer {token}"))))
            .await
            .unwrap()
    }
}

impl Client {
    /// The next message that isn't a metrics update.
    async fn next(&mut self, waiting_for: &str) -> Value {
        loop {
            let message = timeout(Duration::from_secs(10), self.0.next())
                .await
                .unwrap_or_else(|_| panic!("no {waiting_for} came"))
                .unwrap_or_else(|| panic!("closed while waiting for {waiting_for}"))
                .unwrap();
            if let Message::Text(text) = message {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] != "MetricsUpdate" {
                    return message;
                }
            }
        }
    }

    async fn is_closed(&mut self) -> bool {
        timeout(Duration::from_secs(10), async {
            while let Some(Ok(message)) = self.0.next().await {
                if message.is_close() {
                    return;
                }
            }
        })
        .await
        .is_ok()
    }
}

fn refusal(result: Result<Client, Error>) -> StatusCode {
    match result.err().expect("the server should have refused") {
        Error::Http(response) => response.status(),
        other => panic!("{other}"),
    }
}

#[tokio::test]
async fn everyone_hears_about_items_and_only_the_right_people_about_files_and_jobs() {
    let server = start().await;
    let admin_token = server.app.admin().await;
    let sam_token = server.app.user("sam").await;
    let kim_token = server.app.user("kim").await;
    let mut admin = server.connect_as(&admin_token).await;
    let mut sam = server.connect_as(&sam_token).await;
    let mut kim = server.connect_as(&kim_token).await;
    let mut nobody = server.connect("", None).await.unwrap();

    server
        .app
        .upload(&sam_token, "/api/files/upload", "hello.txt", b"hello")
        .await;
    let export = json!({ "job_type": "BulkExport", "payload": {} });
    server.app.post(&admin_token, "/api/jobs", export).await;
    for kind in ["FileUploaded", "JobStarted", "JobCompleted"] {
        assert_eq!(admin.next(kind).await["type"], kind);
    }
    assert_eq!(
        sam.next("FileUploaded").await["data"]["original_filename"],
        "hello.txt"
    );

    // The next thing each of the others hears is the item, so nothing came before it.
    server.app.item(&sam_token, "Lamp").await;
    for client in [&mut admin, &mut sam, &mut kim, &mut nobody] {
        let created = client.next("ItemCreated").await;
        assert_eq!(
            (&created["type"], &created["data"]["name"]),
            (&json!("ItemCreated"), &json!("Lamp"))
        );
    }

    kim.0
        .send(Message::text(r#"{"type":"Ping"}"#))
        .await
        .unwrap();
    assert_eq!(kim.next("Pong").await["type"], "Pong");
}

#[tokio::test]
async fn a_bad_token_is_refused_before_the_upgrade() {
    let server = start().await;
    server.app.register("sam").await;
    let login = server
        .app
        .login("sam", crate::common::PASSWORD)
        .await
        .json();
    let access = login["access_token"].as_str().unwrap();
    let refresh = login["refresh_token"].as_str().unwrap();

    let bearer = |token: &str| Some(("authorization", format!("Bearer {token}")));
    let protocol = |token: &str| Some(("sec-websocket-protocol", format!("bearer, {token}")));
    assert!(server.connect("", bearer(access)).await.is_ok());
    assert!(server.connect("", protocol(access)).await.is_ok());
    for header in [
        bearer("nonsense"),
        bearer(refresh),
        protocol("nonsense"),
        protocol(refresh),
    ] {
        assert_eq!(
            refusal(server.connect("", header).await),
            StatusCode::UNAUTHORIZED
        );
    }

    // A token in the URL counts for nothing, so nobody has a reason to put one there.
    let mut in_url = server
        .connect(&format!("?token={access}"), None)
        .await
        .unwrap();
    server
        .app
        .upload(access, "/api/files/upload", "hello.txt", b"hello")
        .await;
    server.app.item(access, "Lamp").await;
    assert_eq!(in_url.next("ItemCreated").await["type"], "ItemCreated");
}

#[tokio::test]
async fn signing_out_closes_your_sockets() {
    let server = start().await;
    let sam_token = server.app.user("sam").await;
    let mut sam = server.connect_as(&sam_token).await;
    let mut nobody = server.connect("", None).await.unwrap();
    server
        .app
        .request(axum::http::Method::POST, "/auth/logout", &sam_token, None)
        .await;
    assert!(sam.is_closed().await);
    nobody
        .0
        .send(Message::text(r#"{"type":"Ping"}"#))
        .await
        .unwrap();
    assert_eq!(nobody.next("Pong").await["type"], "Pong");
}

#[tokio::test]
async fn one_address_cannot_take_every_socket_or_send_big_messages() {
    let server = start().await;
    let mut clients = Vec::new();
    for _ in 0..20 {
        clients.push(server.connect("", None).await.unwrap());
    }
    assert_eq!(
        refusal(server.connect("", None).await),
        StatusCode::TOO_MANY_REQUESTS
    );

    let mut loud = clients.pop().unwrap();
    loud.0.send(Message::text("x".repeat(5000))).await.unwrap();
    assert!(loud.is_closed().await);
    drop(loud);
    for _ in 0..100 {
        if server.connect("", None).await.is_ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the closed socket never gave its place back");
}

#[tokio::test]
async fn stopping_the_server_says_goodbye_to_its_sockets() {
    let server = start().await;
    let mut client = server.connect("", None).await.unwrap();
    server.stop.send(()).unwrap();
    assert!(client.is_closed().await);
    assert!(TcpStream::connect(server.address).await.is_err());
}
