//! Expected boarding wait, ported from Python `domain/timetable.py`.

use crate::tunables::{DEFAULT_WAIT_BY_MODE, MAX_HEADWAY_SEC, WAIT_HEADWAY_FACTOR};

pub fn expected_wait(departures: &[String], mode: &str) -> f64 {
    let default = DEFAULT_WAIT_BY_MODE
        .iter()
        .find(|(m, _)| *m == mode)
        .map(|(_, v)| *v)
        .unwrap_or(600.0);
    if departures.is_empty() {
        return default;
    }
    let mut parsed: Vec<f64> = Vec::new();
    for d in departures {
        let parts: Vec<&str> = d.trim().split(':').collect();
        if parts.len() == 2 {
            if let (Ok(h), Ok(m)) = (parts[0].parse::<f64>(), parts[1].parse::<f64>()) {
                parsed.push(h * 3600.0 + m * 60.0);
            }
        }
    }
    if parsed.len() < 2 {
        return default;
    }
    parsed.sort_by(|a, b| a.total_cmp(b));
    let mut diffs: Vec<f64> = parsed.windows(2).map(|w| w[1] - w[0]).collect();
    if parsed[parsed.len() - 1] - parsed[0] > MAX_HEADWAY_SEC {
        diffs.push(86400.0 - parsed[parsed.len() - 1] + parsed[0]);
    }
    diffs.sort_by(|a, b| a.total_cmp(b));
    let median = diffs[(diffs.len() - 1) / 2];
    (median * WAIT_HEADWAY_FACTOR).max(0.0)
}
