//! HTTP layer for the transit service.
//!
//! Layers: request ids, JSON tracing, timeout, concurrency limit, body limit.
//! Routing endpoints (`/api/v1/route/plan`, `/api/v1/route/transit`) mirror the
//! Python FastAPI surface; `/health` and `/ready` stay as liveness probes.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{RawQuery, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing::Span;
use utoipa::{IntoParams, OpenApi};

use bledi_transit_application::catalog::{Catalog, CatalogError};
use bledi_transit_application::planner::{plan_routes, PlanRequest, OBJECTIVES};
use bledi_transit_application::present::plan_response;
use bledi_transit_application::route::{RouteRequest, Router as RouteRouter};
use bledi_transit_application::transit::transit_itinerary;
use bledi_transit_application::ServiceInfo;
use bledi_transit_domain::geo::haversine_m;
use bledi_transit_domain::modes::{canonical_mode, resolve_allowed_modes, USER_MODES};
use bledi_transit_domain::tunables::{MAX_DIRECT_WALK_M, TRANSFER_PENALTY_SEC};
use bledi_transit_graph::overlay_foot::OverlayFootGraph;
use bledi_transit_graph::road_graph::RoadGraph;
use bledi_transit_graph::Graph;

pub mod geocode;
pub mod rate_limit;

pub const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// The Python API version advertised by `/api/v1/health` and `/api/v1/`.
const API_VERSION: &str = "0.2.0";

/// OpenAPI document generated from the axum handlers. CI diffs its path,
/// method, parameter and status-code surface against FastAPI's `openapi.json`.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "bledi.tn",
        version = "0.2.0",
        description = "Tunisia public transport routing API"
    ),
    paths(
        api_health,
        api_root,
        api_overpass_taxi_louage,
        api_stations,
        api_network,
        api_map_rail,
        api_map_roads,
        api_map_overlays,
        api_louage_links,
        api_cities,
        api_stations_near,
        api_station_detail,
        api_lines,
        api_line_detail,
        api_search,
        api_geocode,
        api_encyclopedia,
        route_plan,
        route_transit
    )
)]
pub struct ApiDoc;

#[derive(Clone)]
pub struct AppState {
    pub info: ServiceInfo,
    pub ready: bool,
    /// Built routing graph; `None` when the data directory could not be loaded.
    pub graph: Option<Arc<Graph>>,
    /// Catalog index over the raw seed and overlays; `None` when unavailable.
    pub catalog: Option<Arc<Catalog>>,
    /// Place geocoder (Nominatim). `None` disables `/api/v1/geocode`.
    pub geocoder: Option<Arc<geocode::Geocoder>>,
    /// Seed file basename reported by `/api/v1/health`.
    pub seed_file: String,
    /// Rail network used for real track geometry; `None` when unavailable.
    pub rail: Option<Arc<bledi_transit_graph::rail_graph::RailGraph>>,
    /// Whether `map_roads.geojson` exists (used for the `foot_overlay` health
    /// field, mirroring Python's degraded/no-road-graph case).
    pub foot_overlay_file: bool,
    /// Pedestrian paths over the main-road overlay; `None` when unavailable.
    pub foot_overlay: Option<Arc<OverlayFootGraph>>,
    /// Full OSM road graph for live foot/car geometry; `None` when unavailable.
    pub road: Option<Arc<RoadGraph>>,
    /// Cached direct-taxi geometry fallback when the road graph is absent.
    pub taxi: Option<Arc<bledi_transit_application::taxi_geometry::TaxiGeometry>>,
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
#[utoipa::path(
    get,
    path = "/api/v1/health",
    responses((status = 200, description = "Service health", body = Object)),
)]
async fn api_health(State(state): State<AppState>) -> Response {
    // Liveness (/health) is always 200. This endpoint is the readiness view:
    // an empty graph/catalog would otherwise advertise a healthy planner.
    let ready = state.ready && state.graph.is_some() && state.catalog.is_some();
    let stations = state
        .catalog
        .as_ref()
        .map(|c| c.station_count())
        .or_else(|| state.graph.as_ref().map(|g| g.stations.len()))
        .unwrap_or(0);
    let lines = state
        .catalog
        .as_ref()
        .map(|c| c.line_count())
        .or_else(|| state.graph.as_ref().map(|g| g.lines.len()))
        .unwrap_or(0);
    let body = json!({
        "status": if ready { "ok" } else { "unavailable" },
        "version": API_VERSION,
        "service": "bledi.tn",
        "seed_file": state.seed_file,
        "stations_count": stations,
        "lines_count": lines,
        "road_graph": if state.road.is_some() { "loaded" } else { "missing" },
        "rail_graph": if state.rail.is_some() { "loaded" } else { "missing" },
        "geometry_mode": if state.road.is_some() { "live" } else { "degraded" },
        "foot_overlay": if state.road.is_some() {
            "not_needed"
        } else if state.foot_overlay_file {
            "loaded"
        } else {
            "missing"
        },
    });
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(body)).into_response()
}

/// Python `catalog.root` body.
#[utoipa::path(
    get,
    path = "/api/v1/",
    responses((status = 200, description = "API root", body = Object)),
)]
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

fn validation_error(details: Vec<Value>) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "detail": details })),
    )
        .into_response()
}

fn validation_issue(
    kind: &str,
    field: &str,
    msg: String,
    input: Value,
    ctx: Option<Value>,
) -> Value {
    let mut issue = json!({
        "type": kind,
        "loc": ["query", field],
        "msg": msg,
        "input": input,
    });
    if let Some(ctx) = ctx {
        issue["ctx"] = ctx;
    }
    issue
}

fn query_parse_error() -> Response {
    validation_error(vec![json!({
        "type": "value_error",
        "loc": ["query"],
        "msg": "Invalid query parameters",
        "input": null,
    })])
}

/// Pydantic-style query validation. FastAPI validates declared `Query`
/// constraints before the handler runs and returns a 422 `detail` list; the
/// Rust handlers apply the same schema here so the error body preserves the
/// raw query string (Pydantic reports `"input": "0"`, not the parsed `0`).
#[derive(Clone, Copy)]
enum FieldKind {
    Str,
    Float,
    Int,
}

