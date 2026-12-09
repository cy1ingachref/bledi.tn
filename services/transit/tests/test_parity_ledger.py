"""Unit tests for the parity ledger core (scripts/parity_core.py) and validator
(scripts/parity_ledger.py). Small in-test fixtures only: no network, no road_graph.npz."""
from __future__ import annotations

import json
import sys
from datetime import date
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import parity_core as core  # noqa: E402
import parity_ledger as ledger_mod  # noqa: E402

TODAY = date(2026, 12, 9)


def _corpus(tmp_path: Path) -> Path:
    p = tmp_path / "corpus.jsonl.gz"
    p.write_bytes(b"")
    return p


def _entry(tmp_path: Path, **over) -> dict:
    (tmp_path / "corpus.jsonl.gz").write_bytes(b"")  # exists for the file-exists check
    e = {
        "id": ["G14"],
        "file": [{"path": str(tmp_path / "corpus.jsonl.gz"), "pointer": "/itineraries/2"}],
        "pairs_affected": 1,
        "before": "walk 1019 m Hopital Militaire",
        "after": "walk 149 m place_barcelone_sud",
        "cause": "#186 namespaced louage ids",
        "pr": "#186",
        "owner_approval": "Ashe, 2026-12-09",
        "expiry_or_review": "2027-03-09",
    }
    e.update(over)
    return e


def _write_ledger(tmp_path: Path, entries: list[dict]) -> Path:
    p = tmp_path / "ledger.jsonl"
    p.write_text("\n".join(json.dumps(e) for e in entries) + "\n", encoding="utf-8")
    return p


def _write_md(tmp_path: Path, entries: list[dict], ledger: Path) -> Path:
    md = tmp_path / "ledger.md"
    md.write_text(core.render_ledger_markdown(entries), encoding="utf-8")
    return md


def _ok(tmp_path: Path, entries: list[dict]) -> tuple[Path, Path]:
    ledger = _write_ledger(tmp_path, entries)
    md = _write_md(tmp_path, entries, ledger)
    return ledger, md


# --- core: diff logic ---
def test_diff_values_nested_lists_scalars():
    before = {"a": 1, "b": {"c": [1, 2, 3]}, "d": "x"}
    after = {"a": 2, "b": {"c": [1, 9, 3]}, "d": "x", "e": True}
    paths = {c["path"] for c in core.diff_values(before, after)}
    assert "$.a" in paths and "$.b.c[1]" in paths and "$.e" in paths and "$.d" not in paths


def test_diff_values_added_and_removed_keys():
    changes = core.diff_values({"a": 1}, {"b": 2})
    paths = {c["path"] for c in changes}
    assert "$.a" in paths and "$.b" in paths


def test_diff_responses_identical_is_empty():
    body = {"itineraries": [{"legs": [{"distance_m": 149}]}]}
    assert core.diff_responses(body, json.loads(json.dumps(body))) == []


def test_diff_responses_detects_leg_distance():
    before = {"itineraries": [{"legs": [{"distance_m": 1019}, {"distance_m": 22}]}]}
    after = {"itineraries": [{"legs": [{"distance_m": 149}, {"distance_m": 0}]}]}
    changes = core.diff_responses(before, after)
    assert any(c["path"] == "$.itineraries[0].legs[0].distance_m" for c in changes)


# --- core: ledger coverage ---
def test_ledger_covers_match_file_and_pair():
    ledger = [{"id": ["G14", "G15"], "file": [{"path": "tests/parity/degraded/corpus_golden.jsonl.gz", "pointer": "/itineraries"}]}]
    assert core.ledger_covers(ledger, "tests/parity/degraded/corpus_golden.jsonl.gz", "G14") is ledger[0]
    assert core.ledger_covers(ledger, "tests/parity/degraded/corpus_golden.jsonl.gz", "G99") is None
    assert core.ledger_covers(ledger, "tests/parity/live/corpus_golden.jsonl.gz", "G14") is None


# --- validator: ok ---
def test_validate_ok(tmp_path):
    entries = [_entry(tmp_path)]
    ledger, md = _ok(tmp_path, entries)
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert problems == [], problems


def test_validate_loads_gz_and_jsonl(tmp_path):
    p = tmp_path / "e.jsonl"
    p.write_text('{"a": 1}\n{"b": 2}\n', encoding="utf-8")
    assert len(core.load_jsonl(p)) == 2
    gz = tmp_path / "e.jsonl.gz"
    import gzip

    with gzip.open(gz, "wt", encoding="utf-8") as fh:
        fh.write('{"a": 1}\n')
    assert len(core.load_jsonl(gz)) == 1


# --- validator: failures ---
def test_validate_missing_required_field(tmp_path):
    bad = _entry(tmp_path)
    bad.pop("cause")
    ledger, md = _ok(tmp_path, [bad])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("missing required field 'cause'" in p for p in problems)


def test_validate_unknown_field(tmp_path):
    bad = _entry(tmp_path, extra="x")
    ledger, md = _ok(tmp_path, [bad])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("unknown field 'extra'" in p for p in problems)


def test_validate_duplicate_id(tmp_path):
    entries = [_entry(tmp_path, id=["G14"]), _entry(tmp_path, id=["G14"], before="other")]
    ledger, md = _ok(tmp_path, entries)
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("duplicate id 'G14'" in p for p in problems)


def test_validate_expired_review(tmp_path):
    e = _entry(tmp_path, expiry_or_review="2020-01-01")
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("expired" in p for p in problems)


def test_validate_bad_expiry_format(tmp_path):
    e = _entry(tmp_path, expiry_or_review="not-a-date")
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("ISO date" in p for p in problems)


def test_validate_missing_file_path(tmp_path):
    e = _entry(tmp_path, file=[{"path": "tests/parity/does_not_exist.jsonl.gz", "pointer": "/x"}])
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("does not exist" in p for p in problems)


def test_validate_markdown_stale(tmp_path):
    entries = [_entry(tmp_path)]
    ledger = _write_ledger(tmp_path, entries)
    md = tmp_path / "ledger.md"
    md.write_text("stale content", encoding="utf-8")
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("stale" in p for p in problems)


def test_validate_markdown_missing(tmp_path):
    entries = [_entry(tmp_path)]
    ledger = _write_ledger(tmp_path, entries)
    _, problems = ledger_mod.validate(ledger, tmp_path / "nope.md", today=TODAY)
    assert any("does not exist" in p for p in problems)


def test_validate_empty_ledger_ok(tmp_path):
    ledger, md = _ok(tmp_path, [])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert problems == [], problems