//! HTTP layer for the transit service.
//!
//! Layers: request ids, JSON tracing, timeout, concurrency limit, body limit.
//! Routing endpoints (`/api/v1/route/plan`, `/api/v1/route/transit`) mirror the
//! Python FastAPI surface; `/health` and `/ready` stay as liveness probes.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;

use bledi_transit_application::planner::{plan_routes, PlanRequest, OBJECTIVES};
use bledi_transit_application::present::plan_response;
use bledi_transit_application::route::{RouteRequest, Router as RouteRouter};
use bledi_transit_application::transit::transit_itinerary;
use bledi_transit_application::ServiceInfo;
use bledi_transit_domain::geo::haversine_m;
use bledi_transit_domain::modes::{canonical_mode, resolve_allowed_modes, USER_MODES};
use bledi_transit_domain::tunables::{MAX_DIRECT_WALK_M, TRANSFER_PENALTY_SEC};
use bledi_transit_graph::Graph;

pub const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// The Python API version advertised by `/api/v1/health` and `/api/v1/`.
const API_VERSION: &str = "0.2.0";

#[derive(Clone)]
pub struct AppState {
    pub info: ServiceInfo,
    pub ready: bool,
    /// Built routing graph; `None` when the data directory could not be loaded.
    pub graph: Option<Arc<Graph>>,
    /// Seed file basename reported by `/api/v1/health`.
    pub seed_file: String,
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

async fn health(State(state): State<AppState>) -> Response {
    let body = json!({
        "status": "ok",
        "service": state.info.service,
        "version": state.info.version,
        "data_profile": state.info.data_profile,
    });
    (StatusCode::OK, Json(body)).into_response()
}

async fn ready(State(state): State<AppState>) -> Response {
    if state.ready {
        StatusCode::OK.into_response()
    } else {
        StatusCode::SERVICE_UNAVAILABLE.into_response()
    }
}

/// Python `catalog.health` body.
async fn api_health(State(state): State<AppState>) -> Response {
    let (stations, lines) = state
        .graph
        .as_ref()
        .map(|g| (g.stations.len(), g.lines.len()))
        .unwrap_or((0, 0));
    let body = json!({
        "status": "ok",
        "version": API_VERSION,
        "service": "bledi.tn",
        "seed_file": state.seed_file,
        "stations_count": stations,
        "lines_count": lines,
        // Live geometry is not ported; legs fall back to cached geometry.
        "road_graph": "missing",
        "rail_graph": "missing",
        "geometry_mode": "degraded",
        "foot_overlay": "missing",
    });
    (StatusCode::OK, Json(body)).into_response()
}

/// Python `catalog.root` body.
async fn api_root() -> Response {
    let body = json!({
        "service": "bledi.tn",
        "version": API_VERSION,
        "description": "Tunisia public transport routing",
        "docs": "/docs",
        "endpoints": {
            "stations": "/api/v1/stations",
            "stations/near": "/api/v1/stations/near",
            "lines": "/api/v1/lines",
            "lines-by-number": "/api/v1/lines/{line_number}",
            "geocode": "/api/v1/geocode",
        },
    });
    (StatusCode::OK, Json(body)).into_response()
}

fn invalid(detail: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "detail": detail.into() })),
    )
        .into_response()
}

fn unavailable(detail: impl Into<String>) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "detail": detail.into() })),
    )
        .into_response()
}

fn check_lat(value: f64) -> Result<f64, String> {
    if (-90.0..=90.0).contains(&value) {
        Ok(value)
    } else {
        Err(format!("latitude out of range: {value:?}"))
    }
}

fn check_lon(value: f64) -> Result<f64, String> {
    if (-180.0..=180.0).contains(&value) {
        Ok(value)
    } else {
        Err(format!("longitude out of range: {value:?}"))
    }
}