struct Bound {
    value: f64,
    json: Value,
    display: &'static str,
}

impl Bound {
    fn int(value: i64, display: &'static str) -> Self {
        Self {
            value: value as f64,
            json: json!(value),
            display,
        }
    }

    fn float(value: f64, display: &'static str) -> Self {
        Self {
            value,
            json: json!(value),
            display,
        }
    }
}

struct FieldSpec {
    name: &'static str,
    kind: FieldKind,
    required: bool,
    min_len: Option<usize>,
    max_len: Option<usize>,
    le: Option<Bound>,
    ge: Option<Bound>,
    gt: Option<Bound>,
}

impl FieldSpec {
    fn required(name: &'static str, kind: FieldKind) -> Self {
        Self {
            name,
            kind,
            required: true,
            min_len: None,
            max_len: None,
            le: None,
            ge: None,
            gt: None,
        }
    }

    fn optional(name: &'static str, kind: FieldKind) -> Self {
        Self {
            name,
            kind,
            required: false,
            min_len: None,
            max_len: None,
            le: None,
            ge: None,
            gt: None,
        }
    }

    fn min_len(mut self, value: usize) -> Self {
        self.min_len = Some(value);
        self
    }

    fn max_len(mut self, value: usize) -> Self {
        self.max_len = Some(value);
        self
    }

    fn le(mut self, value: Bound) -> Self {
        self.le = Some(value);
        self
    }

    fn ge(mut self, value: Bound) -> Self {
        self.ge = Some(value);
        self
    }

    fn gt(mut self, value: Bound) -> Self {
        self.gt = Some(value);
        self
    }
}

/// Python integers allow underscores only between digits. Keep that rule so
/// malformed spellings such as `_1` or `1__0` still fail validation.
fn valid_int_digits(part: &str) -> bool {
    let mut previous_was_digit = false;
    for ch in part.chars() {
        if ch.is_ascii_digit() {
            previous_was_digit = true;
        } else if ch == '_' {
            if !previous_was_digit {
                return false;
            }
            previous_was_digit = false;
        } else {
            return false;
        }
    }
    previous_was_digit
}

/// Pydantic accepts integer query strings with surrounding whitespace,
/// underscores and a trailing `.0` (for example ` 1_0 ` and `2.0`), but not
/// fractions or exponent notation.
fn parse_query_int(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    let (sign, rest) = if let Some(rest) = trimmed.strip_prefix('-') {
        (-1i128, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (1i128, rest)
    } else {
        (1i128, trimmed)
    };
    let (digits, fraction) = match rest.split_once('.') {
        Some((digits, fraction)) => (digits, Some(fraction)),
        None => (rest, None),
    };
    if !valid_int_digits(digits) {
        return None;
    }
    if fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b == b'0')) {
        return None;
    }
    let value: i128 = digits.replace('_', "").parse().ok()?;
    i64::try_from(sign * value).ok()
}

fn check_bounds(spec: &FieldSpec, value: f64, input: &Value, errors: &mut Vec<Value>) {
    if let Some(bound) = &spec.le {
        if !matches!(
            value.partial_cmp(&bound.value),
            Some(Ordering::Less | Ordering::Equal)
        ) {
            errors.push(validation_issue(
                "less_than_equal",
                spec.name,
                format!("Input should be less than or equal to {}", bound.display),
                input.clone(),
                Some(json!({ "le": bound.json })),
            ));
        }
    }
    if let Some(bound) = &spec.ge {
        if !matches!(
            value.partial_cmp(&bound.value),
            Some(Ordering::Greater | Ordering::Equal)
        ) {
            errors.push(validation_issue(
                "greater_than_equal",
                spec.name,
                format!("Input should be greater than or equal to {}", bound.display),
                input.clone(),
                Some(json!({ "ge": bound.json })),
            ));
        }
    }
    if let Some(bound) = &spec.gt {
        if !matches!(value.partial_cmp(&bound.value), Some(Ordering::Greater)) {
            errors.push(validation_issue(
                "greater_than",
                spec.name,
                format!("Input should be greater than {}", bound.display),
                input.clone(),
                Some(json!({ "gt": bound.json })),
            ));
        }
    }
}

/// Validate one field and return a canonical string for deserialisation.
/// Pydantic accepts more query-number spellings than `serde_urlencoded`, so the
/// canonical value is what the typed Rust struct sees.
fn collect_field_error(
    spec: &FieldSpec,
    raw: Option<&String>,
    errors: &mut Vec<Value>,
) -> Option<String> {
    let Some(raw) = raw else {
        if spec.required {
            errors.push(validation_issue(
                "missing",
                spec.name,
                "Field required".to_owned(),
                Value::Null,
                None,
            ));
        }
        return None;
    };
    let input = json!(raw.as_str());
    match spec.kind {
        FieldKind::Str => {
            let len = raw.chars().count();
            if let Some(min) = spec.min_len {
                if len < min {
                    errors.push(validation_issue(
                        "string_too_short",
                        spec.name,
                        format!("String should have at least {min} characters"),
                        input,
                        Some(json!({ "min_length": min })),
                    ));
                    return None;
                }
            }
            if let Some(max) = spec.max_len {
                if len > max {
                    errors.push(validation_issue(
                        "string_too_long",
                        spec.name,
                        format!("String should have at most {max} characters"),
                        input,
                        Some(json!({ "max_length": max })),
                    ));
                    return None;
                }
            }
            Some(raw.clone())
        }
        FieldKind::Float => match raw.trim().parse::<f64>() {
            Ok(value) => {
                check_bounds(spec, value, &input, errors);
                Some(value.to_string())
            }
            Err(_) => {
                errors.push(validation_issue(
                    "float_parsing",
                    spec.name,
                    "Input should be a valid number, unable to parse string as a number".to_owned(),
                    input,
                    None,
                ));
                None
            }
        },
        FieldKind::Int => match parse_query_int(raw) {
            Some(value) => {
                check_bounds(spec, value as f64, &input, errors);
                Some(value.to_string())
            }
            None => {
                errors.push(validation_issue(
                    "int_parsing",
                    spec.name,
                    "Input should be a valid integer, unable to parse string as an integer"
                        .to_owned(),
                    input,
                    None,
                ));
                None
            }
        },
    }
}

