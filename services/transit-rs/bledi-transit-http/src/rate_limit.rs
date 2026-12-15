//! Per-IP rate limiting, ported from Python `adapters/http/rate_limit.py`.
//!
//! The gateway is the first line of defence (nginx `limit_req`); this is the
//! backstop for direct access. `X-Forwarded-For` is only honoured when
//! `TRUST_PROXY_HEADERS=1`, and only its first entry is used, mirroring the
//! Python middleware. Health endpoints are exempt so container healthchecks
//! never consume budget.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::Request as HttpRequest;
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// Requests allowed per client within one window.
pub const RATE_LIMIT_REQUESTS: usize = 60;
/// Window length in seconds.
pub const RATE_LIMIT_WINDOW: Duration = Duration::from_secs(60);

const HEALTH_PATHS: [&str; 2] = ["/health", "/api/v1/health"];

/// Process-wide limiter shared by every request.
#[derive(Clone)]
pub struct RateLimiter {
    inner: Arc<Mutex<HashMap<String, Vec<Instant>>>>,
    limit: usize,
    window: Duration,
    trust_proxy: bool,
}

impl RateLimiter {
    /// Build a limiter with the given budget. `trust_proxy` follows
    /// `TRUST_PROXY_HEADERS`, as in Python.
    pub fn new(limit: usize, window: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
            limit,
            window,
            trust_proxy: trust_proxy_headers(),
        }
    }

    /// Python's module defaults: 60 requests per 60 seconds.
    pub fn standard() -> Self {
        Self::new(RATE_LIMIT_REQUESTS, RATE_LIMIT_WINDOW)
    }

    /// Record a request for `key`; `false` means the budget is exhausted.
    fn allow(&self, key: &str, now: Instant) -> bool {
        let mut buckets = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let window = self.window;
        // Python `prune_buckets`: drop expired timestamps and idle keys.
        buckets.retain(|_, bucket| {
            bucket.retain(|at| now.duration_since(*at) < window);
            !bucket.is_empty()
        });
        let bucket = buckets.entry(key.to_string()).or_default();
        if bucket.len() >= self.limit {
            return false;
        }
        bucket.push(now);
        true
    }
}

/// Python `trust_proxy_headers`: exactly `1` or `true` (case-insensitive).
fn trust_proxy_headers() -> bool {
    match std::env::var("TRUST_PROXY_HEADERS") {
        Ok(value) => value == "1" || value.eq_ignore_ascii_case("true"),
        Err(_) => false,
    }
}

/// Python `client_key`: first `X-Forwarded-For` entry when the proxy is
/// trusted, else the socket peer, else `unknown`.
fn client_key(trust_proxy: bool, req: &HttpRequest<Body>, peer: Option<SocketAddr>) -> String {
    if trust_proxy {
        if let Some(first) = req
            .headers()
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return first.to_string();
        }
    }
    peer.map(|addr| addr.ip().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Axum middleware; install with `from_fn_with_state(RateLimiter::standard())`.
pub async fn middleware(
    State(limiter): State<RateLimiter>,
    connect_info: Option<ConnectInfo<SocketAddr>>,
    req: Request,
    next: Next,
) -> Response {
    if HEALTH_PATHS.contains(&req.uri().path()) {
        return next.run(req).await;
    }
    let key = client_key(
        limiter.trust_proxy,
        &req,
        connect_info.map(|ConnectInfo(addr)| addr),
    );
    if !limiter.allow(&key, Instant::now()) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(
                header::RETRY_AFTER,
                HeaderValue::from_str(&limiter.window.as_secs().to_string())
                    .unwrap_or_else(|_| HeaderValue::from_static("60")),
            )],
            Json(json!({ "error": "rate limit exceeded" })),
        )
            .into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn request_with_xff(value: &str) -> HttpRequest<Body> {
        Request::builder()
            .uri("/api/v1/lines")
            .header("x-forwarded-for", value)
            .body(Body::empty())
            .unwrap()
    }

    #[test]
    fn forwarded_for_is_used_only_when_trusted() {
        let req = request_with_xff("203.0.113.7, 10.0.0.1");
        let peer: SocketAddr = "10.0.0.2:5555".parse().unwrap();
        // Python takes only the first XFF entry, and only behind a proxy.
        assert_eq!(client_key(true, &req, Some(peer)), "203.0.113.7");
        assert_eq!(client_key(false, &req, Some(peer)), "10.0.0.2");
    }

    #[test]
    fn blank_forwarded_for_falls_back_to_peer() {
        let req = request_with_xff("   ");
        let peer: SocketAddr = "10.0.0.2:5555".parse().unwrap();
        assert_eq!(client_key(true, &req, Some(peer)), "10.0.0.2");
        assert_eq!(client_key(true, &req, None), "unknown");
    }
}