/// Python `_split`: trim and drop empty comma-separated parts.
fn split_modes(raw: Option<&str>) -> Vec<String> {
    raw.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

#[derive(Debug, Deserialize)]
struct PlanQuery {
    start_lat: f64,
    start_lon: f64,
    end_lat: f64,
    end_lon: f64,
    #[serde(default)]
    modes_include: Option<String>,
    #[serde(default)]
    modes_exclude: Option<String>,
    #[serde(default = "default_objective")]
    objective: String,
    #[serde(default)]
    max_transfers: Option<i64>,
    #[serde(default)]
    max_walk_m: Option<f64>,
    #[serde(default = "default_itineraries")]
    max_itineraries: i64,
}

fn default_objective() -> String {
    "fastest".into()
}

fn default_itineraries() -> i64 {
    3
}

#[derive(Debug, Deserialize)]
struct TransitQuery {
    start_lat: f64,
    start_lon: f64,
    end_lat: f64,
    end_lon: f64,
}

fn no_route_message(include: &[String], exclude: &[String]) -> String {
    if !exclude.is_empty() {
        let mut remaining: Vec<&str> = USER_MODES
            .iter()
            .copied()
            .filter(|m| !exclude.iter().any(|x| canonical_mode(x) == *m))
            .collect();
        remaining.sort_unstable();
        return format!(
            "Aucun itineraire avec les modes selectionnes; essayez d'activer {}.",
            remaining.join(", ")
        );
    }
    if !include.is_empty() {
        return format!(
            "Aucun itineraire pour ces modes; essayez d'en ajouter un autre ({}).",
            USER_MODES.join(", ")
        );
    }
    "Aucun itineraire trouve entre ces deux points.".to_string()
}

async fn route_plan(
    State(state): State<AppState>,
    query: Result<Query<PlanQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Query(q) = match query {
        Ok(q) => q,
        Err(_) => return invalid("invalid request"),
    };
    let Some(graph) = state.graph.as_ref() else {
        return unavailable("routing data unavailable");
    };

    let start = match check_lat(q.start_lat).and_then(|lat| Ok((lat, check_lon(q.start_lon)?))) {
        Ok(p) => p,
        Err(detail) => return invalid(detail),
    };
    let end = match check_lat(q.end_lat).and_then(|lat| Ok((lat, check_lon(q.end_lon)?))) {
        Ok(p) => p,
        Err(detail) => return invalid(detail),
    };
    if !OBJECTIVES.contains(&q.objective.as_str()) {
        return invalid(format!(
            "unknown objective '{}'; expected one of ['fastest', 'cheapest', 'fewest_transfers']",
            q.objective
        ));
    }
    if q.max_transfers.is_some_and(|n| n < 0) {
        return invalid("max_transfers must be >= 0");
    }
    if q.max_walk_m.is_some_and(|m| m <= 0.0) {
        return invalid("max_walk_m must be > 0");
    }
    if !(1..=8).contains(&q.max_itineraries) {
        return invalid("max_itineraries must be between 1 and 8");
    }

    let include = split_modes(q.modes_include.as_deref());
    let exclude = split_modes(q.modes_exclude.as_deref());
    let allowed_vec = match resolve_allowed_modes(&include, &exclude) {
        Ok(v) => v,
        Err(detail) => return invalid(detail),
    };
    let allowed: Option<HashSet<String>> = allowed_vec.map(|v| v.into_iter().collect());
    let walk_only = allowed
        .as_ref()
        .is_some_and(|a| !a.iter().any(|m| m != "walk"));

    let max_itineraries = q.max_itineraries as usize;
    let itineraries = plan_routes(
        &RouteRouter::new(graph),
        &PlanRequest {
            start,
            end,
            allowed_modes: allowed.as_ref(),
            objective: q.objective.as_str(),
            max_transfers: q.max_transfers.map(|n| n as usize),
            max_walk_m: q.max_walk_m,
            max_itineraries,
        },
    );

    let direct_m = haversine_m(start.0, start.1, end.0, end.1);
    let message = if walk_only && direct_m > MAX_DIRECT_WALK_M {
        Some(
            "La marche directe est limitee a 1 km; choisissez un mode de transport pour plus long."
                .to_string(),
        )
    } else if itineraries.is_empty() {
        Some(no_route_message(&include, &exclude))
    } else {
        None
    };

    let query_echo = json!({
        "start": { "lat": q.start_lat, "lon": q.start_lon },
        "end": { "lat": q.end_lat, "lon": q.end_lon },
        "modes_include": include,
        "modes_exclude": exclude,
        "objective": q.objective,
        "max_transfers": q.max_transfers,
        "max_walk_m": q.max_walk_m,
        "max_itineraries": q.max_itineraries,
    });
    Json(plan_response(query_echo, &itineraries, message.as_deref())).into_response()
}

async fn route_transit(
    State(state): State<AppState>,
    query: Result<Query<TransitQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Query(q) = match query {
        Ok(q) => q,
        Err(_) => return invalid("invalid request"),
    };
    let Some(graph) = state.graph.as_ref() else {
        return unavailable("routing data unavailable");
    };

    let start = match check_lat(q.start_lat).and_then(|lat| Ok((lat, check_lon(q.start_lon)?))) {
        Ok(p) => p,
        Err(detail) => return invalid(detail),
    };
    let end = match check_lat(q.end_lat).and_then(|lat| Ok((lat, check_lon(q.end_lon)?))) {
        Ok(p) => p,
        Err(detail) => return invalid(detail),
    };

    // `route/transit` is the default single search: every mode, standard
    // transfer penalty, default access/egress walk caps.
    let plan = RouteRouter::new(graph).route(&RouteRequest {
        start,
        end,
        allowed_modes: None,
        transfer_penalty_s: Some(TRANSFER_PENALTY_SEC),
        max_walk_m: None,
    });
    Json(transit_itinerary(plan.as_ref(), graph)).into_response()
}

/// Build the router. `concurrency` bounds in-flight requests.
pub fn router(state: AppState, concurrency: usize) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/api/v1/health", get(api_health))
        .route("/api/v1/", get(api_root))
        .route("/api/v1/route/plan", get(route_plan))
        .route("/api/v1/route/transit", get(route_transit))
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
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use serde_json::Value;
    use std::path::PathBuf;
    use tower::ServiceExt;

    fn data_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    fn state() -> AppState {
        let graph = bledi_transit_graph::load_legacy(&data_dir())
            .ok()
            .map(Arc::new);
        AppState {
            info: bledi_transit_application::service_info("legacy"),
            ready: true,
            graph,
            seed_file: "seed_all_tunisia_routes.tagged.json".into(),
        }
    }

    async fn get(app: Router, uri: &str) -> (StatusCode, Value) {
        let res = app
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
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

    #[tokio::test]
    async fn api_health_and_root_match_python_shape() {
        let app = router(state(), 8);
        let (status, body) = get(app.clone(), "/api/v1/health").await;
        assert_eq!(status, StatusCode::OK);
        for key in [
            "status",
            "version",
            "service",
            "seed_file",
            "stations_count",
            "lines_count",
            "road_graph",
            "rail_graph",
            "geometry_mode",
            "foot_overlay",
        ] {
            assert!(body.get(key).is_some(), "health missing {key}");
        }
        let (status, body) = get(app, "/api/v1/").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["service"], "bledi.tn");
        assert_eq!(body["version"], "0.2.0");
        assert!(body["endpoints"]["stations"].is_string());
    }

    #[tokio::test]
    async fn route_plan_matches_planner_fixture() {
        let app = router(state(), 8);
        // G01 from tests/golden_routes.json.
        let (status, body) = get(
            app,
            "/api/v1/route/plan?start_lat=36.8002&start_lon=10.19283&end_lat=36.883042&end_lon=10.333452&objective=fastest",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        for key in ["query", "itineraries", "available_modes", "message"] {
            assert!(body.get(key).is_some(), "plan missing {key}");
        }
        let its = body["itineraries"].as_array().unwrap();
        assert!(!its.is_empty(), "expected at least one itinerary");
        let it = &its[0];
        for key in [
            "id",
            "label",
            "rank_reason",
            "duration_min",
            "duration_s",
            "transfers",
            "fare_estimate_dinars",
            "estimated",
            "modes_used",
            "legs",
            "geometry_complete",
            "gaps",
            "searched_for",
        ] {
            assert!(it.get(key).is_some(), "itinerary missing {key}");
        }
        // The walk candidate hardcodes an incomplete report with no gaps; every
        // searched itinerary derives the flag from its gap list.
        if it["searched_for"] != "walk" {
            assert_eq!(
                it["geometry_complete"].as_bool().unwrap(),
                it["gaps"].as_array().unwrap().is_empty()
            );
        }

        // The planner fixture is the authoritative Python output for G01.
        let fixture_path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/planner/plan_fastest.json");
        let fixture: Value =
            serde_json::from_str(&std::fs::read_to_string(fixture_path).unwrap()).unwrap();
        let case = fixture["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "G01")
            .expect("G01 in the planner fixture");
        let expected = &case["itineraries"][0];
        for key in [
            "mode",
            "duration_min",
            "duration_s",
            "transfers",
            "searched_for",
            "modes_used",
        ] {
            assert_eq!(it[key], expected[key], "itinerary {key} differs");
        }
        assert_eq!(it["fare_estimate_dinars"], expected["fare_dinars"]);
    }

    #[tokio::test]
    async fn route_plan_rejects_bad_latitude() {
        let app = router(state(), 8);
        let (status, body) = get(
            app,
            "/api/v1/route/plan?start_lat=95&start_lon=10.1&end_lat=36.8&end_lon=10.3",
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["detail"]
            .as_str()
            .unwrap()
            .starts_with("latitude out of range:"));
    }

    #[tokio::test]
    async fn route_transit_returns_the_client_envelope() {
        let app = router(state(), 8);
        let (status, body) = get(
            app,
            "/api/v1/route/transit?start_lat=36.8065&start_lon=10.1815&end_lat=36.8404&end_lon=10.3242",
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["source"], "local-router");
        assert!(body.get("best_fastest").is_some() || body.get("error").is_some());
        if let Some(opt) = body.get("best_fastest") {
            for key in [
                "duration",
                "duration_min",
                "transfers",
                "has_walk_transfer",
                "steps",
            ] {
                assert!(opt.get(key).is_some(), "option missing {key}");
            }
            assert!(body["legs"].is_array());
        }
    }
}