/// Parse a query with the same field order and constraints as the FastAPI
/// handler. Deserialisation happens only after validation so the typed structs
/// stay simple and the error bodies retain Pydantic's raw `input` values.
fn parse_validated_query<T: DeserializeOwned>(
    raw: Option<&str>,
    spec: &[FieldSpec],
) -> Result<T, Box<Response>> {
    let mut params: BTreeMap<String, String> = match serde_urlencoded::from_str(raw.unwrap_or("")) {
        Ok(params) => params,
        Err(_) => return Err(Box::new(query_parse_error())),
    };
    let mut errors = Vec::new();
    for field in spec {
        if let Some(canonical) = collect_field_error(field, params.get(field.name), &mut errors) {
            params.insert(field.name.to_owned(), canonical);
        }
    }
    if !errors.is_empty() {
        return Err(Box::new(validation_error(errors)));
    }
    let normalized =
        serde_urlencoded::to_string(&params).map_err(|_| Box::new(query_parse_error()))?;
    serde_urlencoded::from_str(&normalized).map_err(|_| Box::new(query_parse_error()))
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

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PlanQuery {
    /// Start latitude
    start_lat: f64,
    /// Start longitude
    start_lon: f64,
    /// End latitude
    end_lat: f64,
    /// End longitude
    end_lon: f64,
    /// Comma-separated modes to allow, e.g. bus,metro,walk
    #[serde(default)]
    modes_include: Option<String>,
    /// Comma-separated modes to forbid, e.g. train,metro
    #[serde(default)]
    modes_exclude: Option<String>,
    /// fastest | cheapest | fewest_transfers
    #[serde(default = "default_objective")]
    #[param(default = "fastest")]
    objective: String,
    /// Cap on line changes
    #[serde(default)]
    #[param(minimum = 0)]
    max_transfers: Option<i64>,
    /// Cap access+egress walk (m)
    #[serde(default)]
    #[param(exclusive_minimum = 0)]
    max_walk_m: Option<f64>,
    #[serde(default = "default_itineraries")]
    #[param(minimum = 1, maximum = 8, default = 3)]
    max_itineraries: i64,
}

fn default_objective() -> String {
    "fastest".into()
}

fn default_itineraries() -> i64 {
    3
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct TransitQuery {
    /// Start latitude
    start_lat: f64,
    /// Start longitude
    start_lon: f64,
    /// End latitude
    end_lat: f64,
    /// End longitude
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

/// Runtime checks that Python performs inside the handler after FastAPI query
/// validation. Declared bounds (`max_transfers`, `max_walk_m`,
/// `max_itineraries`) are handled by `parse_validated_query` as 422s.
fn validate_plan_runtime(q: &PlanQuery) -> Result<(), String> {
    check_lat(q.start_lat)?;
    check_lon(q.start_lon)?;
    check_lat(q.end_lat)?;
    check_lon(q.end_lon)?;
    if !OBJECTIVES.contains(&q.objective.as_str()) {
        return Err(format!(
            "unknown objective '{}'; expected one of ['fastest', 'cheapest', 'fewest_transfers']",
            q.objective
        ));
    }
    Ok(())
}

#[utoipa::path(
    get,
    path = "/api/v1/route/plan",
    params(PlanQuery),
    responses(
        (status = 200, description = "Planned itineraries", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn route_plan(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let q: PlanQuery = match parse_validated_query(
        raw.as_deref(),
        &[
            FieldSpec::required("start_lat", FieldKind::Float),
            FieldSpec::required("start_lon", FieldKind::Float),
            FieldSpec::required("end_lat", FieldKind::Float),
            FieldSpec::required("end_lon", FieldKind::Float),
            FieldSpec::optional("modes_include", FieldKind::Str),
            FieldSpec::optional("modes_exclude", FieldKind::Str),
            FieldSpec::optional("objective", FieldKind::Str),
            FieldSpec::optional("max_transfers", FieldKind::Int).ge(Bound::int(0, "0")),
            FieldSpec::optional("max_walk_m", FieldKind::Float).gt(Bound::float(0.0, "0")),
            FieldSpec::optional("max_itineraries", FieldKind::Int)
                .ge(Bound::int(1, "1"))
                .le(Bound::int(8, "8")),
        ],
    ) {
        Ok(q) => q,
        Err(response) => return *response,
    };
    let Some(graph) = state.graph.as_ref() else {
        return unavailable("routing data unavailable");
    };
    if let Err(detail) = validate_plan_runtime(&q) {
        return invalid(detail);
    }
    let start = (q.start_lat, q.start_lon);
    let end = (q.end_lat, q.end_lon);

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
        &RouteRouter::with_paths(
            graph,
            state.foot_overlay.as_deref(),
            state.rail.as_deref(),
            state.road.as_deref(),
            state.taxi.as_deref(),
        ),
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

#[utoipa::path(
    get,
    path = "/api/v1/route/transit",
    params(TransitQuery),
    responses(
        (status = 200, description = "Transit itinerary", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn route_transit(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let q: TransitQuery = match parse_validated_query(
        raw.as_deref(),
        &[
            FieldSpec::required("start_lat", FieldKind::Float),
            FieldSpec::required("start_lon", FieldKind::Float),
            FieldSpec::required("end_lat", FieldKind::Float),
            FieldSpec::required("end_lon", FieldKind::Float),
        ],
    ) {
        Ok(q) => q,
        Err(response) => return *response,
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
    let plan = RouteRouter::with_paths(
        graph,
        state.foot_overlay.as_deref(),
        state.rail.as_deref(),
        state.road.as_deref(),
        state.taxi.as_deref(),
    )
    .route(&RouteRequest {
        start,
        end,
        allowed_modes: None,
        transfer_penalty_s: Some(TRANSFER_PENALTY_SEC),
        max_walk_m: None,
    });
    Json(transit_itinerary(plan.as_ref(), graph)).into_response()
}

fn catalog_error(error: CatalogError) -> Response {
    match error {
        CatalogError::NotFound(detail) => {
            (StatusCode::NOT_FOUND, Json(json!({ "detail": detail }))).into_response()
        }
        CatalogError::InvalidRequest(detail) => invalid(detail),
        CatalogError::Unavailable(detail) => unavailable(detail),
    }
}

/// 503 when the catalog itself could not be loaded at startup.
fn no_catalog() -> Response {
    unavailable("catalog data unavailable")
}

#[utoipa::path(
    get,
    path = "/api/v1/stations",
    responses((status = 200, description = "Station features", body = Object)),
)]
async fn api_stations(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    // Python validates this endpoint through `StationsResponse`, which supplies
    // the GeoJSON `type` fields the catalog itself does not carry.
    let body = catalog.stations();
    let features: Vec<Value> = body["features"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|feature| {
            json!({
                "type": "Feature",
                "geometry": feature.get("geometry").cloned().unwrap_or(Value::Null),
                "properties": feature.get("properties").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    Json(json!({
        "type": "FeatureCollection",
        "features": features,
        "metadata": body.get("metadata").cloned().unwrap_or(Value::Null),
    }))
    .into_response()
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct NetworkQuery {
    /// Comma-separated modes to include (default: all track modes)
    #[serde(default)]
    modes: Option<String>,
    /// min_lon,min_lat,max_lon,max_lat — only return segments overlapping it
    #[serde(default)]
    bbox: Option<String>,
    /// Douglas-Peucker tolerance in degrees (0 = no simplification)
    #[serde(default)]
    #[param(minimum = 0.0, maximum = 0.01, default = 0.0)]
    simplify: f64,
}

#[utoipa::path(
    get,
    path = "/api/v1/network",
    params(NetworkQuery),
    responses(
        (status = 200, description = "Track network", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn api_network(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let q: NetworkQuery = match parse_validated_query(
        raw.as_deref(),
        &[
            FieldSpec::optional("modes", FieldKind::Str),
            FieldSpec::optional("bbox", FieldKind::Str),
            FieldSpec::optional("simplify", FieldKind::Float)
                .le(Bound::float(0.01, "0.01"))
                .ge(Bound::float(0.0, "0")),
        ],
    ) {
        Ok(q) => q,
        Err(response) => return *response,
    };
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    match catalog.track(q.modes.as_deref(), q.bbox.as_deref(), q.simplify) {
        Ok(Some(body)) => Json(body).into_response(),
        Ok(None) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "error": "network geometry not built",
                "detail": "route_geometry.json is missing; run services/transit/tools/build_route_geometry.py",
                "segments": [],
            })),
        )
            .into_response(),
        Err(error) => catalog_error(error),
    }
}

async fn map_layer_response(state: &AppState, name: &'static str, kind: &'static str) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    match catalog.map_layer_view(name, kind) {
        Ok(view) => Json(view).into_response(),
        Err(error) => catalog_error(error),
    }
}

enum MapLayerSlot<'a> {
    Layer(bledi_transit_graph::map_layer::MapLayerView<'a>),
    Unavailable(String),
}

impl Serialize for MapLayerSlot<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            MapLayerSlot::Layer(view) => view.serialize(serializer),
            MapLayerSlot::Unavailable(detail) => {
                let empty: [Value; 0] = [];
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("features", &empty)?;
                map.serialize_entry("error", detail)?;
                map.end()
            }
        }
    }
}

struct MapOverlaysBody<'a> {
    rail: MapLayerSlot<'a>,
    roads: MapLayerSlot<'a>,
}

impl Serialize for MapOverlaysBody<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("rail", &self.rail)?;
        map.serialize_entry("roads", &self.roads)?;
        map.end()
    }
}

fn map_layer_slot<'a>(
    catalog: &'a Catalog,
    name: &'static str,
    kind: &'static str,
) -> Result<MapLayerSlot<'a>, CatalogError> {
    match catalog.map_layer_view(name, kind) {
        Ok(view) => Ok(MapLayerSlot::Layer(view)),
        Err(CatalogError::Unavailable(detail)) => Ok(MapLayerSlot::Unavailable(detail)),
        Err(error) => Err(error),
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/map/rail",
    responses((status = 200, description = "Rail map layer", body = Object)),
)]
async fn api_map_rail(State(state): State<AppState>) -> Response {
    map_layer_response(&state, "rail", "rail").await
}

#[utoipa::path(
    get,
    path = "/api/v1/map/roads",
    responses((status = 200, description = "Road map layer", body = Object)),
)]
async fn api_map_roads(State(state): State<AppState>) -> Response {
    map_layer_response(&state, "roads", "road").await
}

