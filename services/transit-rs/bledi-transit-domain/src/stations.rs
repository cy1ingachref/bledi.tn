//! Rider-facing station modes, ported from Python `domain/stations.py`.

use crate::modes::{canonical_mode, USER_MODES};

pub const UNCLASSIFIED: &str = "unclassified";

/// (primary mode, extra modes) -> canonical ordered modes, unclassified last.
pub fn station_modes(primary: &str, extras: &[String]) -> Vec<&'static str> {
    let mut seen: Vec<&'static str> = Vec::new();
    let mut push = |r: &str| {
        let rl = r.trim().to_lowercase();
        if rl.is_empty() {
            return;
        }
        let m = if rl == "unknown" || rl == "unclassified" {
            UNCLASSIFIED
        } else {
            canonical_mode(&rl)
        };
        if !seen.contains(&m) {
            seen.push(m);
        }
    };
    push(primary);
    for e in extras {
        push(e);
    }
    let mut ordered: Vec<&'static str> = USER_MODES
        .iter()
        .copied()
        .filter(|m| seen.contains(m))
        .collect();
    if seen.contains(&UNCLASSIFIED) {
        ordered.push(UNCLASSIFIED);
    }
    ordered
}

pub fn primary_station_mode(primary: &str, extras: &[String]) -> &'static str {
    let modes = station_modes(primary, extras);
    modes
        .iter()
        .copied()
        .find(|m| *m != UNCLASSIFIED)
        .or_else(|| modes.first().copied())
        .unwrap_or(UNCLASSIFIED)
}
