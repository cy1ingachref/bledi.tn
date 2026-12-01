"""R0 tests: parity request list, recorder, comparator, benchmark helpers."""
from __future__ import annotations

import gzip
import json
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import bench_api as bench  # noqa: E402
import compare_parity as cmp  # noqa: E402
import parity_requests as pr  # noqa: E402
import record_parity_corpus as rec  # noqa: E402


def test_request_list_counts_and_sources():
    reqs = pr.all_requests()
    assert len(pr.golden_requests()) == 54
    assert len(pr.measured_requests()) == 5
    assert len(pr.edge_requests()) >= 15
    assert len(pr.catalog_requests()) == 15
    assert len(reqs) == len({r[1] for r in reqs})  # unique ids


def test_record_and_compare_self_zero_diffs():
    with tempfile.TemporaryDirectory() as d:
        d = Path(d)
        reqs = pr.all_requests()[:3]

        def fake(url):
            return (200, b'{"ok": true, "n": 1.0}')

        geometry = {"mode": "degraded", "road_graph": "missing", "rail_graph": "loaded"}
        m = rec.record("http://example", d, requests=reqs, fetcher=fake,
                       geometry=geometry, commit_sha="abc123", data_profile="legacy")
        assert m["request_count"] == 3
        entries, manifest = cmp.load_corpus(d)
        assert len(entries) == 3 and manifest["base_url"] == "http://example"
        assert manifest["geometry"] == geometry  # no network, no guessed mode
        assert manifest["commit_sha"] == "abc123"
        assert manifest["data_profile"] == "legacy"
        replayed = cmp.replay("http://example", entries, fetcher=fake)
        result = cmp.compare_corpora(entries, replayed, 1e-6)
        assert result["identical"] == 3
        assert result["accepted_diff"] == 0 and result["regressions"] == 0


def test_geometry_status_reads_real_health_fields():
    def fake(url):
        assert url == "http://example/api/v1/health"
        return (200, json.dumps({"geometry_mode": "live", "road_graph": "loaded",
                                 "rail_graph": "loaded"}).encode())
    assert rec.geometry_status("http://example", fetcher=fake) == {
        "mode": "live", "road_graph": "loaded", "rail_graph": "loaded"}


def test_geometry_status_refuses_old_health_shape():
    def fake(url):
        return (200, b'{"status": "ok"}')
    try:
        rec.geometry_status("http://example", fetcher=fake)
    except rec.RecordError:
        pass
    else:
        raise AssertionError("recorder must not guess the geometry mode")


def test_live_geometry_ignores_resampling_but_checks_endpoints_and_length():
    a = [[0.0, 0.0], [0.0, 1.0], [0.0, 2.0]]
    resampled = [[0.0, 0.0], [0.0, 0.5], [0.0, 1.5], [0.0, 2.0]]
    r, acc = cmp.compare(a, resampled, 1e-6, "legs[0].geometry", "live")
    assert r == []
    assert any("intermediate_points_differ" in x for x in acc)

    moved_end = [[0.0, 0.0], [0.0, 1.0], [0.0, 2.01]]
    r, _ = cmp.compare(a, moved_end, 1e-6, "legs[0].geometry", "live")
    assert any("endpoint_mismatch" in x for x in r)

    # Same endpoints, but a 1-degree detour east makes the path ~50% longer.
    detour = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.0, 2.0]]
    r, _ = cmp.compare(a, detour, 1e-6, "legs[0].geometry", "live")
    assert any("path_length_drift" in x for x in r)

    # Degraded mode stays strictly structural.
    r, _ = cmp.compare(a, resampled, 1e-6, "legs[0].geometry", "degraded")
    assert any("list length" in x for x in r)


def test_live_geometry_tolerates_small_derived_timing_drift():
    r, acc = cmp.compare({"time_seconds": 599.7}, {"time_seconds": 599.6},
                         1e-6, "legs[0].time_seconds", "live")
    assert r == []
    assert any("geometry-derived" in x for x in acc)
    # A real timing regression stays a regression.
    r, _ = cmp.compare({"time_seconds": 599.7}, {"time_seconds": 699.7},
                       1e-6, "legs[0].time_seconds", "live")
    assert r


