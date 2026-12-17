//! Planner: nine strategies, dedup, ranking and presentation, ported from
//! Python `application/routing/planner.py`. Strategy search uses the R3b core
//! Dijkstra. Full step expansion (R3c+) remains the Python sidecar's job for
//! legs that need cached geometry; presented fields are computed here.

use std::collections::HashSet;

use rayon::prelude::*;

use crate::route::{RideLeg, RouteMode, RoutePlan, RouteRequest, RouteStep, Router};
use crate::router::{Search, SearchResult};
use bledi_transit_domain::fares::{fare_for_itinerary, round_dec};
use bledi_transit_domain::geo::haversine_m;
use bledi_transit_domain::modes::{canonical_mode, label_fr, USER_MODES};
use bledi_transit_domain::tunables::{
    FEWEST_TRANSFERS_PENALTY_SEC, MAX_DIRECT_WALK_M, MAX_PURE_WALK_MIN, TRANSFER_PENALTY_SEC,
    WALK_SPEED_MS,
};

pub const OBJECTIVES: [&str; 3] = ["fastest", "cheapest", "fewest_transfers"];

/// A journey that walks more than this is not useful when a sane alternative
/// exists (Python `planner.MAX_EXCESSIVE_WALK_*`).
const MAX_EXCESSIVE_WALK_M: f64 = 5000.0;
const MAX_EXCESSIVE_WALK_MIN: f64 = 45.0;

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
    pub label: String,
    pub rank_reason: String,
    pub mode: Option<String>,
    pub duration_min: f64,
    pub duration_s: f64,
    pub transfers: usize,
    pub fare_estimate_dinars: f64,
    pub estimated: bool,
    pub searched_for: String,
    pub modes_used: Vec<String>,
    pub lines: Vec<String>,
    pub legs: Vec<RideLeg>,
    pub steps: Vec<RouteStep>,
}

