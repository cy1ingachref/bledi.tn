//! R3a parity: graph structure against the Python Router fixture.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bledi_transit_graph::{build_graph, JsonLoader, Loader};
use sha2::{Digest, Sha256};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn checksum(graph: &bledi_transit_graph::Graph) -> String {
    let mut ids: Vec<usize> = (0..graph.node_count()).collect();
    ids.sort_by_key(|i| graph.stations[*i].id.as_str());
    let mut lines: Vec<String> = Vec::new();
    for i in ids {
        let s = &graph.stations[i];
        let mut edges: Vec<&bledi_transit_graph::Edge> = graph.adjacency(i).iter().collect();
        edges.sort_by(|a, b| {
            (&graph.stations[a.to].id, &a.line, &a.mode).cmp(&(
                &graph.stations[b.to].id,
                &b.line,
                &b.mode,
            ))
        });
        for e in edges {
            let to = &graph.stations[e.to].id;
            lines.push(format!(
                "{}|{}|{}|{}|{:.6}|{:.6}",
                s.id, to, e.line, e.mode, e.distance_m, e.time_s
            ));
        }
    }
    let mut h = Sha256::new();
    h.update(lines.join("\n").as_bytes());
    format!("{:x}", h.finalize())
}

#[test]
fn graph_structure_matches_python() {
    let data_dir = repo().join("data");
    let loader = JsonLoader {
        seed: data_dir.join("seed_all_tunisia_routes.tagged.json"),
        louage_seed: Some(data_dir.join("seed_routes_destination_tunis.json")),
        overlay: None,
    };
    let (seed, louage) = loader.load().unwrap();
    let graph = build_graph(&seed, &louage, &data_dir).unwrap();

    let fixture_path = repo().join("services/transit-rs/fixtures/router/graph_structure.json");
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture_path).unwrap()).unwrap();

    assert_eq!(
        graph.stations.len(),
        fixture["station_count"].as_u64().unwrap() as usize,
        "station count"
    );
    let nodes_with_edges = (0..graph.node_count())
        .filter(|i| !graph.adjacency(*i).is_empty())
        .count();
    assert_eq!(
        nodes_with_edges,
        fixture["node_count"].as_u64().unwrap() as usize,
        "node count (stations with adjacency)"
    );
    assert_eq!(
        graph.edge_count(),
        fixture["edge_count"].as_u64().unwrap() as usize,
        "edge count"
    );
    let rust_sum = checksum(&graph);
    assert_eq!(
        rust_sum,
        fixture["adjacency_sha256"].as_str().unwrap(),
        "per-station adjacency checksum"
    );

    let mut by_mode = BTreeMap::new();
    for e in &graph.edges {
        *by_mode.entry(e.mode.as_str()).or_insert(0usize) += 1;
    }
    for (mode, count) in fixture["edge_count_by_mode"].as_object().unwrap() {
        assert_eq!(
            by_mode.get(mode.as_str()).copied().unwrap_or(0),
            count.as_u64().unwrap() as usize,
            "edge count for {mode}"
        );
    }
}
