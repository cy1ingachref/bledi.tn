//! JSON presentation shared by the HTTP layer and tests.
//!
//! Mirrors Python `planner._present` / step dictionaries and
//! `_geometry_report`. Step labels are produced by the route layer exactly as
//! Python builds them, and a long step with no polyline is reported as a gap
//! (`geometry_complete: false`) instead of a fabricated straight line.

use serde_json::{json, Map, Value};

use crate::planner::Presented;
use crate::route::RouteStep;
use bledi_transit_domain::fares::{fare_params, round_dec};
use bledi_transit_domain::modes::USER_MODES;
use bledi_transit_domain::tunables::GEOMETRY_REQUIRED_M;

/// Full `/api/v1/route/plan` envelope.
pub fn plan_response(query: Value, itineraries: &[Presented], message: Option<&str>) -> Value {
    let items: Vec<Value> = itineraries.iter().map(itinerary_json).collect();
    json!({
        "query": query,
        "itineraries": items,
        "available_modes": USER_MODES,
        "message": message,
    })
}

fn itinerary_json(p: &Presented) -> Value {
    let steps: Vec<Value> = p.steps.iter().map(step_json).collect();
    // Python `_walk_candidate` hardcodes `geometry_complete: false` with an
    // empty gap list; every searched candidate uses `_geometry_report`.
    let (geometry_complete, gaps) = if p.searched_for == "walk" {
        (false, Vec::new())
    } else {
        let gaps: Vec<Value> = p.steps.iter().filter_map(gap_json).collect();
        (gaps.is_empty(), gaps)
    };
    json!({
        "id": p.id,
        "label": p.label,
        "rank_reason": p.rank_reason,
        "mode": p.mode,
        "duration_min": p.duration_min,
        "duration_s": p.duration_s,
        "transfers": p.transfers,
        "fare_estimate_dinars": p.fare_estimate_dinars,
        "estimated": p.estimated,
        "modes_used": p.modes_used,
        "legs": steps,
        "steps": steps.clone(),
        "geometry_complete": geometry_complete,
        "gaps": gaps,
        "searched_for": p.searched_for,
    })
}

/// `{ "lat": .., "lon": .. }` as Python steps carry it.
pub fn latlon(p: (f64, f64)) -> Value {
    json!({ "lat": p.0, "lon": p.1 })
}

/// `[[lat, lon], ..]` for the map renderer.
pub fn polyline(pts: &[[f64; 2]]) -> Value {
    Value::Array(pts.iter().map(|p| json!([p[0], p[1]])).collect::<Vec<_>>())
}

/// One step exactly in the Python step-dictionary shape (optional keys omitted
/// when Python omits them).
pub fn step_json(s: &RouteStep) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!(s.kind));
    // Python omits `mode` on egress gap taxis but includes it on direct taxis.
    let include_mode = s.kind != "taxi" || s.from_name.is_none();
    if include_mode {
        if let Some(mode) = &s.mode {
            m.insert("mode".into(), json!(mode));
        }
    }
    if s.kind == "ride" {
        m.insert("line".into(), json!(s.line));
    }
    m.insert("from".into(), latlon(s.from));
    m.insert("to".into(), latlon(s.to));
    if let Some(name) = &s.from_name {
        m.insert("from_name".into(), json!(name));
    }
    if let Some(name) = &s.to_name {
        m.insert("to_name".into(), json!(name));
    }
    if let Some(id) = &s.from_id {
        m.insert("from_id".into(), json!(id));
    }
    if let Some(id) = &s.to_id {
        m.insert("to_id".into(), json!(id));
    }
    m.insert(
        "distance_m".into(),
        json!(round_dec(s.distance_m, 0) as i64),
    );
    m.insert("duration_min".into(), json!(s.duration_min));
    if s.kind == "ride" {
        m.insert("wait_min".into(), json!(s.wait_min));
    }
    m.insert("time_seconds".into(), json!(s.time_s));
    // Python includes a polyline for rides and taxi legs, and for every walk
    // that has one; the direct-walk candidate carries no geometry key at all.
    let geometry_present = match s.kind {
        "ride" | "taxi" => true,
        _ => !s.geometry.is_empty(),
    };
    if geometry_present {
        m.insert("geometry".into(), polyline(&s.geometry));
    }
    if let Some(straight) = s.straight_m {
        m.insert("straight_m".into(), json!(round_dec(straight, 0) as i64));
    }
    if s.kind == "ride" {
        m.insert(
            "needs_geometry".into(),
            json!(s.geometry.is_empty() && s.straight_m.unwrap_or(0.0) >= GEOMETRY_REQUIRED_M),
        );
    }
    if s.kind == "taxi" {
        if s.from_name.is_some() {
            // Egress gap taxi: Python marks it and rounds to one decimal.
            m.insert(
                "distance_km".into(),
                json!(round_dec(s.distance_m / 1000.0, 1)),
            );
            m.insert("note".into(), json!("no_stop_near_destination"));
        } else {
            // Direct taxi: Python emits explicit null ids and the step fare.
            let (base, per_km) = fare_params("taxi");
            let fare = base + per_km * s.distance_m.max(0.0) / 1000.0;
            m.insert("from_id".into(), Value::Null);
            m.insert("to_id".into(), Value::Null);
            m.insert(
                "distance_km".into(),
                json!(round_dec(s.distance_m / 1000.0, 2)),
            );
            m.insert("fare_dinars".into(), json!(round_dec(fare, 2)));
        }
    }
    m.insert("label".into(), json!(s.label));
    Value::Object(m)
}

fn gap_json(s: &RouteStep) -> Option<Value> {
    if !s.geometry.is_empty() || s.distance_m < GEOMETRY_REQUIRED_M {
        return None;
    }
    let mut m = Map::new();
    m.insert("type".into(), json!(s.kind));
    m.insert("mode".into(), json!(s.mode));
    m.insert("line".into(), json!(s.line));
    m.insert("from".into(), latlon(s.from));
    m.insert("to".into(), latlon(s.to));
    m.insert(
        "distance_m".into(),
        json!(round_dec(s.distance_m, 0) as i64),
    );
    m.insert(
        "straight_m".into(),
        json!(s.straight_m.map(|v| round_dec(v, 0) as i64)),
    );
    m.insert("reason".into(), json!("no_cached_geometry"));
    Some(Value::Object(m))
}
