//! Counts requests per address over the last minute, with a second, lower limit for signing in.

use crate::config::RateLimitConfig;
use crate::middleware::logging::ClientAddress;
use crate::AppState;
use axum::{
    extract::{Extension, Request, State},
    http::{header::RETRY_AFTER, HeaderName, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use parking_lot::Mutex;
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

const X_RATELIMIT_LIMIT: HeaderName = HeaderName::from_static("x-ratelimit-limit");
const X_RATELIMIT_REMAINING: HeaderName = HeaderName::from_static("x-ratelimit-remaining");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RateLimitKey {
    Request(IpAddr),
    Login(IpAddr),
}

#[derive(Clone)]
pub struct RateLimiter {
    requests: Arc<Mutex<HashMap<RateLimitKey, Vec<Instant>>>>,
    config: RateLimitConfig,
    window: Duration,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            requests: Arc::new(Mutex::new(HashMap::new())),
            config,
            window: Duration::from_secs(60),
        }
    }

    /// Counts one request and says how many are left, unless the limits are switched off.
    pub fn check(&self, key: RateLimitKey) -> Result<Option<usize>, RateLimitError> {
        if !self.config.enable {
            return Ok(None);
        }

        let limit = self.get_limit_for_key(key);
        let now = Instant::now();
        let mut requests = self.requests.lock();
        let entries = requests.entry(key).or_default();
        entries.retain(|&instant| now.duration_since(instant) < self.window);

        if entries.len() >= limit {
            let reset_in = self.window.saturating_sub(now.duration_since(entries[0]));
            return Err(RateLimitError {
                limit,
                retry_after_seconds: reset_in.as_secs() + 1,
            });
        }

        entries.push(now);
        Ok(Some(limit - entries.len()))
    }

    fn get_limit_for_key(&self, key: RateLimitKey) -> usize {
        match key {
            RateLimitKey::Request(_) => self.config.requests_per_minute,
            RateLimitKey::Login(_) => self.config.logins_per_minute,
        }
    }

    pub fn cleanup_expired(&self) {
        let now = Instant::now();
        self.requests.lock().retain(|_, entries| {
            entries.retain(|&instant| now.duration_since(instant) < self.window);
            !entries.is_empty()
        });
    }
}

#[derive(Debug)]
pub struct RateLimitError {
    pub retry_after_seconds: u64,
    pub limit: usize,
}

impl IntoResponse for RateLimitError {
    fn into_response(self) -> Response {
        let seconds = self.retry_after_seconds;
        let headers = [
            (X_RATELIMIT_LIMIT, HeaderValue::from(self.limit)),
            (X_RATELIMIT_REMAINING, HeaderValue::from(0)),
            (RETRY_AFTER, HeaderValue::from(seconds)),
        ];
        let body = json!({
            "error": format!("Too many requests, try again in {seconds} seconds"),
            "status": 429,
        });
        (StatusCode::TOO_MANY_REQUESTS, headers, Json(body)).into_response()
    }
}

pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    Extension(ClientAddress(address)): Extension<ClientAddress>,
    request: Request,
    next: Next,
) -> Result<Response, RateLimitError> {
    let limiter = &state.rate_limiter;
    let key = RateLimitKey::Request(network_of(address));
    let remaining = limiter.check(key)?;

    let mut response = next.run(request).await;
    if let Some(remaining) = remaining {
        let headers = response.headers_mut();
        headers
            .entry(X_RATELIMIT_LIMIT)
            .or_insert(HeaderValue::from(limiter.get_limit_for_key(key)));
        headers
            .entry(X_RATELIMIT_REMAINING)
            .or_insert(HeaderValue::from(remaining));
    }
    Ok(response)
}

/// For the routes that hash a password. They are the ones worth guessing at, and the most expensive.
pub async fn login_limit_middleware(
    State(state): State<AppState>,
    Extension(ClientAddress(address)): Extension<ClientAddress>,
    request: Request,
    next: Next,
) -> Result<Response, RateLimitError> {
    state
        .rate_limiter
        .check(RateLimitKey::Login(network_of(address)))?;
    Ok(next.run(request).await)
}

/// A home connection gets a whole /64 of IPv6, so counting single addresses would limit nobody.
pub fn network_of(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => {
            let [a, b, c, d, ..] = v6.segments();
            Ipv6Addr::new(a, b, c, d, 0, 0, 0, 0).into()
        }
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_in_one_ipv6_network_share_a_limit() {
        let network = |address: &str| network_of(address.parse().unwrap());
        assert_eq!(network("2001:db8:1:2::1"), network("2001:db8:1:2:ffff::9"));
        assert_ne!(network("2001:db8:1:2::1"), network("2001:db8:1:3::1"));
        assert_ne!(network("192.0.2.1"), network("192.0.2.2"));
    }

    #[test]
    fn an_address_that_stops_asking_is_forgotten() {
        let mut limiter = RateLimiter::new(RateLimitConfig::default());
        limiter.window = Duration::ZERO;
        limiter
            .check(RateLimitKey::Request("192.0.2.1".parse().unwrap()))
            .unwrap();
        limiter.cleanup_expired();
        assert!(limiter.requests.lock().is_empty());
    }
}
