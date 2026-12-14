//! The `/route/transit` envelope, ported from Python
//! `application/routing/transit.py`.
//!
//! One `Router.route` result becomes the `best_fastest` / `legs` shape the
//! clients draw. Legs are merged per movement: consecutive rides on the same
//! mode and line join, but a sub-step with no polyline breaks the merge and is
//! flagged instead of stitched across open country.

use serde_json::{json, Map, Value};

use crate::route::{RouteMode, RoutePlan};
use bledi_transit_domain::fares::round_dec;
use bledi_transit_domain::geo::haversine_m;
use bledi_transit_domain::tunables::GEOMETRY_REQUIRED_M;
use bledi_transit_graph::Graph;

const MODE_COLORS: [(&str, &str); 6] = [
    ("metro", "#339af0"),
    ("train", "#845ef7"),
    ("rfr", "#ff922b"),
    ("bus", "#e03131"),
    ("louaj", "#D7261E"),
    ("taxi", "#F4B400"),
];

fn mode_color(mode: Option<&str>) -> &'static str {
    let mode = mode.unwrap_or("");
    MODE_COLORS
        .iter()
        .find(|(k, _)| *k == mode)
        .map(|(_, v)| *v)
        .unwrap_or("#8b949e")
}

fn round_int(x: f64) -> i64 {
    round_dec(x, 0) as i64
}

fn round1(x: f64) -> f64 {
    round_dec(x, 1)
}

/// `router_to_option`, then the envelope. `None` is Python's `No route found`.
pub fn transit_itinerary(plan: Option<&RoutePlan>, graph: &Graph) -> Value {
    let Some(plan) = plan else {
        return json!({ "error": "No route found", "source": "local-router" });
    };
    let option = router_to_option(plan, graph);
    if option
        .get("steps")
        .and_then(Value::as_array)
        .is_none_or(|s| s.is_empty())
    {
        return json!({ "error": "No transit route found", "source": "local-router" });
    }
    let legs = steps_to_legs(option.get("steps").and_then(Value::as_array).unwrap());
    json!({
        "best_fastest": option,
        "best_less_walk": null,
        "alternatives": [],
        "legs": legs,
        "source": "local-router",
    })
}