def test_diff_classification():
    assert cmp.diff_class("geometry.endpoint_mismatch: x") == "endpoint_mismatch"
    assert cmp.diff_class("geometry.path_length_drift: x") == "path_length_drift"
    assert cmp.diff_class("geometry.intermediate_points_differ: x") == "intermediate_points_differ"
    assert cmp.diff_class("body.x: 1 != 2 (geometry-derived, within 1%)") == "geometry-derived"
    assert cmp.diff_class("body.foo: a != b") == "structural"


def test_float_tolerance_explicit():
    assert cmp.close(1.0, 1.0000001, 1e-6)
    assert not cmp.close(1.0, 1.01, 1e-6)


def test_fingerprint_compares_shape_not_bytes():
    fp_a = {"_fingerprint": True, "bytes": 100, "sha256": "aaa",
            "shape": {"keys": ["features", "metadata"],
                      "counts": {"features": 10, "metadata": 1}}}
    fp_b = {"_fingerprint": True, "bytes": 101, "sha256": "bbb",
            "shape": {"keys": ["metadata", "features"],
                      "counts": {"metadata": 1, "features": 10}}}
    r, acc = cmp.compare(fp_a, fp_b, 1e-6)
    assert r == []  # same parsed shape, different serialisation/hash
    assert any("sha256 hint" in x for x in acc)

    fp_c = dict(fp_b, shape={"keys": ["metadata", "features"],
                             "counts": {"metadata": 1, "features": 9}})
    r2, _ = cmp.compare(fp_a, fp_c, 1e-6)
    assert any("features" in x for x in r2)  # count drift is a regression


def test_compare_detects_regression():
    r, _ = cmp.compare({"a": 1, "b": [1, 2]}, {"a": 2, "b": [1, 3]}, 1e-6)
    assert len(r) == 2


def _check_tagged_corpus(name: str, expected_mode: str):
    corpus = REPO / "tests" / "parity" / name
    manifest = json.loads((corpus / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["request_count"] == 93
    assert manifest["float_tolerance"] == 1e-6
    assert manifest["data_profile"] == "legacy"
    assert manifest["commit_sha"]
    assert manifest["geometry"]["mode"] == expected_mode
    assert manifest["geometry"]["road_graph"] == (
        "loaded" if expected_mode == "live" else "missing")
    total = sum(f.stat().st_size for f in corpus.glob("*.gz"))
    assert total < 2_000_000  # each tagged set stays small enough to commit
    statuses = set()
    for f in corpus.glob("*.gz"):
        for line in gzip.open(f, "rt", encoding="utf-8"):
            statuses.add(json.loads(line)["status"])
    assert statuses == {200}


def test_committed_corpus_is_small_and_200s():
    # The R0 corpus at tests/parity/ is retained as the historical baseline.
    corpus = REPO / "tests" / "parity"
    manifest = json.loads((corpus / "manifest.json").read_text(encoding="utf-8"))
    assert manifest["request_count"] == 93
    assert manifest["float_tolerance"] == 1e-6
    total = sum(f.stat().st_size for f in corpus.glob("*.gz"))
    assert total < 2_000_000  # small enough to commit
    statuses = set()
    for f in corpus.glob("*.gz"):
        for line in gzip.open(f, "rt", encoding="utf-8"):
            statuses.add(json.loads(line)["status"])
    assert statuses == {200}
    # Q1c canonical sets: real recordings from current main in both modes.
    _check_tagged_corpus("degraded", "degraded")
    _check_tagged_corpus("live", "live")


def test_percentiles_nearest_rank():
    assert bench.pct([1, 2, 3, 4], 50) == 2
    assert bench.pct([1, 2, 3, 4], 100) == 4
