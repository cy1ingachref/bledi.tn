//! Route-level parity: Rust `Router::route` against Python `Router.route`
//! fixtures.
//!
//! The R3b test (`router_parity.rs`) compares the bare Dijkstra path. This
//! test compares the whole route: mode, ride stations/lines and the ride legs
//! recorded by `scripts/gen_router_fixtures.py`. Those fixtures were produced
//! with `NoPathGeometry`, so geometry-only timing differences must not appear.
//!
//! Records counts by default; `BLEDI_REQUIRE_PARITY=1` asserts zero structural
//! differences, exactly like the other parity tests.

use std::collections::HashSet;
use std::path::PathBuf;

use bledi_transit_application::route::{RouteRequest, Router};
use bledi_transit_graph::{build_graph, Graph, JsonLoader, Loader};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn build() -> Graph {
    let data = repo().join("data");
    let loader = JsonLoader {
        seed: data.join("seed_all_tunisia_routes.tagged.json"),
        louage_seed: Some(data.join("seed_routes_destination_tunis.json")),
        overlay: None,
    };
    let (seed, louage) = loader.load().unwrap();
    build_graph(&seed, &louage, &data).unwrap()
}

fn fixture(name: &str) -> Vec<Value> {
    let p = repo().join(format!(
        "services/transit-rs/fixtures/router/strategy_{name}.json"
    ));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v["cases"].as_array().unwrap().clone()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn leg_shape(leg: &Value) -> Vec<String> {
    ["mode", "line", "from", "to"]
        .iter()
        .map(|k| leg[*k].as_str().unwrap_or("").to_string())
        .collect()
}

fn close(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn route_matches_python_fixtures() {
    let graph = build();
    let router = Router::new(&graph);
    let golden: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("tests/golden_routes.json")).unwrap(),
    )
    .unwrap();
    let pairs = golden["pairs"].as_array().unwrap();

    for strategy in [
        "fastest",
        "fewest_transfers",
        "bus_preferred",
        "rail_preferred",
        "metro_preferred",
        "train_only",
        "louage_only",
        "taxi_only",
        "walk_only",
    ] {
        let cases = fixture(strategy);
        assert_eq!(cases.len(), pairs.len(), "fixture coverage: {strategy}");
        let mut structural = 0usize;
        let mut leg_shape_diff = 0usize;
        let mut duration_diff = 0usize;
        let mut fare_diff = 0usize;
        let mut leg_numeric_diff = 0usize;
        let mut leg_count = 0usize;

        for (pair, case) in pairs.iter().zip(cases.iter()) {
            let a = &pair["from"];
            let b = &pair["to"];
            let allowed: Option<HashSet<String>> = match strategy {
                "bus_preferred" => Some(["bus", "rfr"].iter().map(|s| s.to_string()).collect()),
                "rail_preferred" => Some(
                    ["train", "rail", "metro"]
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                ),
                "metro_preferred" => Some(["metro".to_string()].into_iter().collect()),
                "train_only" => Some(["train", "rail"].iter().map(|s| s.to_string()).collect()),
                "louage_only" => Some(["louage", "louaj"].iter().map(|s| s.to_string()).collect()),
                "taxi_only" => Some(["taxi".to_string()].into_iter().collect()),
                "walk_only" => Some(["walk".to_string()].into_iter().collect()),
                _ => None,
            };
            let penalty = if strategy == "fewest_transfers" {
                5400.0
            } else {
                180.0
            };
            let req = RouteRequest {
                start: (a["lat"].as_f64().unwrap(), a["lon"].as_f64().unwrap()),
                end: (b["lat"].as_f64().unwrap(), b["lon"].as_f64().unwrap()),
                allowed_modes: allowed.as_ref(),
                transfer_penalty_s: Some(penalty),
                max_walk_m: None,
            };
            let plan = router.route(&req);
            let py = &case["result"];

            let py_mode = py["mode"].as_str().unwrap_or("none");
            let mode_ok = match plan.as_ref() {
                None => py_mode == "none" || py["mode"].is_null(),
                Some(p) => p.mode.as_str() == py_mode,
            };
            let rust_stations = plan
                .as_ref()
                .map(|p| p.stations.clone())
                .unwrap_or_default();
            let rust_lines = plan.as_ref().map(|p| p.lines.clone()).unwrap_or_default();
            let py_stations = strings(&py["stations"]);
            let py_lines = strings(&py["lines"]);
            if mode_ok && rust_stations == py_stations && rust_lines == py_lines {
                structural += 1;
            } else {
                eprintln!(
                    "ROUTE_DIFF {strategy} {}: mode rust={:?} py={py_mode}; stations rust={:?} py={:?}; lines rust={:?} py={:?}",
                    case["id"].as_str().unwrap_or("?"),
                    plan.as_ref().map(|p| p.mode),
                    rust_stations,
                    py_stations,
                    rust_lines,
                    py_lines
                );
            }

            let py_legs = py["legs"].as_array().cloned().unwrap_or_default();
            let rust_legs = plan.as_ref().map(|p| p.legs.clone()).unwrap_or_default();
            let shapes_equal = rust_legs.len() == py_legs.len()
                && rust_legs.iter().zip(py_legs.iter()).all(|(r, p)| {
                    let shape = leg_shape(p);
                    r.mode == shape[0]
                        && r.line == shape[1]
                        && r.from == shape[2]
                        && r.to == shape[3]
                });
            if !shapes_equal {
                leg_shape_diff += 1;
            }

            if let Some(p) = plan.as_ref() {
                let py_dur = py["duration_min"].as_f64().unwrap_or(0.0);
                if !close(p.duration_min, py_dur, 1e-9) {
                    duration_diff += 1;
                }
                let py_fare = py["fare_dinars"].as_f64();
                match (p.fare_dinars, py_fare) {
                    (None, None) => {}
                    (Some(x), Some(y)) if close(x, y, 1e-9) => {}
                    _ => fare_diff += 1,
                }
            } else if py["duration_min"].as_f64().unwrap_or(0.0) != 0.0 {
                duration_diff += 1;
            }

            for (r, p) in rust_legs.iter().zip(py_legs.iter()) {
                leg_count += 1;
                let ok = close(r.distance_m, p["distance_m"].as_f64().unwrap_or(0.0), 1e-9)
                    && close(r.time_s, p["time_s"].as_f64().unwrap_or(0.0), 1e-9)
                    && close(r.wait_s, p["wait_s"].as_f64().unwrap_or(0.0), 1e-9);
                if !ok {
                    leg_numeric_diff += 1;
                }
            }
        }

        eprintln!(
            "ROUTE_PARITY {strategy}: structural={structural} diff={} of {}; \
             leg_shapes_diff={leg_shape_diff}; duration_diff={duration_diff}; \
             fare_diff={fare_diff}; leg_numeric_diff={leg_numeric_diff}/{leg_count}",
            cases.len() - structural,
            cases.len()
        );
        if std::env::var("BLEDI_REQUIRE_PARITY").as_deref() == Ok("1") {
            assert_eq!(
                structural,
                cases.len(),
                "unaccepted Rust route differences for {strategy}"
            );
        }
    }
}
