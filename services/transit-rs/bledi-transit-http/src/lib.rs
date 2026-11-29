//! HTTP layer for the transit service (R1 scaffold).
//!
//! Layers: request ids, JSON tracing, timeout, concurrency limit, body limit.
//! CORS, rate limiting and trust-proxy IP logic arrive with `bledi-common`
//! in R1b. Routing endpoints arrive in R4; only /health and /ready exist here.

use std::time::Duration;

use axum::extract::Request;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

use bledi_transit_application::ServiceInfo;

pub const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub info: ServiceInfo,
    pub ready: bool,
}

/// Attach a request id to every span; clients may pass `x-request-id`.
fn make_span(req: &Request) -> Span {
    let id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .map(str::to_owned)
        .unwrap_or_else(uuid_v4_like);
    tracing::info_span!("http_request", request_id = %id, method = %req.method(), path = %req.uri().path())
}

/// Deterministic fallback id without a dependency; R1b uses bledi-common.
fn uuid_v4_like() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("req-{:016x}", n)
}

async fn health(axum::extract::State(state): axum::extract::State<AppState>) -> Response {
    let body = serde_json::json!({
        "status": "ok",
        "service": state.info.service,
        "version": state.info.version,
        "data_profile": state.info.data_profile,
    });
    (StatusCode::OK, axum::Json(body)).into_response()
}

async fn ready(axum::extract::State(state): axum::extract::State<AppState>) -> Response {
    if state.ready {
        StatusCode::OK.into_response()
    } else {
        StatusCode::SERVICE_UNAVAILABLE.into_response()
    }
}

/// Build the scaffold router. `concurrency` bounds in-flight requests.
pub fn router(state: AppState, concurrency: usize) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .layer(TimeoutLayer::new(Duration::from_secs(30)))
        .layer(tower::limit::ConcurrencyLimitLayer::new(concurrency))
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(make_span)
                .on_response(|response: &Response, latency: Duration, span: &Span| {
                    let _ = span;
                    tracing::info!(status = %response.status(), latency_ms = latency.as_millis());
                }),
        )
        .layer(axum::middleware::from_fn(
            |req: Request, next: axum::middleware::Next| async move {
                let mut res = next.run(req).await;
                res.headers_mut().insert(
                    header::X_CONTENT_TYPE_OPTIONS,
                    HeaderValue::from_static("nosniff"),
                );
                res
            },
        ))
        // Shared CORS rules: no wildcard, local origins only by default.
        .layer(bledi_common::cors::layer(
            bledi_common::cors::parse_allowed_origins(
                &bledi_common::cors::DEFAULT_ALLOWED_ORIGINS.join(","),
            )
            .expect("the built-in local origins are valid"),
        ))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn state() -> AppState {
        AppState {
            info: bledi_transit_application::service_info("legacy"),
            ready: true,
        }
    }

    #[tokio::test]
    async fn health_and_ready_respond() {
        let app = router(state(), 8);
        for path in ["/health", "/ready"] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
        }
    }
}
