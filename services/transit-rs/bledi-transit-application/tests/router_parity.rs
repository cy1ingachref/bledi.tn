//! R3b parity: core Dijkstra path against station-level Python fixtures.
//!
//! Historical measurement. The fixtures under `fixtures/router/` now record
//! `Router.route` output (access/egress walks, fallbacks), so this raw-search
//! comparison is no longer apples to apples and is superseded by
//! `route_parity.rs` for the strict cutover gate. It still prints how close the
//! bare search is, but only fails when explicitly opted in with
//! `BLEDI_REQUIRE_R3B_PARITY=1`.
//!
//! Compares snapped station ids and line ids for the search result, not the
//! full itinerary expansion (that arrives in R3c). Costs are compared with
//! 1e-9 tolerance only where Python's fixture exposes them.

use std::collections::HashSet;
use std::path::PathBuf;

use bledi_transit_application::router::Search;
use bledi_transit_domain::geo::haversine_m;
use bledi_transit_graph::{build_graph, JsonLoader, Loader};
use serde_json::Value;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn build() -> bledi_transit_graph::Graph {
    let data = repo().join("data");
    let loader = JsonLoader {
        seed: data.join("seed_all_tunisia_routes.tagged.json"),
        louage_seed: Some(data.join("seed_routes_destination_tunis.json")),
        overlay: None,
    };
    let (seed, louage) = loader.load().unwrap();
    build_graph(&seed, &louage, &data).unwrap()
}

fn snap(graph: &bledi_transit_graph::Graph, lat: f64, lon: f64, cap: f64) -> Vec<(usize, f64)> {
    let mut out: Vec<(usize, f64)> = graph
        .stations
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            if s.lat == 0.0 && s.lon == 0.0 {
                return None;
            }
            let d = haversine_m(lat, lon, s.lat, s.lon);
            if d <= cap {
                Some((i, d))
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

fn fixture(name: &str) -> Vec<Value> {
    let p = repo().join(format!(
        "services/transit-rs/fixtures/router/strategy_{name}.json"
    ));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v["cases"].as_array().unwrap().clone()
}

#[test]
fn core_paths_match_python_by_station_and_line() {
    let graph = build();
    let search = Search::new(&graph);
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
        let mut identical = 0usize;
        let mut diffs = 0usize;
        for (pair, case) in pairs.iter().zip(cases.iter()) {
            let a = &pair["from"];
            let b = &pair["to"];
            let starts = snap(
                &graph,
                a["lat"].as_f64().unwrap(),
                a["lon"].as_f64().unwrap(),
                3000.0,
            );
            let ends = snap(
                &graph,
                b["lat"].as_f64().unwrap(),
                b["lon"].as_f64().unwrap(),
                3000.0,
            );
            let penalty = if strategy == "fewest_transfers" {
                5400.0
            } else {
                180.0
            };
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
            let result = search.dijkstra(
                &starts,
                &ends.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                allowed.as_ref(),
                penalty,
                f64::INFINITY,
            );
            let py = &case["result"];
            let py_stations: Vec<String> = py["stations"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            let py_lines: Vec<String> = py["lines"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            match result {
                Some(r) => {
                    let rs: Vec<String> = r
                        .stations
                        .iter()
                        .map(|i| graph.stations[*i].id.clone())
                        .collect();
                    let rl: Vec<String> = r
                        .lines
                        .iter()
                        .filter_map(|s| s.map(|i| search.line_ids[i].clone()))
                        .collect();
                    if rs == py_stations && rl == py_lines {
                        identical += 1;
                    } else {
                        diffs += 1;
                    }
                }
                None => {
                    if py_stations.is_empty() && py_lines.is_empty() {
                        identical += 1;
                    } else {
                        diffs += 1;
                    }
                }
            }
        }
        eprintln!(
            "R3B_PARITY {strategy}: identical={identical} diff={diffs} of {}",
            cases.len()
        );
        if std::env::var("BLEDI_REQUIRE_R3B_PARITY").as_deref() == Ok("1") {
            assert_eq!(diffs, 0, "unaccepted Rust path differences for {strategy}");
        }
    }
}
