//! Approximate fare model, ported from Python `domain/fares.py`.
//! Charged once per boarded line; walks/transfers are free.

use crate::modes::canonical_mode;

/// (base DT, DT per km) keyed by canonical mode.
pub fn fare_params(mode: &str) -> (f64, f64) {
    match canonical_mode(mode) {
        "tram" => (0.500, 0.000),
        "metro" => (0.600, 0.000),
        "train" => (4.000, 0.090),
        "louaj" => (1.000, 0.150),
        "taxi" => (0.600, 0.520),
        "walk" => (0.000, 0.000),
        _ => (0.500, 0.000), // bus + unknown
    }
}

pub fn fare_cap(mode: &str) -> Option<f64> {
    match canonical_mode(mode) {
        "train" => Some(15.0),
        "louaj" => Some(20.0),
        _ => None,
    }
}

/// Round to 4 decimals (Python `round(fare, 4)`, banker's rounding is not
/// material for these values; fixtures confirm equality).
pub fn fare_for_leg(mode: &str, distance_m: f64) -> f64 {
    let (base, per_km) = fare_params(mode);
    let km = distance_m.max(0.0) / 1000.0;
    let mut fare = base + per_km * km;
    if let Some(cap) = fare_cap(mode) {
        fare = fare.min(cap);
    }
    (fare * 10_000.0).round() / 10_000.0
}

/// One leg: (mode, line, distance_m), in travel order.
pub fn fare_for_itinerary(legs: &[(String, String, f64)]) -> f64 {
    let mut total = 0.0;
    let mut current_line: Option<String> = None;
    let mut current_mode: Option<String> = None;
    let mut current_m = 0.0;
    for (raw_mode, line, distance_m) in legs {
        let kind = raw_mode.trim().to_lowercase();
        if kind == "walk" || kind == "transfer" || kind.is_empty() {
            continue;
        }
        if current_line.as_deref() != Some(line.as_str())
            || current_mode.as_deref() != Some(raw_mode.as_str())
        {
            if let Some(line) = current_line.as_deref() {
                if !line.is_empty() {
                    total += fare_for_leg(current_mode.as_deref().unwrap_or(""), current_m);
                }
            }
            current_line = Some(line.clone());
            current_mode = Some(raw_mode.clone());
            current_m = 0.0;
        }
        current_m += distance_m.max(0.0);
    }
    if current_line.as_deref().is_some_and(|l| !l.is_empty()) {
        total += fare_for_leg(current_mode.as_deref().unwrap_or(""), current_m);
    }
    (total * 100.0).round() / 100.0
}
