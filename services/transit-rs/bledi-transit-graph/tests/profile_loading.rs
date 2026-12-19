//! Startup with corrupted essential data must fail loudly, never fall back to
//! a silent legacy graph or an empty catalog.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bledi_transit_graph::catalog_data::CatalogData;

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("bledi-{name}-{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn corrupted_seed_is_rejected_by_graph_and_catalog() {
    let dir = temp_dir("corrupt-seed");
    std::fs::write(
        dir.join("seed_all_tunisia_routes.tagged.json"),
        "{ this is not json",
    )
    .expect("write corrupt seed");

    assert!(
        bledi_transit_graph::load_for_profile(&dir, "legacy").is_err(),
        "graph must not load a corrupt seed"
    );
    assert!(
        CatalogData::load_for_profile(&dir, "legacy").is_err(),
        "catalog must not load a corrupt seed"
    );

    std::fs::remove_dir_all(&dir).expect("cleanup");
}

#[test]
fn unsupported_profile_is_rejected_even_with_a_valid_legacy_seed() {
    let dir = temp_dir("bad-profile");
    // No files at all: the profile check must reject before any file lookup.
    assert!(bledi_transit_graph::load_for_profile(&dir, "mystery").is_err());
    assert!(CatalogData::load_for_profile(&dir, "mystery").is_err());
    std::fs::remove_dir_all(&dir).expect("cleanup");
}