#[utoipa::path(
    get,
    path = "/api/v1/map/overlays",
    responses((status = 200, description = "Combined map layers", body = Object)),
)]
async fn api_map_overlays(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    let rail = match map_layer_slot(catalog, "rail", "rail") {
        Ok(slot) => slot,
        Err(error) => return catalog_error(error),
    };
    let roads = match map_layer_slot(catalog, "roads", "road") {
        Ok(slot) => slot,
        Err(error) => return catalog_error(error),
    };
    Json(MapOverlaysBody { rail, roads }).into_response()
}

#[utoipa::path(
    get,
    path = "/api/v1/louage/links",
    responses((status = 200, description = "Louage links", body = Object)),
)]
async fn api_louage_links(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    match catalog.louage_links() {
        Ok(body) => Json(body).into_response(),
        Err(error) => catalog_error(error),
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/cities",
    responses((status = 200, description = "City list", body = Object)),
)]
async fn api_cities(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    Json(catalog.cities()).into_response()
}

fn default_near_limit() -> i64 {
    10
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct NearQuery {
    /// Latitude
    lat: f64,
    /// Longitude
    lon: f64,
    /// Max results
    #[serde(default = "default_near_limit")]
    #[param(default = 10)]
    limit: i64,
}

#[utoipa::path(
    get,
    path = "/api/v1/stations/near",
    params(NearQuery),
    responses(
        (status = 200, description = "Nearby stations", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn api_stations_near(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let q: NearQuery = match parse_validated_query(
        raw.as_deref(),
        &[
            FieldSpec::required("lat", FieldKind::Float),
            FieldSpec::required("lon", FieldKind::Float),
            FieldSpec::optional("limit", FieldKind::Int),
        ],
    ) {
        Ok(q) => q,
        Err(response) => return *response,
    };
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    let mut body = catalog.near(q.lat, q.lon, q.limit);
    // `NearStation.dist_m` is typed `float` in the Python response model, so an
    // integral distance is serialised as `165.0`.
    if let Some(near) = body["near"].as_array_mut() {
        for item in near {
            if let Some(dist) = item.get("dist_m").and_then(Value::as_f64) {
                item["dist_m"] = json!(dist);
            }
        }
    }
    Json(body).into_response()
}

#[utoipa::path(
    get,
    path = "/api/v1/stations/{station_id}",
    params(("station_id" = String, Path, description = "Station identifier")),
    responses(
        (status = 200, description = "Station detail", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn api_station_detail(
    State(state): State<AppState>,
    axum::extract::Path(station_id): axum::extract::Path<String>,
) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    match catalog.station_detail(&station_id) {
        Ok(body) => Json(body).into_response(),
        Err(error) => catalog_error(error),
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/lines",
    responses((status = 200, description = "Line list", body = Object)),
)]
async fn api_lines(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    Json(catalog.lines()).into_response()
}

#[utoipa::path(
    get,
    path = "/api/v1/lines/{line_identifier}",
    params(("line_identifier" = String, Path, description = "Line identifier")),
    responses(
        (status = 200, description = "Line detail", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn api_line_detail(
    State(state): State<AppState>,
    axum::extract::Path(identifier): axum::extract::Path<String>,
) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    match catalog.line_detail(&identifier) {
        Ok(mut body) => {
            // Python validates `stops` through `StopInfo`, which always emits
            // all seven fields (nullable/defaulted) in model order.
            if let Some(stops) = body.get("stops").and_then(Value::as_array).cloned() {
                let normalized: Vec<Value> = stops
                    .iter()
                    .map(|stop| {
                        let field = |key: &str| stop.get(key).cloned().unwrap_or(Value::Null);
                        json!({
                            "stop_id": field("stop_id"),
                            "name": field("name"),
                            "lat": field("lat"),
                            "lon": field("lon"),
                            "order": field("order"),
                            "schedule": field("schedule"),
                            "lines": field("lines"),
                        })
                    })
                    .collect();
                body["stops"] = Value::Array(normalized);
            }
            Json(body).into_response()
        }
        Err(error) => catalog_error(error),
    }
}

fn default_search_limit() -> i64 {
    8
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SearchQuery {
    /// Free-text place or stop name
    #[param(min_length = 2)]
    q: String,
    /// Max results
    #[serde(default = "default_search_limit")]
    #[param(minimum = 1, maximum = 25, default = 8)]
    limit: i64,
    /// Bias results toward this latitude
    #[serde(default)]
    near_lat: Option<f64>,
    /// Bias results toward this longitude
    #[serde(default)]
    near_lon: Option<f64>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct GeocodeQuery {
    /// Free-text place or stop name
    #[param(min_length = 2, max_length = 200)]
    q: String,
    /// Max results
    #[serde(default = "default_geocode_limit")]
    #[param(minimum = 1, maximum = 10, default = 3)]
    limit: i64,
}

fn default_geocode_limit() -> i64 {
    3
}

#[utoipa::path(
    get,
    path = "/api/v1/search",
    params(SearchQuery),
    responses(
        (status = 200, description = "Search results", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn api_search(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let q: SearchQuery = match parse_validated_query(
        raw.as_deref(),
        &[
            FieldSpec::required("q", FieldKind::Str).min_len(2),
            FieldSpec::optional("limit", FieldKind::Int)
                .ge(Bound::int(1, "1"))
                .le(Bound::int(25, "25")),
            FieldSpec::optional("near_lat", FieldKind::Float),
            FieldSpec::optional("near_lon", FieldKind::Float),
        ],
    ) {
        Ok(q) => q,
        Err(response) => return *response,
    };
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    let near = match (q.near_lat, q.near_lon) {
        (Some(lat), Some(lon)) => Some((lat, lon)),
        _ => None,
    };
    Json(catalog.search(&q.q, q.limit as usize, near)).into_response()
}

#[utoipa::path(
    get,
    path = "/api/v1/geocode",
    params(GeocodeQuery),
    responses(
        (status = 200, description = "Geocoding result", body = Object),
        (status = 422, description = "Query validation error", body = Object),
    ),
)]
async fn api_geocode(State(state): State<AppState>, RawQuery(raw): RawQuery) -> Response {
    let q: GeocodeQuery = match parse_validated_query(
        raw.as_deref(),
        &[
            FieldSpec::required("q", FieldKind::Str)
                .min_len(2)
                .max_len(200),
            FieldSpec::optional("limit", FieldKind::Int)
                .ge(Bound::int(1, "1"))
                .le(Bound::int(10, "10")),
        ],
    ) {
        Ok(q) => q,
        Err(response) => return *response,
    };
    let needle = q.q.as_str();
    let limit = q.limit as usize;
    let Some(geocoder) = state.geocoder.as_ref() else {
        return unavailable("geocoder unavailable");
    };
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };

    let raw = geocoder.search(needle).await;
    let (source, items): (&str, Vec<Value>) = match raw {
        None => return unavailable("geocoder unavailable"),
        Some(v) if v.is_empty() => {
            let local = catalog.search(needle, limit, None);
            let arr = local
                .get("results")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            ("local", arr)
        }
        Some(v) => ("nominatim", v),
    };

    let mut results: Vec<Value> = Vec::new();
    for item in items.into_iter().take(limit) {
        let Some(lat) = parse_f64(item.get("lat")) else {
            continue;
        };
        let Some(lon) = parse_f64(item.get("lon")) else {
            continue;
        };
        let display_name = item
            .get("display_name")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let typ = item
            .get("type")
            .or_else(|| item.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        results.push(json!({
            "lon": lon,
            "lat": lat,
            "display_name": display_name,
            "type": typ,
        }));
    }
    let count = results.len();
    Json(json!({
        "query": needle,
        "results": results,
        "count": count,
        "source": source,
    }))
    .into_response()
}

fn parse_f64(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/encyclopedia",
    responses((status = 200, description = "Transport encyclopedia", body = Object)),
)]
async fn api_encyclopedia(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    Json(catalog.encyclopedia()).into_response()
}

#[utoipa::path(
    get,
    path = "/api/v1/stations/overpass-taxi-louage",
    responses((status = 200, description = "Overpass taxi/louage stations", body = Object)),
)]
async fn api_overpass_taxi_louage(State(state): State<AppState>) -> Response {
    let Some(catalog) = state.catalog.as_ref() else {
        return no_catalog();
    };
    Json(catalog.overpass_taxi_louage()).into_response()
}

/// Build the router. `concurrency` bounds in-flight requests.
pub fn router(state: AppState, concurrency: usize) -> Router {
    router_with_limiter(state, concurrency, rate_limit::RateLimiter::standard())
}

/// Build the router with an explicit limiter. Tests use a small budget so the
/// 429 branch is exercised without sending 61 requests.
pub fn router_with_limiter(
    state: AppState,
    concurrency: usize,
    limiter: rate_limit::RateLimiter,
) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/api/v1/health", get(api_health))
        .route("/api/v1/", get(api_root))
        .route("/api/v1/route/plan", get(route_plan))
        .route("/api/v1/route/transit", get(route_transit))
        .route("/api/v1/stations", get(api_stations))
        .route("/api/v1/stations/near", get(api_stations_near))
        .route(
            "/api/v1/stations/overpass-taxi-louage",
            get(api_overpass_taxi_louage),
        )
        .route("/api/v1/stations/:station_id", get(api_station_detail))
        .route("/api/v1/network", get(api_network))
        .route("/api/v1/map/rail", get(api_map_rail))
        .route("/api/v1/map/roads", get(api_map_roads))
        .route("/api/v1/map/overlays", get(api_map_overlays))
        .route("/api/v1/louage/links", get(api_louage_links))
        .route("/api/v1/cities", get(api_cities))
        .route("/api/v1/lines", get(api_lines))
        .route("/api/v1/lines/:line_identifier", get(api_line_detail))
        .route("/api/v1/search", get(api_search))
        .route("/api/v1/geocode", get(api_geocode))
        .route("/api/v1/encyclopedia", get(api_encyclopedia))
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
        // Per-IP backstop; the gateway is the first line of defence.
        .layer(axum::middleware::from_fn_with_state(
            limiter,
            rate_limit::middleware,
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
        let catalog = bledi_transit_graph::catalog_data::CatalogData::load(&data_dir())
            .ok()
            .map(|data| Arc::new(Catalog::new(data)));
        let foot_overlay_file = data_dir().join("map_roads.geojson").is_file();
        AppState {
            info: bledi_transit_application::service_info("legacy"),
            ready: true,
            graph,
            catalog,
            geocoder: None,
            seed_file: "seed_all_tunisia_routes.tagged.json".into(),
            // Fixture tests compare against NoPathGeometry recordings; the
            // geometry-enabled state is built explicitly where it is tested.
            rail: None,
            foot_overlay_file,
            foot_overlay: None,
            road: None,
            taxi: None,
        }
    }

    fn state_with_geometry() -> AppState {
        let mut state = state();
        state.rail =
            bledi_transit_graph::rail_graph::RailGraph::load(&data_dir().join("rail_graph.npz"))
                .map(Arc::new);
        if let Ok(data) = bledi_transit_graph::catalog_data::CatalogData::load(&data_dir()) {
            state.catalog = Some(Arc::new(Catalog::with_rail(data, state.rail.clone())));
        }
        state.foot_overlay = bledi_transit_graph::overlay_foot::OverlayFootGraph::load(
            &data_dir().join("map_roads.geojson"),
        )
        .map(Arc::new);
        state.taxi = bledi_transit_application::taxi_geometry::TaxiGeometry::load(
            &data_dir().join("taxi_geometry.json"),
        )
        .map(Arc::new);
        state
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

    fn assert_validation(body: &Value, details: Value) {
        assert_eq!(body, &json!({ "detail": details }));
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
    async fn geocode_unavailable_returns_503() {
        let (status, body) = get(router(state(), 16), "/api/v1/geocode?q=tunis").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["detail"], "geocoder unavailable");
    }

    #[tokio::test]
    async fn readiness_fails_when_essential_data_is_missing() {
        let app = router(
            AppState {
                ready: false,
                graph: None,
                catalog: None,
                ..state()
            },
            8,
        );

        // Liveness stays up so orchestrators can still reach the process.
        let (status, _) = get(app.clone(), "/health").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get(app.clone(), "/ready").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        let (status, body) = get(app, "/api/v1/health").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["status"], "unavailable");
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
    async fn rail_geometry_retimes_metro_rides() {
        // G01 from tests/golden_routes.json. With the rail graph attached, a
        // metro ride is retimed from the real track instead of the cached
        // straight line, so the itinerary changes and its geometry grows.
        const G01: &str = "/api/v1/route/plan?start_lat=36.8002&start_lon=10.19283&end_lat=36.883042&end_lon=10.333452&objective=fastest";
        let (_, plain) = get(router(state(), 8), G01).await;
        let (status, geometry) = get(router(state_with_geometry(), 8), G01).await;
        assert_eq!(status, StatusCode::OK);
        assert_ne!(
            plain["itineraries"][0]["duration_min"], geometry["itineraries"][0]["duration_min"],
            "rail retiming should change the itinerary"
        );
        let rail_leg = geometry["itineraries"][0]["legs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|leg| matches!(leg["mode"].as_str(), Some("metro" | "train" | "tram")))
            .expect("a rail leg in G01");
        assert!(rail_leg["geometry"].as_array().unwrap().len() > 2);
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
    async fn search_rejects_short_query_with_python_422_body() {
        let (status, body) = get(router(state(), 8), "/api/v1/search?q=t&limit=8").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "string_too_short",
                "loc": ["query", "q"],
                "msg": "String should have at least 2 characters",
                "input": "t",
                "ctx": {"min_length": 2},
            }]),
        );
    }

    #[tokio::test]
    async fn search_rejects_out_of_range_limit_with_python_422_body() {
        let (status, body) = get(router(state(), 8), "/api/v1/search?q=Tunis&limit=0").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "greater_than_equal",
                "loc": ["query", "limit"],
                "msg": "Input should be greater than or equal to 1",
                "input": "0",
                "ctx": {"ge": 1},
            }]),
        );
    }

    #[tokio::test]
    async fn geocode_rejects_out_of_range_limit_with_python_422_body() {
        let (status, body) = get(router(state(), 8), "/api/v1/geocode?q=Tunis&limit=11").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "less_than_equal",
                "loc": ["query", "limit"],
                "msg": "Input should be less than or equal to 10",
                "input": "11",
                "ctx": {"le": 10},
            }]),
        );
    }

    #[tokio::test]
    async fn network_rejects_out_of_range_simplify_with_python_422_body() {
        let (status, body) = get(router(state(), 8), "/api/v1/network?simplify=0.02").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "less_than_equal",
                "loc": ["query", "simplify"],
                "msg": "Input should be less than or equal to 0.01",
                "input": "0.02",
                "ctx": {"le": 0.01},
            }]),
        );
    }

    #[tokio::test]
    async fn missing_query_parameters_match_python_422_bodies() {
        let app = router(state(), 8);
        let (status, body) = get(app.clone(), "/api/v1/stations/near?lon=10").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "missing",
                "loc": ["query", "lat"],
                "msg": "Field required",
                "input": null,
            }]),
        );

        let (status, body) = get(app, "/api/v1/route/plan").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([
                {"type": "missing", "loc": ["query", "start_lat"], "msg": "Field required", "input": null},
                {"type": "missing", "loc": ["query", "start_lon"], "msg": "Field required", "input": null},
                {"type": "missing", "loc": ["query", "end_lat"], "msg": "Field required", "input": null},
                {"type": "missing", "loc": ["query", "end_lon"], "msg": "Field required", "input": null},
            ]),
        );
    }

    #[tokio::test]
    async fn query_type_errors_match_python_422_bodies() {
        let app = router(state(), 8);
        let (status, body) = get(app.clone(), "/api/v1/stations/near?lat=x&lon=10").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "float_parsing",
                "loc": ["query", "lat"],
                "msg": "Input should be a valid number, unable to parse string as a number",
                "input": "x",
            }]),
        );

        let (status, body) =
            get(app.clone(), "/api/v1/stations/near?lat=36.8&lon=10&limit=x").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "int_parsing",
                "loc": ["query", "limit"],
                "msg": "Input should be a valid integer, unable to parse string as an integer",
                "input": "x",
            }]),
        );

        let (status, body) = get(app, "/api/v1/network?simplify=abc").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "float_parsing",
                "loc": ["query", "simplify"],
                "msg": "Input should be a valid number, unable to parse string as a number",
                "input": "abc",
            }]),
        );
    }

    #[tokio::test]
    async fn plan_declared_bounds_match_python_422_bodies() {
        let app = router(state(), 8);
        const PLAN: &str = "start_lat=36.8&start_lon=10.1&end_lat=36.8&end_lon=10.3";
        let cases = [
            (
                format!("/api/v1/route/plan?{PLAN}&max_transfers=-1"),
                json!([{
                    "type": "greater_than_equal",
                    "loc": ["query", "max_transfers"],
                    "msg": "Input should be greater than or equal to 0",
                    "input": "-1",
                    "ctx": {"ge": 0},
                }]),
            ),
            (
                format!("/api/v1/route/plan?{PLAN}&max_walk_m=0"),
                json!([{
                    "type": "greater_than",
                    "loc": ["query", "max_walk_m"],
                    "msg": "Input should be greater than 0",
                    "input": "0",
                    "ctx": {"gt": 0.0},
                }]),
            ),
            (
                format!("/api/v1/route/plan?{PLAN}&max_itineraries=9"),
                json!([{
                    "type": "less_than_equal",
                    "loc": ["query", "max_itineraries"],
                    "msg": "Input should be less than or equal to 8",
                    "input": "9",
                    "ctx": {"le": 8},
                }]),
            ),
        ];
        for (uri, details) in cases {
            let (status, body) = get(app.clone(), &uri).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}");
            assert_validation(&body, details);
        }
    }

    #[tokio::test]
    async fn search_validates_and_echoes_the_raw_query() {
        let (status, body) = get(router(state(), 8), "/api/v1/search?q=%20Tunis&limit=1").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["query"], " Tunis");
    }

    #[tokio::test]
    async fn integer_query_strings_follow_pydantic_parsing() {
        let app = router(state(), 8);
        let (status, _) = get(app.clone(), "/api/v1/search?q=Tunis&limit=1.0").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get(app.clone(), "/api/v1/search?q=Tunis&limit=%202%20").await;
        assert_eq!(status, StatusCode::OK);
        let (status, body) = get(app.clone(), "/api/v1/search?q=Tunis&limit=1.5").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "int_parsing",
                "loc": ["query", "limit"],
                "msg": "Input should be a valid integer, unable to parse string as an integer",
                "input": "1.5",
            }]),
        );

        let (status, body) = get(app, "/api/v1/search?q=Tunis&limit=_1").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_validation(
            &body,
            json!([{
                "type": "int_parsing",
                "loc": ["query", "limit"],
                "msg": "Input should be a valid integer, unable to parse string as an integer",
                "input": "_1",
            }]),
        );
    }

    #[tokio::test]
    async fn near_limit_zero_and_negative_are_not_validation_errors() {
        let app = router(state(), 8);
        let (status, body) =
            get(app.clone(), "/api/v1/stations/near?lat=36.8&lon=10&limit=0").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["near"].as_array().unwrap().len(), 0);

        let (status, body) = get(app, "/api/v1/stations/near?lat=36.8&lon=10&limit=-1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(!body["near"].as_array().unwrap().is_empty());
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

    fn catalog_fixture(name: &str) -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../fixtures/catalog")
            .join(format!("{name}.json"));
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()))
    }

    /// The catalog fixtures record Python `Catalog` objects; FastAPI then
    /// validates them through the response models in `adapters/http/schemas.py`.
    /// This applies the same defaults/coercions to the expected body.
    fn http_fixture(name: &str) -> Value {
        let mut body = catalog_fixture(name)["body"].clone();
        match name {
            "stations" => {
                let features: Vec<Value> = body["features"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .map(|f| {
                        json!({
                            "type": "Feature",
                            "geometry": f["geometry"].clone(),
                            "properties": f["properties"].clone(),
                        })
                    })
                    .collect();
                body = json!({
                    "type": "FeatureCollection",
                    "features": features,
                    "metadata": body["metadata"].clone(),
                });
            }
            "stations_near" => {
                for item in body["near"].as_array_mut().unwrap() {
                    let dist = item["dist_m"].as_f64().unwrap();
                    item["dist_m"] = json!(dist);
                }
            }
            "line_detail" => {
                for stop in body["stops"].as_array_mut().unwrap() {
                    let field = |key: &str| stop.get(key).cloned().unwrap_or(Value::Null);
                    *stop = json!({
                        "stop_id": field("stop_id"),
                        "name": field("name"),
                        "lat": field("lat"),
                        "lon": field("lon"),
                        "order": field("order"),
                        "schedule": field("schedule"),
                        "lines": field("lines"),
                    });
                }
            }
            _ => {}
        }
        body
    }

    #[tokio::test]
    async fn catalog_endpoints_match_python_bodies() {
        let app = router(state(), 8);
        let cases = [
            ("/api/v1/stations", "stations"),
            ("/api/v1/lines", "lines"),
            ("/api/v1/lines/train_1_sncft", "line_detail"),
            (
                "/api/v1/stations/terminus_tunis_marine_bus",
                "station_detail",
            ),
            (
                "/api/v1/stations/near?lat=36.8003&lon=10.18&limit=10",
                "stations_near",
            ),
            ("/api/v1/search?q=Tunis&limit=8", "search"),
            ("/api/v1/cities", "cities"),
            ("/api/v1/louage/links", "louage_links"),
            (
                "/api/v1/stations/overpass-taxi-louage",
                "stations_overpass_taxi_louage",
            ),
            ("/api/v1/encyclopedia", "encyclopedia"),
            ("/api/v1/network", "network"),
            ("/api/v1/map/rail", "map_rail"),
        ];
        for (uri, fixture) in cases {
            let (status, body) = get(app.clone(), uri).await;
            assert_eq!(status, StatusCode::OK, "{uri}");
            assert_eq!(
                body,
                http_fixture(fixture),
                "{uri} differs from {fixture}.json"
            );
        }
    }

    #[tokio::test]
    async fn line_detail_stitches_live_rail_geometry() {
        let app = router(state_with_geometry(), 8);
        let (status, body) = get(app, "/api/v1/lines/train_1_sncft").await;
        assert_eq!(status, StatusCode::OK);
        let path =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/line_detail_train.json");
        let fixture: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            body, fixture["body"],
            "train line detail differs from Python"
        );
    }

    #[tokio::test]
    async fn catalog_not_found_errors_match_python_envelope() {
        let app = router(state(), 8);
        let (status, body) = get(app.clone(), "/api/v1/stations/no-such-stop").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["detail"], "Station 'no-such-stop' not found");
        let (status, body) = get(app, "/api/v1/lines/no-such-line").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["detail"], "Line 'no-such-line' not found");
    }

    #[tokio::test]
    async fn network_bbox_errors_and_mode_filter() {
        let app = router(state(), 8);
        let (status, body) = get(app.clone(), "/api/v1/network?bbox=1,2,3").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            body["detail"],
            "bbox must be min_lon,min_lat,max_lon,max_lat"
        );

        let (status, body) = get(app.clone(), "/api/v1/network?bbox=a,b,c,d").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["detail"], "bbox values must be numbers");

        let (status, body) = get(app, "/api/v1/network?modes=train").await;
        assert_eq!(status, StatusCode::OK);
        let segments = body["segments"].as_array().expect("segments array");
        assert!(!segments.is_empty());
        assert!(segments.iter().all(|s| s["mode"] == "train"));
        assert!(body["metadata"]["available_modes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m == "train"));
    }

    #[tokio::test]
    async fn map_overlays_carries_both_layers() {
        let app = router(state(), 8);
        let (status, body) = get(app, "/api/v1/map/overlays").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body["rail"]["metadata"]["returned"],
            catalog_fixture("map_rail")["body"]["metadata"]["returned"]
        );
        assert_eq!(
            body["roads"]["metadata"]["returned"],
            catalog_fixture("map_roads")["sample"]["count"]
        );
    }

    #[tokio::test]
    async fn catalog_503_when_unavailable() {
        let mut st = state();
        st.catalog = None;
        let app = router(st, 8);
        let (status, body) = get(app.clone(), "/api/v1/network").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["detail"], "catalog data unavailable");

        let (status, body) = get(app, "/api/v1/louage/links").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(body["detail"], "catalog data unavailable");
    }

    #[tokio::test]
    async fn rate_limit_returns_python_429_and_exempts_health() {
        // Two requests per window; health probes do not consume the budget.
        let limiter = rate_limit::RateLimiter::new(2, Duration::from_secs(60));
        let app = router_with_limiter(state(), 8, limiter);

        for path in ["/health", "/api/v1/health", "/health", "/api/v1/health"] {
            let (status, _) = get(app.clone(), path).await;
            assert_eq!(status, StatusCode::OK, "{path} should be exempt");
        }

        let (status, _) = get(app.clone(), "/api/v1/").await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = get(app.clone(), "/api/v1/lines").await;
        assert_eq!(status, StatusCode::OK);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/api/v1/cities")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(res.headers()[header::RETRY_AFTER], "60");
        let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body, json!({ "error": "rate limit exceeded" }));
    }
}
