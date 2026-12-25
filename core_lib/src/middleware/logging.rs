use crate::AppState;
use axum::{
    extract::{ConnectInfo, MatchedPath, Request, State},
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Instant;
use tracing::{error, info, info_span, Instrument};
use uuid::Uuid;

const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");
const X_RESPONSE_TIME: HeaderName = HeaderName::from_static("x-response-time");

#[derive(Debug, Clone, Copy)]
pub struct ClientAddress(pub IpAddr);

/// Logs and counts every request. The query string stays out of the log, because that's where
/// people paste tokens.
pub async fn log_request(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let address = client_address(&request, &state.trusted_proxies);
    request.extensions_mut().insert(ClientAddress(address));

    let id = Uuid::new_v4().to_string();
    let method = request.method().clone();
    let route = request.extensions().get::<MatchedPath>().cloned();
    let span = info_span!("request", %id, %address, %method, path = request.uri().path());

    let start = Instant::now();
    let mut response = next.run(request).instrument(span.clone()).await;
    let took = start.elapsed();

    let status = response.status();
    state.metrics.record(
        &method,
        route.as_ref().map(MatchedPath::as_str),
        status,
        took,
    );
    span.in_scope(|| {
        let (status, ms) = (status.as_u16(), took.as_millis() as u64);
        if status >= 500 {
            error!(status, ms, "answered");
        } else {
            info!(status, ms, "answered");
        }
    });

    if let Ok(id) = HeaderValue::from_str(&id) {
        response.headers_mut().insert(X_REQUEST_ID, id);
    }
    if let Ok(ms) = HeaderValue::from_str(&format!("{}ms", took.as_millis())) {
        response.headers_mut().insert(X_RESPONSE_TIME, ms);
    }
    response
}

/// Anyone can send X-Forwarded-For, so it is only believed from a proxy in the config. Each proxy
/// adds the address it heard from at the end, which is why this walks backwards.
fn client_address(request: &Request, trusted_proxies: &[IpAddr]) -> IpAddr {
    let mut client = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |ConnectInfo(peer)| {
            peer.ip().to_canonical()
        });

    let forwarded: Vec<&str> = request
        .headers()
        .get_all("x-forwarded-for")
        .iter()
        .flat_map(|value| value.to_str().unwrap_or("").split(','))
        .collect();
    for address in forwarded.iter().rev() {
        match address.trim().parse::<IpAddr>() {
            Ok(address) if trusted_proxies.contains(&client) => client = address.to_canonical(),
            _ => break,
        }
    }
    client
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn address(peer: &str, forwarded: &str, trusted: &[&str]) -> String {
        let mut request = Request::builder()
            .header("x-forwarded-for", forwarded)
            .body(Body::empty())
            .unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(peer.parse().unwrap(), 5000)));
        let trusted: Vec<IpAddr> = trusted.iter().map(|proxy| proxy.parse().unwrap()).collect();
        client_address(&request, &trusted).to_string()
    }

    #[test]
    fn a_forwarded_address_counts_only_from_a_trusted_proxy() {
        assert_eq!(address("192.0.2.1", "203.0.113.9", &[]), "192.0.2.1");
        assert_eq!(
            address("192.0.2.1", "203.0.113.9", &["10.0.0.1"]),
            "192.0.2.1"
        );
        assert_eq!(
            address("10.0.0.1", "203.0.113.9", &["10.0.0.1"]),
            "203.0.113.9"
        );
        assert_eq!(
            address("::ffff:10.0.0.1", "203.0.113.9", &["10.0.0.1"]),
            "203.0.113.9"
        );
    }

    #[test]
    fn an_address_the_client_made_up_is_not_the_one_used() {
        assert_eq!(
            address("10.0.0.1", "1.1.1.1, 203.0.113.9", &["10.0.0.1"]),
            "203.0.113.9"
        );
        assert_eq!(
            address(
                "10.0.0.1",
                "1.1.1.1, 203.0.113.9, 10.0.0.2",
                &["10.0.0.1", "10.0.0.2"]
            ),
            "203.0.113.9"
        );
        assert_eq!(
            address("10.0.0.1", "1.1.1.1, nonsense", &["10.0.0.1"]),
            "10.0.0.1"
        );
    }
}
