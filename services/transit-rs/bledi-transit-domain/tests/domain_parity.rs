//! R2 parity tests: load JSON fixtures produced by scripts/gen_domain_fixtures.py
//! from the REAL Python domain functions. Float comparisons use 1e-9 absolute
//! tolerance (stated here explicitly).

use std::fs;
use std::path::PathBuf;

use bledi_transit_domain::{
    cities, fares, geo, mode_defaults, modes, stations, textnorm, timetable, tunables,
};
use serde_json::Value;

const TOL: f64 = 1e-9;

fn fixture(name: &str) -> Vec<Value> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.pop(); // workspace root
    path.push("fixtures/domain");
    path.push(format!("{name}.json"));
    let data: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    data["cases"].as_array().unwrap().clone()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

#[test]
fn haversine_matches_python() {
    for c in fixture("haversine") {
        let a = c["a"].as_array().unwrap();
        let b = c["b"].as_array().unwrap();
        let got = geo::haversine_m(
            a[0].as_f64().unwrap(),
            a[1].as_f64().unwrap(),
            b[0].as_f64().unwrap(),
            b[1].as_f64().unwrap(),
        );
        assert!(
            close(got, c["expect"].as_f64().unwrap()),
            "haversine {c}: {got}"
        );
    }
}

#[test]
fn fares_match_python() {
    for c in fixture("fares") {
        let expect = c["expect"].as_f64().unwrap();
        let got = if c["kind"] == "leg" {
            fares::fare_for_leg(
                c["mode"].as_str().unwrap(),
                c["distance_m"].as_f64().unwrap(),
            )
        } else {
            let legs: Vec<(String, String, f64)> = c["legs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| {
                    (
                        l["mode"].as_str().unwrap_or("").to_string(),
                        l["line"].as_str().unwrap_or("").to_string(),
                        l["distance_m"].as_f64().unwrap_or(0.0),
                    )
                })
                .collect();
            fares::fare_for_itinerary(&legs)
        };
        assert!(close(got, expect), "fare {c}: {got} != {expect}");
    }
}

#[test]
fn expected_wait_matches_python() {
    for c in fixture("expected_wait") {
        let deps: Vec<String> = c["departures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let got = timetable::expected_wait(&deps, c["mode"].as_str().unwrap());
        assert!(close(got, c["expect"].as_f64().unwrap()), "wait {c}: {got}");
    }
}

#[test]
fn canonical_mode_matches_python_except_owner_light_rail_override() {
    for c in fixture("canonical_mode") {
        let raw = c["raw"].as_str().unwrap_or("");
        let got = modes::canonical_mode(raw);
        let expect = c["expect"].as_str().unwrap();
        if raw == "light_rail" {
            // Python still folds light_rail to bus; owner decision (Nov 2026)
            // is final: the Rust service uses metro for Tunis light rail + TGM.
            assert_eq!(got, "metro", "owner override for light_rail");
            assert_eq!(expect, "bus", "Python baseline recorded in the fixture");
        } else {
            assert_eq!(got, expect, "canonical_mode {raw}");
        }
    }
}

#[test]
fn resolve_allowed_modes_matches_python() {
    for c in fixture("resolve_allowed_modes") {
        let inc: Vec<String> = c["include"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let exc: Vec<String> = c["exclude"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let got = modes::resolve_allowed_modes(&inc, &exc);
        assert_eq!(got.is_ok(), c["expect_ok"].as_bool().unwrap(), "modes {c}");
        if let Ok(Some(v)) = got {
            let expect: Vec<String> = c["expect"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(v, expect, "modes {c}");
        }
    }
}

#[test]
fn textnorm_matches_python() {
    for c in fixture("textnorm") {
        let text = c["text"].as_str().unwrap();
        let got = textnorm::fold(text);
        assert_eq!(got, c["fold"].as_str().unwrap(), "fold {text}");
        let core = textnorm::core_tokens(&got);
        let expect: Vec<&str> = c["core"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(core, expect, "core {text}");
    }
}

#[test]
fn mode_defaults_match_python() {
    for c in fixture("mode_defaults") {
        let d = mode_defaults::defaults_for(c["mode"].as_str().unwrap());
        let e = &c["expect"];
        assert!(close(d.headway_s, e["headway_s"].as_f64().unwrap()));
        assert!(close(d.speed_kmh, e["speed_kmh"].as_f64().unwrap()));
        assert!(close(d.fare_dinars, e["fare_dinars"].as_f64().unwrap()));
        assert_eq!(d.source, e["source"].as_str().unwrap());
        assert_eq!(d.estimated, e["estimated"].as_bool().unwrap());
    }
}

#[test]
fn stations_match_python() {
    for c in fixture("stations") {
        let extras: Vec<String> = c["extras"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let got = stations::station_modes(c["primary"].as_str().unwrap(), &extras);
        let expect: Vec<&str> = c["expect"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(got, expect, "stations {c}");
        assert_eq!(
            stations::primary_station_mode(c["primary"].as_str().unwrap(), &extras),
            c["primary_expect"].as_str().unwrap()
        );
    }
}

#[test]
fn cities_match_python() {
    for c in fixture("cities") {
        let got = cities::nearest_city(c["lat"].as_f64().unwrap(), c["lon"].as_f64().unwrap());
        assert_eq!(got, c["expect"].as_str().unwrap(), "city {c}");
    }
}

#[test]
fn tunables_match_python() {
    for c in fixture("tunables") {
        let m = c["mode"].as_str().unwrap();
        let d = c["distance_m"].as_f64().unwrap();
        assert!(
            close(
                tunables::speed_kmh_for_distance(m, d),
                c["speed"].as_f64().unwrap()
            ),
            "speed {c}"
        );
        assert!(
            close(
                tunables::boarding_wait_cap_for_mode(m),
                c["cap"].as_f64().unwrap()
            ),
            "cap {c}"
        );
    }
}

// Unit tests copied in spirit from the Python domain tests.
#[test]
fn python_style_domain_units() {
    assert!(close(geo::haversine_m(36.8, 10.2, 36.8, 10.2), 0.0));
    assert_eq!(modes::canonical_mode("rail"), "train");
    assert_eq!(modes::canonical_mode("light_rail"), "metro"); // owner decision
    assert_eq!(modes::canonical_mode("tram"), "tram");
    assert_eq!(cities::nearest_city(36.8065, 10.1815), "Tunis");
    assert_eq!(textnorm::fold("La Marsa"), "la marsa");
    assert!(timetable::expected_wait(&[], "metro") == 300.0);
}
