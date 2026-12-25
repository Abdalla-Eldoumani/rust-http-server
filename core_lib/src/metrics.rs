//! Counts requests in memory, for `GET /api/metrics`, the dashboard and the WebSocket.

use axum::http::{Method, StatusCode};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use time::OffsetDateTime;

const RECENT_REQUESTS: usize = 20;
const TIMED_REQUESTS: usize = 1000;
const SECONDS: u64 = 60;

#[derive(Clone)]
pub struct MetricsCollector {
    counts: Arc<Mutex<Counts>>,
    started: Instant,
}

#[derive(Default)]
struct Counts {
    total: u64,
    failed: u64,
    by_method: BTreeMap<&'static str, u64>,
    by_route: HashMap<String, RouteCount>,
    /// The second it was, counted from the start, and the requests in it. The last minute only.
    by_second: VecDeque<(u64, u32)>,
    recent: VecDeque<RecentRequest>,
    durations: VecDeque<f64>,
}

#[derive(Default)]
struct RouteCount {
    count: u64,
    failed: u64,
    total_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecentRequest {
    #[serde(with = "time::serde::rfc3339")]
    pub timestamp: OffsetDateTime,
    pub method: &'static str,
    pub endpoint: String,
    pub status: u16,
    pub duration_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EndpointMetric {
    pub endpoint: String,
    pub count: u64,
    pub failed: u64,
    pub percentage: f64,
    pub average_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetricsSnapshot {
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub error_rate: f64,
    pub requests_by_method: BTreeMap<&'static str, u64>,
    pub requests_by_endpoint: Vec<EndpointMetric>,
    pub average_response_time_ms: f64,
    pub response_time_p50_ms: f64,
    pub response_time_p95_ms: f64,
    pub response_time_p99_ms: f64,
    pub uptime_seconds: u64,
    pub requests_per_second: f64,
    /// Requests in each of the last 60 seconds, the oldest first.
    pub last_minute: Vec<u32>,
    pub recent_requests: Vec<RecentRequest>,
}

impl Default for MetricsCollector {
    fn default() -> Self {
        Self {
            counts: Arc::default(),
            started: Instant::now(),
        }
    }
}

impl MetricsCollector {
    /// `route` is the pattern, `/api/items/{id}`. The path itself would add an entry for every
    /// id somebody tries, and show everyone the ids of other people's files.
    pub fn record(&self, method: &Method, route: Option<&str>, status: StatusCode, took: Duration) {
        let method = method_name(method);
        let endpoint = route.unwrap_or("no such route").to_string();
        let failed = status.as_u16() >= 400;
        let duration_ms = took.as_secs_f64() * 1000.0;
        let second = self.started.elapsed().as_secs();

        let mut counts = self.counts.lock();
        counts.total += 1;
        counts.failed += u64::from(failed);
        *counts.by_method.entry(method).or_default() += 1;

        let route = counts.by_route.entry(endpoint.clone()).or_default();
        route.count += 1;
        route.failed += u64::from(failed);
        route.total_ms += duration_ms;

        match counts.by_second.back_mut() {
            Some((last, count)) if *last == second => *count += 1,
            _ => counts.by_second.push_back((second, 1)),
        }
        while counts
            .by_second
            .front()
            .is_some_and(|(oldest, _)| oldest + SECONDS <= second)
        {
            counts.by_second.pop_front();
        }

        push_capped(&mut counts.durations, duration_ms, TIMED_REQUESTS);
        let request = RecentRequest {
            timestamp: OffsetDateTime::now_utc(),
            method,
            endpoint,
            status: status.as_u16(),
            duration_ms,
        };
        push_capped(&mut counts.recent, request, RECENT_REQUESTS);
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        let uptime = self.started.elapsed();
        let counts = self.counts.lock();
        let percent = |part: u64| {
            if counts.total == 0 {
                0.0
            } else {
                part as f64 * 100.0 / counts.total as f64
            }
        };

        let mut requests_by_endpoint: Vec<EndpointMetric> = counts
            .by_route
            .iter()
            .map(|(endpoint, route)| EndpointMetric {
                endpoint: endpoint.clone(),
                count: route.count,
                failed: route.failed,
                percentage: percent(route.count),
                average_ms: route.total_ms / route.count as f64,
            })
            .collect();
        requests_by_endpoint.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.endpoint.cmp(&b.endpoint))
        });

        let mut durations: Vec<f64> = counts.durations.iter().copied().collect();
        durations.sort_by(f64::total_cmp);
        let average = durations.iter().sum::<f64>() / durations.len().max(1) as f64;

        let now = uptime.as_secs();
        let mut last_minute = vec![0; SECONDS as usize];
        for (second, count) in &counts.by_second {
            let age = now - second;
            if age < SECONDS {
                last_minute[(SECONDS - 1 - age) as usize] = *count;
            }
        }

        MetricsSnapshot {
            total_requests: counts.total,
            successful_requests: counts.total - counts.failed,
            failed_requests: counts.failed,
            error_rate: percent(counts.failed),
            requests_by_method: counts.by_method.clone(),
            requests_by_endpoint,
            average_response_time_ms: average,
            response_time_p50_ms: percentile(&durations, 50.0),
            response_time_p95_ms: percentile(&durations, 95.0),
            response_time_p99_ms: percentile(&durations, 99.0),
            uptime_seconds: now,
            requests_per_second: counts.total as f64 / uptime.as_secs_f64().max(1.0),
            last_minute,
            recent_requests: counts.recent.iter().rev().cloned().collect(),
        }
    }
}

