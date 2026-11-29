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

        m = rec.record("http://example", d, requests=reqs, fetcher=fake)
        assert m["request_count"] == 3
        entries, manifest = cmp.load_corpus(d)
        assert len(entries) == 3 and manifest["base_url"] == "http://example"
        replayed = cmp.replay("http://example", entries, fetcher=fake)
        result = cmp.compare_corpora(entries, replayed, 1e-6)
        assert result["identical"] == 3
        assert result["accepted_diff"] == 0 and result["regressions"] == 0


def test_float_tolerance_explicit():
    assert cmp.close(1.0, 1.0000001, 1e-6)
    assert not cmp.close(1.0, 1.01, 1e-6)


def test_compare_detects_regression():
    r, _ = cmp.compare({"a": 1, "b": [1, 2]}, {"a": 2, "b": [1, 3]}, 1e-6)
    assert len(r) == 2


def test_committed_corpus_is_small_and_200s():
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


def test_percentiles_nearest_rank():
    assert bench.pct([1, 2, 3, 4], 50) == 2
    assert bench.pct([1, 2, 3, 4], 100) == 4