pub fn present(c: &Candidate, n: usize) -> Presented {
    Presented {
        id: format!("opt_{n}"),
        label: String::new(),
        rank_reason: String::new(),
        mode: None,
        duration_min: round_dec(c.duration_s / 60.0, 1),
        duration_s: c.duration_s,
        transfers: c.transfers,
        fare_estimate_dinars: c.fare_dinars,
        estimated: c.estimated,
        searched_for: c.searched_for.clone(),
        modes_used: c.modes_used.clone(),
        lines: Vec::new(),
        legs: Vec::new(),
        steps: Vec::new(),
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

/// Options for the route-based planner: one `Router.route` per strategy, as in
/// Python `planner.plan`.
#[derive(Debug, Clone, Copy)]
pub struct PlanRequest<'a> {
    pub start: (f64, f64),
    pub end: (f64, f64),
    /// Raw edge modes from `resolve_allowed_modes`; `None` = unrestricted.
    pub allowed_modes: Option<&'a HashSet<String>>,
    pub objective: &'a str,
    pub max_transfers: Option<usize>,
    pub max_walk_m: Option<f64>,
    pub max_itineraries: usize,
}

struct RouteCandidate {
    searched_for: String,
    plan: RoutePlan,
    signature: String,
    duration_s: f64,
    transfers: usize,
    fare_estimate: f64,
    modes_used: Vec<String>,
    walk_m: f64,
    walk_min: f64,
}

/// Port of Python `planner.plan` on top of the route layer. Returns the
/// presented itineraries (the API envelope is added by the HTTP layer).
pub fn plan_routes(router: &Router, req: &PlanRequest<'_>) -> Vec<Presented> {
    assert!(
        OBJECTIVES.contains(&req.objective),
        "unknown objective {:?}",
        req.objective
    );
    let max_itineraries = req.max_itineraries.clamp(1, 8);
    let direct_m = haversine_m(req.start.0, req.start.1, req.end.0, req.end.1);

    // Walking only: no strategy can match the filter, so the direct walk is
    // the answer, under the same 1 km product cap.
    if req
        .allowed_modes
        .is_some_and(|a| !a.iter().any(|m| m != "walk"))
    {
        if direct_m > MAX_DIRECT_WALK_M {
            return Vec::new();
        }
        let c = walk_candidate(req.start, req.end);
        return vec![present_route(&c, 1, req.objective)];
    }

    let user = req.allowed_modes.cloned();
    let mut strategies: Vec<(&str, f64, Option<HashSet<String>>)> = vec![
        ("fastest", TRANSFER_PENALTY_SEC, user.clone()),
        (
            "fewest_transfers",
            FEWEST_TRANSFERS_PENALTY_SEC,
            user.clone(),
        ),
    ];
    let subsets: [(&str, &[&str]); 6] = [
        ("bus_preferred", &["bus", "rfr", "tram"]),
        ("rural_preferred", &["rural"]),
        ("rail_preferred", &["train", "rail", "metro"]),
        ("metro_preferred", &["metro"]),
        ("louage_only", &["louage", "louaj"]),
        ("taxi_only", &["taxi"]),
    ];
    for (name, subset) in subsets {
        let set: HashSet<String> = subset.iter().map(|s| s.to_string()).collect();
        let inter = match &user {
            None => set,
            Some(user) => set.intersection(user).cloned().collect::<HashSet<_>>(),
        };
        if !inter.is_empty() {
            strategies.push((name, TRANSFER_PENALTY_SEC, Some(inter)));
        }
    }

    // The strategy searches are independent. `par_iter` preserves declaration
    // order when collected, so ranking and dedup keep Python's tie-breaking.
    let searched: Vec<Option<RouteCandidate>> = strategies
        .par_iter()
        .map(|(name, penalty, allowed)| {
            let plan = router.route(&RouteRequest {
                start: req.start,
                end: req.end,
                allowed_modes: allowed.as_ref(),
                transfer_penalty_s: Some(*penalty),
                max_walk_m: req.max_walk_m,
            })?;
            // Skip the degenerate pure-straight-line walk unless nothing else
            // is found; it is offered as a last resort below.
            if plan.steps.is_empty() || (plan.mode == RouteMode::Walk && plan.steps.len() <= 1) {
                return None;
            }
            let rides = plan.steps.iter().filter(|s| s.kind == "ride").count();
            if rides == 0 && plan.duration_min > MAX_PURE_WALK_MIN {
                return None;
            }
            let ride_lines: Vec<String> = plan.legs.iter().map(|l| l.line.clone()).collect();
            let transfers = count_transfers(&ride_lines);
            if req.max_transfers.is_some_and(|m| transfers > m) {
                return None;
            }
            let walk_m: f64 = plan
                .steps
                .iter()
                .filter(|s| s.kind == "walk")
                .map(|s| s.distance_m)
                .sum();
            let walk_min = plan
                .steps
                .iter()
                .filter(|s| s.kind == "walk")
                .map(|s| s.duration_min)
                .sum();
            Some(RouteCandidate {
                searched_for: (*name).to_string(),
                signature: route_signature(&plan),
                duration_s: plan.duration_min * 60.0,
                transfers,
                fare_estimate: fare_for_steps(&plan.steps),
                modes_used: modes_used(&plan.steps),
                walk_m,
                walk_min,
                plan,
            })
        })
        .collect();
    let mut candidates: Vec<RouteCandidate> = searched.into_iter().flatten().collect();

    // Drop candidates that are absurd to walk when any sane alternative exists
    // (rail-only can otherwise reach the destination via a 25 km walk).
    if candidates.len() > 1 {
        let sane: Vec<RouteCandidate> = candidates
            .iter()
            .filter(|c| c.walk_m <= MAX_EXCESSIVE_WALK_M && c.walk_min <= MAX_EXCESSIVE_WALK_MIN)
            .map(|c| RouteCandidate {
                searched_for: c.searched_for.clone(),
                signature: c.signature.clone(),
                duration_s: c.duration_s,
                transfers: c.transfers,
                fare_estimate: c.fare_estimate,
                modes_used: c.modes_used.clone(),
                walk_m: c.walk_m,
                walk_min: c.walk_min,
                plan: c.plan.clone(),
            })
            .collect();
        if !sane.is_empty() {
            candidates = sane;
        }
    }

    if candidates.is_empty() && direct_m <= MAX_DIRECT_WALK_M {
        candidates.push(walk_candidate(req.start, req.end));
    }
    if candidates.is_empty() {
        return Vec::new();
    }

    candidates.sort_by(|a, b| match req.objective {
        "cheapest" => a
            .fare_estimate
            .total_cmp(&b.fare_estimate)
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

    let mut seen = HashSet::new();
    candidates
        .iter()
        .filter(|c| seen.insert(c.signature.clone()))
        .take(max_itineraries)
        .enumerate()
        .map(|(i, c)| present_route(c, i + 1, req.objective))
        .collect()
}

fn walk_candidate(start: (f64, f64), end: (f64, f64)) -> RouteCandidate {
    let direct_m = haversine_m(start.0, start.1, end.0, end.1);
    let walk_s = direct_m / WALK_SPEED_MS;
    let duration_min = round1(walk_s / 60.0);
    let step = RouteStep {
        kind: "walk",
        mode: None,
        line: None,
        from_id: None,
        to_id: None,
        from_name: None,
        to_name: None,
        from: start,
        to: end,
        distance_m: round_dec(direct_m, 0),
        straight_m: None,
        duration_min,
        time_s: round1(walk_s),
        wait_min: 0.0,
        label: format!(
            "Marcher {} m (~{} min)",
            round_dec(direct_m, 0) as i64,
            round_dec(walk_s / 60.0, 0) as i64
        ),
        geometry: Vec::new(),
    };
    let plan = RoutePlan {
        mode: RouteMode::Walk,
        duration_min,
        stations: Vec::new(),
        lines: Vec::new(),
        legs: Vec::new(),
        steps: vec![step],
        fare_dinars: None,
    };
    let signature = route_signature(&plan);
    RouteCandidate {
        searched_for: "walk".into(),
        plan,
        signature,
        duration_s: walk_s,
        transfers: 0,
        fare_estimate: 0.0,
        modes_used: vec!["walk".into()],
        walk_m: round_dec(direct_m, 0),
        walk_min: duration_min,
    }
}

/// Distinctness key: ride hop tuples plus the access/egress walk anchors, as
/// Python `planner._itinerary_signature`.
fn route_signature(plan: &RoutePlan) -> String {
    let mut parts: Vec<String> = plan
        .steps
        .iter()
        .filter(|s| s.kind == "ride")
        .map(|s| {
            format!(
                "{}|{}|{}|{}",
                s.mode.clone().unwrap_or_default(),
                s.line.clone().unwrap_or_default(),
                s.from_id.clone().unwrap_or_default(),
                s.to_id.clone().unwrap_or_default()
            )
        })
        .collect();
    if !parts.is_empty() {
        if let Some(s) = plan.steps.iter().find(|s| s.kind == "walk") {
            parts.push(format!(
                "access|{}|{:.5}|{:.5}",
                s.to_id.clone().unwrap_or_default(),
                s.to.0,
                s.to.1
            ));
        }
        if let Some(s) = plan.steps.iter().rev().find(|s| s.kind == "walk") {
            parts.push(format!(
                "egress|{}|{:.5}|{:.5}",
                s.from_id.clone().unwrap_or_default(),
                s.from.0,
                s.from.1
            ));
        }
        return parts.join(";");
    }
    plan.steps
        .iter()
        .filter(|s| s.kind == "walk" || s.kind == "taxi")
        .map(|s| {
            let from = s
                .from_id
                .clone()
                .unwrap_or_else(|| format!("{:.5}", s.from.0));
            let to = s.to_id.clone().unwrap_or_else(|| format!("{:.5}", s.to.0));
            format!("{}|{}|{}", s.kind, from, to)
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn fare_for_steps(steps: &[RouteStep]) -> f64 {
    let legs: Vec<(String, String, f64)> = steps
        .iter()
        .filter(|s| s.kind != "walk" && s.kind != "transfer")
        .map(|s| {
            (
                s.mode.clone().unwrap_or_else(|| s.kind.to_string()),
                s.line.clone().unwrap_or_default(),
                s.distance_m,
            )
        })
        .collect();
    fare_for_itinerary(&legs)
}

fn modes_used(steps: &[RouteStep]) -> Vec<String> {
    let mut used: HashSet<&'static str> = HashSet::new();
    for s in steps {
        if s.kind == "walk" || s.kind == "transfer" {
            continue;
        }
        let mode = canonical_mode(s.mode.as_deref().unwrap_or(s.kind));
        if mode != "walk" {
            used.insert(mode);
        }
    }
    USER_MODES
        .iter()
        .filter(|m| used.contains(**m))
        .map(|m| (*m).to_string())
        .collect()
}

fn present_route(c: &RouteCandidate, n: usize, objective: &str) -> Presented {
    let duration_min = round1(c.duration_s / 60.0);
    let modes_label = if c.modes_used.is_empty() {
        "Marche".to_string()
    } else {
        c.modes_used
            .iter()
            .map(|m| label_fr(m).to_string())
            .collect::<Vec<_>>()
            .join(" + ")
    };
    let duration_label = fmt_dur_fr(duration_min);
    let transfer_label = if c.transfers > 0 {
        format!(
            "{} correspondance{}",
            c.transfers,
            if c.transfers > 1 { "s" } else { "" }
        )
    } else {
        "direct".to_string()
    };
    let label = format!("{modes_label} · {duration_label} · {transfer_label}");
    let rank_reason = if n == 1 {
        match objective {
            "cheapest" => format!(
                "le moins cher · {:.2} DT · {duration_label}",
                c.fare_estimate
            ),
            "fewest_transfers" => format!(
                "le moins de correspondances · {} · {duration_label}",
                c.transfers
            ),
            _ => format!("le plus rapide · {duration_label}"),
        }
    } else {
        format!(
            "{} · {} · {} correspondance{}",
            modes_label,
            duration_label,
            c.transfers,
            if c.transfers > 1 { "s" } else { "" }
        )
    };
    Presented {
        id: format!("opt_{n}"),
        label,
        rank_reason,
        mode: Some(c.plan.mode.as_str().to_string()),
        duration_min,
        duration_s: round1(c.duration_s),
        transfers: c.transfers,
        fare_estimate_dinars: c.fare_estimate,
        // Python `_uses_estimated_defaults` is false only for a step carrying
        // `official` / `license_status == "official-public"`. The route layer
        // does not carry that marker yet, and every current fixture reports
        // true, so estimates are surfaced truthfully.
        estimated: true,
        searched_for: c.searched_for.clone(),
        modes_used: c.modes_used.clone(),
        lines: c.plan.lines.clone(),
        legs: c.plan.legs.clone(),
        steps: c.plan.steps.clone(),
    }
}

fn fmt_dur_fr(minutes: f64) -> String {
    // Python `int(round(minutes))` (banker's rounding at exact halves).
    let m = round_dec(minutes, 0) as i64;
    if m < 60 {
        return format!("{m} min");
    }
    let (h, rem) = (m / 60, m % 60);
    if rem == 0 {
        format!("{h} h")
    } else {
        format!("{h} h {rem:02}")
    }
}

fn round1(x: f64) -> f64 {
    bledi_transit_domain::fares::round_dec(x, 1)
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