/// A client can invent methods, so anything unusual is counted together.
fn method_name(method: &Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PATCH",
        "DELETE" => "DELETE",
        "HEAD" => "HEAD",
        "OPTIONS" => "OPTIONS",
        _ => "OTHER",
    }
}

fn push_capped<T>(queue: &mut VecDeque<T>, value: T, most: usize) {
    if queue.len() == most {
        queue.pop_front();
    }
    queue.push_back(value);
}

fn percentile(sorted: &[f64], percent: f64) -> f64 {
    let Some(last) = sorted.len().checked_sub(1) else {
        return 0.0;
    };
    let index = percent / 100.0 * last as f64;
    let (below, above) = (
        sorted[index.floor() as usize],
        sorted[index.ceil() as usize],
    );
    below + (above - below) * index.fract()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_fall_between_the_nearest_two() {
        let times = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile(&times, 0.0), 1.0);
        assert_eq!(percentile(&times, 50.0), 3.0);
        assert_eq!(percentile(&times, 90.0), 4.6);
        assert_eq!(percentile(&times, 100.0), 5.0);
        assert_eq!(percentile(&[], 50.0), 0.0);
    }

    #[test]
    fn made_up_paths_and_methods_do_not_add_entries() {
        let metrics = MetricsCollector::default();
        for i in 0..50 {
            let method = Method::from_bytes(format!("M{i}").as_bytes()).unwrap();
            metrics.record(
                &method,
                None,
                StatusCode::NOT_FOUND,
                Duration::from_millis(2),
            );
        }
        metrics.record(
            &Method::GET,
            Some("/api/items/{id}"),
            StatusCode::OK,
            Duration::from_millis(4),
        );

        let snapshot = metrics.snapshot();
        assert_eq!(snapshot.requests_by_endpoint.len(), 2);
        assert_eq!(
            snapshot.requests_by_method,
            BTreeMap::from([("GET", 1), ("OTHER", 50)])
        );
        assert_eq!(
            (snapshot.total_requests, snapshot.failed_requests),
            (51, 50)
        );
        assert_eq!(snapshot.recent_requests.len(), RECENT_REQUESTS);
        assert_eq!(snapshot.recent_requests[0].endpoint, "/api/items/{id}");
        assert_eq!(snapshot.last_minute.iter().sum::<u32>(), 51);
    }
}
