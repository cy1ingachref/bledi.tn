//! Routing cost constants, ported verbatim from Python `domain/tunables.py`.

pub const WALK_SPEED_KMH: f64 = 4.5;
pub const WALK_SPEED_MS: f64 = WALK_SPEED_KMH / 3.6;

pub fn speed_kmh(raw_mode: &str) -> f64 {
    match raw_mode {
        "train" => 60.0,
        "rail" => 55.0,
        "metro" | "light_rail" => 30.0,
        "bus" | "rfr" | "tram" | "rural" => 22.0,
        "louage" | "louaj" => 100.0,
        "taxi" => 45.0,
        "walk" | "foot" => WALK_SPEED_KMH,
        _ => 22.0,
    }
}

pub const TAXI_SPEED_KMH: f64 = 45.0;
pub const TAXI_SPEED_MS: f64 = TAXI_SPEED_KMH / 3.6;

pub const BOARDING_WAIT_CAP: f64 = 20.0 * 60.0;
pub fn boarding_wait_cap_for_mode(mode: &str) -> f64 {
    if mode == "metro" || mode == "light_rail" {
        420.0
    } else {
        BOARDING_WAIT_CAP
    }
}

pub const BUS_SPEED_URBAN_KMH: f64 = 22.0;
pub const BUS_SPEED_INTERCITY_KMH: f64 = 45.0;
pub const BUS_SPEED_URBAN_MAX_M: f64 = 2000.0;
pub const BUS_SPEED_INTERCITY_MIN_M: f64 = 5000.0;
pub const BUS_FAMILY_MODES: [&str; 4] = ["bus", "rfr", "tram", "rural"];

pub fn bus_speed_kmh(distance_m: f64) -> f64 {
    if distance_m <= BUS_SPEED_URBAN_MAX_M {
        return BUS_SPEED_URBAN_KMH;
    }
    if distance_m >= BUS_SPEED_INTERCITY_MIN_M {
        return BUS_SPEED_INTERCITY_KMH;
    }
    let frac =
        (distance_m - BUS_SPEED_URBAN_MAX_M) / (BUS_SPEED_INTERCITY_MIN_M - BUS_SPEED_URBAN_MAX_M);
    BUS_SPEED_URBAN_KMH + frac * (BUS_SPEED_INTERCITY_KMH - BUS_SPEED_URBAN_KMH)
}

pub fn speed_kmh_for_distance(mode: &str, distance_m: f64) -> f64 {
    if BUS_FAMILY_MODES.contains(&mode) {
        bus_speed_kmh(distance_m)
    } else {
        speed_kmh(mode)
    }
}

pub const WAIT_HEADWAY_FACTOR: f64 = 0.5;

/// Per-mode wait (seconds) when a line publishes no departures.
pub const DEFAULT_WAIT_BY_MODE: [(&str, f64); 12] = [
    ("train", 600.0),
    ("rail", 600.0),
    ("metro", 300.0),
    ("bus", 600.0),
    ("rfr", 600.0),
    ("tram", 600.0),
    ("rural", 600.0),
    ("louage", 600.0),
    ("louaj", 600.0),
    ("taxi", 0.0),
    ("walk", 0.0),
    ("unknown", 600.0),
];
pub const MAX_HEADWAY_SEC: f64 = 12.0 * 3600.0;
pub const TRANSFER_PENALTY_SEC: f64 = 180.0;
pub const FEWEST_TRANSFERS_PENALTY_SEC: f64 = 5400.0;
pub const MAX_START_WALK_METERS: f64 = 2000.0;
pub const MAX_END_WALK_METERS: f64 = 2000.0;
pub const MAX_WALK_EDGE_METERS: f64 = 900.0;
pub const TAXI_MIN_DISTANCE_M: f64 = 3000.0;
pub const MAX_DIRECT_TAXI_M: f64 = 150_000.0;
pub const MAX_DIRECT_WALK_M: f64 = 1000.0;
pub const MAX_PURE_WALK_MIN: f64 = 120.0;
pub const DROPOFF_SEARCH_METERS: f64 = 100_000.0;
pub const DROP_OFF_CANDIDATES: usize = 1;
pub const GEOMETRY_REQUIRED_M: f64 = 300.0;

/// Modes that may carry a ride across governorates; walk/taxi may not.
pub const INTER_GOVERNORATE_MODES: [&str; 9] = [
    "louage", "louaj", "bus", "rfr", "tram", "rural", "train", "rail", "metro",
];
