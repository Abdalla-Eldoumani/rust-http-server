//! The accept loop. axum's own has no time limit on headers and no cap on connections, so one
//! machine could hold every socket open.

use crate::config::ServerConfig;
use crate::slots::{Slot, Slots};
use axum::{body::Body, extract::ConnectInfo, http::Request, Router};
use hyper::{body::Incoming, server::conn::http1, service::Service};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::{pin, Pin};
use std::sync::Arc;
use std::task::{ready, Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use tokio::time::{sleep, timeout, Sleep};
use tracing::{debug, warn};

/// To send a request's headers. A connection that is kept open gets as long to start the next one.
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// Without the client taking a single byte of the answer.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEADER_BYTES: usize = 16 * 1024;

/// Serves until `stop` finishes, then lets the open connections finish what they are doing.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    config: &ServerConfig,
    stop: impl Future<Output = ()>,
) {
    let places = Arc::new(Semaphore::new(config.max_connections as usize));
    let per_address = Slots::new(config.max_connections_per_address);
    let (stopping, stopped) = watch::channel(false);
    let mut stop = pin!(stop);

    loop {
        let accepted = tokio::select! {
            _ = &mut stop => break,
            accepted = listener.accept() => accepted,
        };
        let (stream, address) = match accepted {
            Ok(accepted) => accepted,
            Err(e) => {
                // Out of file descriptors, most likely. Trying again at once would only spin.
                warn!("couldn't accept a connection: {e}");
                sleep(Duration::from_millis(100)).await;
                continue;
            }
        };

        let Ok(place) = places.clone().try_acquire_owned() else {
            debug!(%address, "refused, the server is full");
            continue;
        };
        // Everybody behind a proxy arrives from its address, so only the total applies to it.
        let slot = if config
            .trusted_proxies
            .contains(&address.ip().to_canonical())
        {
            None
        } else {
            match per_address.take(address.ip()) {
                Some(slot) => Some(slot),
                None => {
                    debug!(%address, "refused, too many connections from this address");
                    continue;
                }
            }
        };

        let _ = stream.set_nodelay(true);
        let client = Client {
            stream,
            stalled: None,
            _place: place,
            _slot: slot,
        };
        tokio::spawn(serve_connection(
            client,
            address,
            app.clone(),
            stopped.clone(),
        ));
    }

    drop(listener);
    stopping.send_replace(true);
    // Each open connection holds a place, WebSockets too, so having them all means they're closed.
    if timeout(
        SHUTDOWN_TIMEOUT,
        places.acquire_many(config.max_connections),
    )
    .await
    .is_err()
    {
        warn!(
            "some connections were still open after {} seconds",
            SHUTDOWN_TIMEOUT.as_secs()
        );
    }
}

async fn serve_connection(
    client: Client,
    address: SocketAddr,
    app: Router,
    mut stopped: watch::Receiver<bool>,
) {
    let app = TowerToHyperService::new(app);
    let service = hyper::service::service_fn(move |mut request: Request<Incoming>| {
        request.extensions_mut().insert(ConnectInfo(address));
        app.call(request.map(Body::new))
    });

    let mut http = http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT)
        .max_header_size(MAX_HEADER_BYTES);
    let mut connection = pin!(http
        .serve_connection(TokioIo::new(client), service)
        .with_upgrades());

    let stop = async { stopped.wait_for(|stopped| *stopped).await.is_ok() };
    let result = tokio::select! {
        result = &mut connection => result,
        _ = stop => {
            connection.as_mut().graceful_shutdown();
            connection.await
        }
    };
    if let Err(e) = result {
        debug!(%address, "connection ended early: {e}");
    }
}

/// An accepted socket. It keeps its place in the count until it is dropped, which covers a
/// WebSocket for as long as it lives, and it gives up on a client that stops reading.
struct Client {
    stream: TcpStream,
    stalled: Option<Pin<Box<Sleep>>>,
    _place: OwnedSemaphorePermit,
    _slot: Option<Slot>,
}

impl Client {
    fn written<T>(
        &mut self,
        cx: &mut Context<'_>,
        progress: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if progress.is_ready() {
            self.stalled = None;
            return progress;
        }
        let deadline = self
            .stalled
            .get_or_insert_with(|| Box::pin(sleep(WRITE_TIMEOUT)));
        ready!(deadline.as_mut().poll(cx));
        Poll::Ready(Err(io::ErrorKind::TimedOut.into()))
    }
}

impl AsyncRead for Client {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Client {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        let progress = Pin::new(&mut self.stream).poll_write(cx, data);
        self.written(cx, progress)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let progress = Pin::new(&mut self.stream).poll_write_vectored(cx, data);
        self.written(cx, progress)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
