//! Clients that are slow or greedy on purpose. They wait out the server's real time limits, which
//! takes about half a minute.

use axum::{
    body::{Body, Bytes},
    middleware::from_fn,
    routing::{get, post},
    Router,
};
use core_lib::{config::ServerConfig, middleware::timeout::timeout_middleware, server::serve};
use futures_util::{future::join_all, stream};
use std::{net::SocketAddr, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    task::JoinHandle,
    time::{sleep, timeout, Instant},
};

struct Running {
    address: SocketAddr,
    stop: oneshot::Sender<()>,
    done: JoinHandle<()>,
}

async fn start(config: ServerConfig) -> Running {
    let endless = || async {
        Body::from_stream(stream::repeat(Ok::<_, std::convert::Infallible>(
            Bytes::from(vec![b'x'; 65536]),
        )))
    };
    let app = Router::new()
        .route("/", get(|| async { "hello" }))
        .route(
            "/slow",
            get(|| async { sleep(Duration::from_secs(5)).await }),
        )
        .route("/endless", get(endless))
        .route(
            "/length",
            post(|body: Bytes| async move { body.len().to_string() }),
        )
        .layer(from_fn(timeout_middleware));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let done =
        tokio::spawn(
            async move { serve(listener, app, &config, async { drop(stopped.await) }).await },
        );
    Running {
        address,
        stop,
        done,
    }
}

/// Sends this much, then only listens. Returns what came back and how long the server took to hang up.
async fn send(address: SocketAddr, text: &str) -> (String, Duration) {
    let mut client = TcpStream::connect(address).await.unwrap();
    let start = Instant::now();
    client.write_all(text.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = client.read_to_end(&mut answer).await;
    (
        String::from_utf8_lossy(&answer).into_owned(),
        start.elapsed(),
    )
}

/// Reads one answer and leaves the connection open.
async fn ask(client: &mut TcpStream) -> String {
    if client
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .is_err()
    {
        return String::new();
    }
    let mut answer = vec![0; 1024];
    let read = client.read(&mut answer).await.unwrap_or(0);
    String::from_utf8_lossy(&answer[..read]).into_owned()
}

#[tokio::test]
async fn a_client_that_never_finishes_asking_is_cut_off() {
    let server = start(ServerConfig::default()).await;
    let texts = [
        "",
        "GET / HT",
        "GET / HTTP/1.1\r\nHost: x\r\n",
        "GET / HTTP/1.1\r\nHost: x\r\n\r\n",
    ];
    let answers = join_all(texts.map(|text| send(server.address, text))).await;
    for (text, (_, took)) in texts.iter().zip(answers) {
        assert!(
            took <= Duration::from_secs(15),
            "{text:?} held the connection for {took:?}"
        );
    }
}

#[tokio::test]
async fn a_client_that_never_finishes_its_body_is_told_to_go() {
    let server = start(ServerConfig::default()).await;
    let half = "POST /length HTTP/1.1\r\nHost: x\r\nContent-Length: 100\r\n\r\nhalf";
    let (answer, took) = send(server.address, half).await;
    assert!(answer.starts_with("HTTP/1.1 408 "), "{answer}");
    assert!(
        answer.contains(r#"{"error":"The request took too long","status":408}"#),
        "{answer}"
    );
    assert!(took <= Duration::from_secs(41), "{took:?}");
}

#[tokio::test]
async fn a_client_that_stops_reading_is_cut_off() {
    let server = start(ServerConfig::default()).await;
    let mut client = TcpStream::connect(server.address).await.unwrap();
    client
        .write_all(b"GET /endless HTTP/1.1\r\nHost: x\r\n\r\n")
        .await
        .unwrap();
    sleep(Duration::from_secs(35)).await;
    // Only what was already on its way is left. If the server still held on, there'd be no end to it.
    let mut nowhere = tokio::io::sink();
    let rest = tokio::io::copy(&mut client, &mut nowhere);
    assert!(timeout(Duration::from_secs(10), rest).await.is_ok());
}

#[tokio::test]
async fn one_address_gets_so_many_connections_and_no_more() {
    let server = start(ServerConfig {
        max_connections_per_address: 2,
        ..ServerConfig::default()
    })
    .await;
    let mut first = TcpStream::connect(server.address).await.unwrap();
    let mut second = TcpStream::connect(server.address).await.unwrap();
    assert!(ask(&mut first).await.ends_with("hello"));
    assert!(ask(&mut second).await.ends_with("hello"));
    let mut third = TcpStream::connect(server.address).await.unwrap();
    assert_eq!(ask(&mut third).await, "");

    drop(first);
    let next = async {
        loop {
            let mut fourth = TcpStream::connect(server.address).await.unwrap();
            if ask(&mut fourth).await.ends_with("hello") {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    assert!(timeout(Duration::from_secs(10), next).await.is_ok());
}

#[tokio::test]
async fn the_total_applies_to_everyone_and_the_share_not_to_a_proxy() {
    let config = ServerConfig {
        max_connections: 3,
        max_connections_per_address: 1,
        trusted_proxies: vec!["127.0.0.1".parse().unwrap()],
        ..ServerConfig::default()
    };
    let server = start(config).await;
    let mut open = Vec::new();
    for _ in 0..3 {
        let mut client = TcpStream::connect(server.address).await.unwrap();
        assert!(ask(&mut client).await.ends_with("hello"));
        open.push(client);
    }
    let mut fourth = TcpStream::connect(server.address).await.unwrap();
    assert_eq!(ask(&mut fourth).await, "");
}

#[tokio::test]
async fn too_much_header_is_refused() {
    let server = start(ServerConfig::default()).await;
    let long_header = format!(
        "GET / HTTP/1.1\r\nHost: x\r\nX: {}\r\n\r\n",
        "x".repeat(20_000)
    );
    let long_path = format!("GET /{} HTTP/1.1\r\nHost: x\r\n\r\n", "x".repeat(20_000));
    let many_headers = format!(
        "GET / HTTP/1.1\r\nHost: x\r\n{}\r\n",
        "X: y\r\n".repeat(200)
    );
    for text in [long_header, long_path, many_headers] {
        let (answer, _) = send(server.address, &text).await;
        assert!(answer.starts_with("HTTP/1.1 431 "), "{answer}");
    }
}

#[tokio::test]
async fn stopping_lets_a_request_finish_and_takes_no_new_ones() {
    let server = start(ServerConfig::default()).await;
    let slow = tokio::spawn(send(
        server.address,
        "GET /slow HTTP/1.1\r\nHost: x\r\n\r\n",
    ));
    sleep(Duration::from_secs(1)).await;
    server.stop.send(()).unwrap();
    sleep(Duration::from_secs(1)).await;
    assert!(TcpStream::connect(server.address).await.is_err());
    assert!(slow.await.unwrap().0.starts_with("HTTP/1.1 200 OK"));
    server.done.await.unwrap();
}
