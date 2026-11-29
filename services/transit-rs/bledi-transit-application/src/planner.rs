//! Planner: nine strategies, dedup, ranking and presentation, ported from
//! Python `application/routing/planner.py`. Strategy search uses the R3b core
//! Dijkstra. Full step expansion (R3c+) remains the Python sidecar's job for
//! legs that need cached geometry; presented fields are computed here.

use std::collections::HashSet;

use crate::router::{Search, SearchResult};
use bledi_transit_domain::fares::fare_for_itinerary;
use bledi_transit_domain::modes::{canonical_mode, USER_MODES};
use bledi_transit_domain::tunables::{FEWEST_TRANSFERS_PENALTY_SEC, TRANSFER_PENALTY_SEC};

pub const OBJECTIVES: [&str; 3] = ["fastest", "cheapest", "fewest_transfers"];

#[derive(Debug, Clone)]
pub struct Candidate {
    pub searched_for: String,
    pub duration_s: f64,
    pub transfers: usize,
    pub fare_dinars: f64,
    pub modes_used: Vec<String>,
    pub signature: String,
    pub estimated: bool,
}

pub fn count_transfers(lines: &[String]) -> usize {
    let mut n = 0;
    for w in lines.windows(2) {
        if w[0] != w[1] {
            n += 1;
        }
    }
    n
}

pub fn itinerary_signature(lines: &[String], stations: &[String]) -> String {
    format!("{}|{}", lines.join(","), stations.join(","))
}

/// Run the nine strategy searches and keep the distinct candidates.
pub fn candidates(
    search: &Search,
    starts: &[(usize, f64)],
    ends: &[usize],
    max_itineraries: usize,
) -> Vec<Candidate> {
    let strategies: [(&str, f64, Option<&[&str]>); 9] = [
        ("fastest", TRANSFER_PENALTY_SEC, None),
        ("fewest_transfers", FEWEST_TRANSFERS_PENALTY_SEC, None),
        ("bus_preferred", TRANSFER_PENALTY_SEC, Some(&["bus", "rfr"])),
        ("rural_preferred", TRANSFER_PENALTY_SEC, Some(&["rural"])),
        (
            "rail_preferred",
            TRANSFER_PENALTY_SEC,
            Some(&["train", "rail", "metro"]),
        ),
        ("metro_preferred", TRANSFER_PENALTY_SEC, Some(&["metro"])),
        ("train_only", TRANSFER_PENALTY_SEC, Some(&["train", "rail"])),
        (
            "louage_only",
            TRANSFER_PENALTY_SEC,
            Some(&["louage", "louaj"]),
        ),
        ("taxi_only", TRANSFER_PENALTY_SEC, Some(&["taxi"])),
    ];
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = HashSet::new();
    for (name, penalty, modes) in strategies {
        let allowed = modes.map(|ms| ms.iter().map(|s| s.to_string()).collect::<HashSet<_>>());
        let Some(result): Option<SearchResult> =
            search.dijkstra(starts, ends, allowed.as_ref(), penalty, f64::INFINITY)
        else {
            continue;
        };
        let lines: Vec<String> = result
            .lines
            .iter()
            .filter_map(|s| s.map(|i| search.line_ids[i].clone()))
            .collect();
        let stations: Vec<String> = result
            .stations
            .iter()
            .map(|i| search.graph.stations[*i].id.clone())
            .collect();
        let signature = itinerary_signature(&lines, &stations);
        if !seen.insert(signature.clone()) {
            continue;
        }
        let modes_used: Vec<String> = USER_MODES
            .iter()
            .filter(|m| lines.iter().any(|l| canonical_mode(l) == **m))
            .map(|s| s.to_string())
            .collect();
        // Fare is charged once per boarded line; walks are free.
        let legs: Vec<(String, String, f64)> = lines
            .iter()
            .map(|line| (canonical_mode(line).to_string(), line.clone(), 0.0))
            .collect();
        let fare = fare_for_itinerary(&legs);
        let transfers = count_transfers(&lines);
        out.push(Candidate {
            searched_for: name.to_string(),
            duration_s: result.cost_s,
            transfers,
            fare_dinars: fare,
            modes_used,
            signature,
            // Any line without an explicit official wait is estimated.
            estimated: result.lines.iter().any(|s| s.is_some()),
        });
        if out.len() >= max_itineraries {
            break;
        }
    }
    out
}

pub fn rank(mut candidates: Vec<Candidate>, objective: &str) -> Vec<Candidate> {
    candidates.sort_by(|a, b| match objective {
        "cheapest" => a
            .fare_dinars
            .total_cmp(&b.fare_dinars)
            .then_with(|| a.duration_s.total_cmp(&b.duration_s)),
        "fewest_transfers" => a
            .transfers
            .cmp(&b.transfers)
            .then_with(|| a.duration_s.total_cmp(&b.duration_s)),
        _ => a
            .duration_s
            .total_cmp(&b.duration_s)
            .then_with(|| a.transfers.cmp(&b.transfers)),
    });
    candidates
}

pub struct Presented {
    pub id: String,
    pub duration_min: f64,
    pub transfers: usize,
    pub fare_estimate_dinars: f64,
    pub estimated: bool,
    pub searched_for: String,
    pub modes_used: Vec<String>,
}

pub fn present(c: &Candidate, n: usize) -> Presented {
    Presented {
        id: format!("opt_{n}"),
        duration_min: (c.duration_s / 60.0 * 10.0).round() / 10.0,
        transfers: c.transfers,
        fare_estimate_dinars: c.fare_dinars,
        estimated: c.estimated,
        searched_for: c.searched_for.clone(),
        modes_used: c.modes_used.clone(),
    }
}

/// Plan over the four objectives, dedup by signature and rank per objective.
pub fn plan(
    search: &Search,
    starts: &[(usize, f64)],
    ends: &[usize],
    objective: &str,
    max_itineraries: usize,
) -> Vec<Presented> {
    let cs = rank(
        candidates(search, starts, ends, max_itineraries * 3),
        objective,
    );
    let mut seen = HashSet::new();
    cs.into_iter()
        .filter(|c| seen.insert(c.signature.clone()))
        .take(max_itineraries)
        .enumerate()
        .map(|(i, c)| present(&c, i + 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objectives_and_transfer_count() {
        assert_eq!(OBJECTIVES.len(), 3);
        assert_eq!(count_transfers(&["a".into(), "a".into(), "b".into()]), 1);
    }

    #[test]
    fn ranking_orders_by_objective() {
        let mk = |d: f64, f: f64, t: usize| Candidate {
            searched_for: "x".into(),
            duration_s: d,
            transfers: t,
            fare_dinars: f,
            modes_used: vec![],
            signature: format!("{d}"),
            estimated: true,
        };
        let ranked = rank(vec![mk(100.0, 1.0, 2), mk(50.0, 2.0, 1)], "cheapest");
        assert_eq!(ranked[0].fare_dinars, 1.0);
        let ranked = rank(vec![mk(100.0, 1.0, 2), mk(50.0, 2.0, 1)], "fastest");
        assert_eq!(ranked[0].duration_s, 50.0);
        let ranked = rank(
            vec![mk(100.0, 1.0, 2), mk(50.0, 2.0, 1)],
            "fewest_transfers",
        );
        assert_eq!(ranked[0].transfers, 1);
    }
}