/// A `Router.route` result in the `best_fastest` option shape.
fn router_to_option(plan: &RoutePlan, graph: &Graph) -> Value {
    let duration = round1(plan.duration_min * 60.0);
    if plan.mode == RouteMode::Walk {
        let steps: Vec<Value> = plan
            .steps
            .iter()
            .map(|s| {
                json!({
                    "type": "walk",
                    "start": [s.from.0, s.from.1],
                    "end": [s.to.0, s.to.1],
                    "color": "#8E8E93",
                    "stop_name": s.label,
                    "to_name": s.to_name,
                    "from_name": s.from_name,
                    "geometry": [],
                    "has_geometry": false,
                    "mode": "walk",
                    "line": null,
                })
            })
            .collect();
        return json!({
            "duration": duration,
            "duration_min": plan.duration_min,
            "transfers": 0,
            "has_walk_transfer": true,
            "steps": steps,
        });
    }

    let steps_raw = &plan.steps;
    let has_walk_transfer = steps_raw
        .len()
        .checked_sub(2)
        .map(|n| steps_raw.iter().skip(1).take(n))
        .is_some_and(|mut mid| mid.any(|s| s.kind == "walk"));

    let mut steps_out: Vec<Value> = Vec::new();
    let mut transfer_count = 0usize;
    let mut prev_mode: Option<String> = None;
    let mut after_transfer = false;

    for s in steps_raw {
        let t = s.kind;
        let st_mode = if t == "ride" {
            s.mode.clone().unwrap_or_else(|| "bus".to_string())
        } else {
            t.to_string()
        };
        if t == "transfer" {
            transfer_count += 1;
            after_transfer = true;
        } else if t == "ride"
            && prev_mode.is_some()
            && prev_mode.as_deref() != Some(st_mode.as_str())
        {
            if !after_transfer {
                transfer_count += 1;
            }
            after_transfer = false;
        }
        if t != "transfer" {
            after_transfer = false;
        }

        let needs_geometry = t == "ride"
            && s.geometry.is_empty()
            && s.straight_m.unwrap_or(0.0) >= GEOMETRY_REQUIRED_M;
        let mut geom: Vec<[f64; 2]> = s.geometry.clone();
        if geom.is_empty() && t == "ride" && !needs_geometry {
            // Missing live geometry: fall back to the cached segment geometry so
            // long intercity legs still draw something.
            geom = graph.segment_geometry(s.from_id.as_deref(), s.to_id.as_deref());
        }

        let stop_name = s
            .to_name
            .as_deref()
            .filter(|n| !n.is_empty())
            .or_else(|| (!s.label.is_empty()).then_some(s.label.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        let line = if t == "ride" {
            Value::String(s.line.clone().unwrap_or_default())
        } else {
            Value::Null
        };
        let mut m = Map::new();
        m.insert("type".into(), json!(t));
        m.insert("start".into(), json!([s.from.0, s.from.1]));
        m.insert("end".into(), json!([s.to.0, s.to.1]));
        m.insert(
            "color".into(),
            json!(if t == "ride" {
                mode_color(Some(&st_mode))
            } else {
                mode_color(Some("walk"))
            }),
        );
        m.insert("stop_name".into(), json!(stop_name));
        m.insert("to_name".into(), json!(s.to_name));
        m.insert("from_name".into(), json!(s.from_name));
        m.insert("mode".into(), json!(st_mode));
        m.insert("line".into(), line);
        m.insert("geometry".into(), polyline(&geom));
        m.insert("has_geometry".into(), json!(geom.len() >= 2));
        m.insert("distance_m".into(), json!(round_int(s.distance_m)));
        m.insert("time_seconds".into(), json!(s.time_s));
        m.insert("from_id".into(), json!(s.from_id));
        m.insert("to_id".into(), json!(s.to_id));
        m.insert("straight_m".into(), json!(s.straight_m.map(round_int)));
        m.insert("needs_geometry".into(), json!(needs_geometry));
        steps_out.push(Value::Object(m));

        if t == "ride" {
            prev_mode = Some(st_mode);
        }
    }

    json!({
        "duration": duration,
        "duration_min": plan.duration_min,
        "transfers": transfer_count,
        "has_walk_transfer": has_walk_transfer,
        "steps": steps_out,
        "fare_dinars": plan.fare_dinars,
    })
}

fn polyline(pts: &[[f64; 2]]) -> Value {
    Value::Array(pts.iter().map(|p| json!([p[0], p[1]])).collect())
}

fn step_point(step: &Value, key: &str) -> Option<(f64, f64)> {
    let arr = step.get(key)?.as_array()?;
    Some((arr.first()?.as_f64()?, arr.get(1)?.as_f64()?))
}

/// `_leg_from_step`: one leg from one step, with explicit geometry flags.
fn leg_from_step(step: &Value, gap_breaks: bool) -> Value {
    let geom = step
        .get("geometry")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let frm = step_point(step, "start");
    let to = step_point(step, "end");
    let gap_m = if geom.len() < 2 {
        match (frm, to) {
            (Some(a), Some(b)) => Some(round_int(haversine_m(a.0, a.1, b.0, b.1))),
            _ => None,
        }
    } else {
        None
    };
    let stop_name = step
        .get("to_name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
        .or_else(|| {
            step.get("label")
                .and_then(Value::as_str)
                .filter(|l| !l.is_empty())
        })
        .unwrap_or("")
        .trim()
        .to_string();
    let kind = step.get("type").and_then(Value::as_str).unwrap_or("");
    let mode = step
        .get("mode")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| Some(if kind == "walk" { "walk" } else { kind }.to_string()));
    let color_mode = if kind == "ride" {
        step.get("mode").and_then(Value::as_str)
    } else {
        Some("walk")
    };
    let start = frm.unwrap_or((0.0, 0.0));
    let end = to.unwrap_or((0.0, 0.0));
    json!({
        "mode": mode,
        "type": step.get("type").cloned().unwrap_or(Value::Null),
        "line": step.get("line").cloned().unwrap_or(Value::Null),
        "from": step.get("start").cloned().unwrap_or(Value::Null),
        "to": step.get("end").cloned().unwrap_or(Value::Null),
        "from_name": step.get("from_name").cloned().unwrap_or(Value::Null),
        "to_name": step.get("to_name").cloned().unwrap_or(Value::Null),
        "from_id": step.get("from_id").cloned().unwrap_or(Value::Null),
        "to_id": step.get("to_id").cloned().unwrap_or(Value::Null),
        "geometry": Value::Array(geom.clone()),
        "has_geometry": geom.len() >= 2,
        "geometry_missing": geom.len() < 2,
        "needs_geometry": step.get("needs_geometry").and_then(Value::as_bool).unwrap_or(false)
            && geom.len() < 2,
        "geometry_gap_m": gap_m,
        "breaks_continuity": gap_breaks,
        "distance_m": step.get("distance_m").cloned().unwrap_or(Value::Null),
        "straight_m": step.get("straight_m").cloned().unwrap_or(Value::Null),
        "time_seconds": step.get("time_seconds").cloned().unwrap_or(Value::Null),
        "duration": step.get("time_seconds").cloned().unwrap_or(Value::Null),
        "start": [start.0, start.1],
        "end": [end.0, end.1],
        "stop_name": stop_name,
        "color": mode_color(color_mode),
    })
}

/// `steps_to_legs`: one leg per movement, consecutive rides on one line merged.
fn steps_to_legs(steps: &[Value]) -> Value {
    let mut legs: Vec<Value> = Vec::new();
    for s in steps {
        let kind = s.get("type").and_then(Value::as_str).unwrap_or("");
        let mode = s
            .get("mode")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                if kind == "walk" {
                    "walk".to_string()
                } else {
                    kind.to_string()
                }
            });
        let line = s.get("line").and_then(Value::as_str);
        let geom = s
            .get("geometry")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mergeable = kind == "ride"
            && legs
                .last()
                .map(|p| {
                    p.get("type").and_then(Value::as_str) == Some("ride")
                        && p.get("mode").and_then(Value::as_str) == Some(mode.as_str())
                        && p.get("line").and_then(Value::as_str) == line
                })
                .unwrap_or(false);
        let prev_has_hole = mergeable
            && legs
                .last()
                .and_then(|p| p.get("needs_geometry"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let current_has_hole = mergeable
            && s.get("needs_geometry")
                .and_then(Value::as_bool)
                .unwrap_or(false);

        if mergeable && (prev_has_hole || current_has_hole || geom.is_empty()) {
            legs.push(leg_from_step(s, prev_has_hole));
            continue;
        }
        if mergeable {
            let idx = legs.len() - 1;
            let from_pt = step_point(&legs[idx], "from");
            let obj = legs[idx].as_object_mut().expect("legs are objects");
            if let Some(Value::Array(existing)) = obj.get_mut("geometry") {
                existing.extend(geom.iter().cloned());
            }
            if let Some(to_id) = s.get("to_id").filter(|v| !v.is_null()) {
                obj.insert("to_id".into(), to_id.clone());
            }
            obj.insert("to".into(), s.get("end").cloned().unwrap_or(Value::Null));
            obj.insert(
                "to_name".into(),
                s.get("to_name").cloned().unwrap_or(Value::Null),
            );
            let has_geometry = obj
                .get("geometry")
                .and_then(Value::as_array)
                .is_some_and(|g| g.len() >= 2);
            obj.insert("has_geometry".into(), json!(has_geometry));
            obj.insert("geometry_missing".into(), json!(!has_geometry));
            obj.insert("needs_geometry".into(), json!(false));
            let gap = if has_geometry {
                None
            } else {
                match (
                    from_pt,
                    obj.get("to")
                        .and_then(Value::as_array)
                        .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))),
                ) {
                    (Some(a), Some(b)) => Some(round_int(haversine_m(a.0, a.1, b.0, b.1))),
                    _ => None,
                }
            };
            obj.insert(
                "geometry_gap_m".into(),
                gap.map_or(Value::Null, |g| json!(g)),
            );
            let distance = obj.get("distance_m").and_then(Value::as_f64).unwrap_or(0.0)
                + s.get("distance_m").and_then(Value::as_f64).unwrap_or(0.0);
            obj.insert("distance_m".into(), json!(round_int(distance)));
            let time = obj
                .get("time_seconds")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                + s.get("time_seconds").and_then(Value::as_f64).unwrap_or(0.0);
            obj.insert("time_seconds".into(), json!(round1(time)));
            continue;
        }
        legs.push(leg_from_step(s, false));
    }
    Value::Array(legs)
}
