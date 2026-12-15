"""Unit tests for the parity ledger core (scripts/parity_core.py), validator
(scripts/parity_ledger.py) and stale-golden classification
(scripts/stale_golden_check.py). Small in-test fixtures only: no network, no
road_graph.npz. The strict ledger schema uses file items with 'pointers'
([{pointer, sha256}]) pinned to the replayed value, and the validator cross-checks
them against the corpus (pointer resolves; accepted sha != stored value)."""
from __future__ import annotations

import gzip
import json
import sys
from datetime import date
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import parity_core as core  # noqa: E402
import parity_ledger as ledger_mod  # noqa: E402
import stale_golden_check as sg  # noqa: E402

TODAY = date(2026, 12, 9)
CORPUS = "corpus.jsonl.gz"


def _write_corpus(tmp_path: Path, name: str = CORPUS, entries=None) -> str:
    """Write a gzip JSONL corpus of (id, body) entries; return its path string."""
    p = tmp_path / name
    entries = entries if entries is not None else [("G14", _stored_body())]
    lines = [json.dumps({"id": eid, "body": body}) for eid, body in entries]
    with gzip.open(p, "wt", encoding="utf-8") as fh:
        fh.write("\n".join(lines) + "\n")
    return str(p)


def _sha(value) -> str:
    return core.canonical_sha256(value)


def _stored_body() -> dict:
    # itin[0], itin[1] identical between stored/replayed; itin[2] is the accepted pointer.
    return {"itineraries": [{"legs": [{"distance_m": 254}]}, {"legs": [{"distance_m": 855}]}, {"legs": [{"distance_m": 1019}]}]}


def _replayed_body(itin2: int = 149) -> dict:
    return {"itineraries": [{"legs": [{"distance_m": 254}]}, {"legs": [{"distance_m": 855}]}, {"legs": [{"distance_m": itin2}]}]}


def _ledger_entry(corpus_path: str, pid: str, pointers, approval: str = "Ashe, 2026-12-09", id=None, **over) -> dict:
    """Strict ledger entry: one file item with 'pointers' = [{pointer, sha256}]."""
    e = {
        "id": list(id) if isinstance(id, list) else [id or pid],
        "file": [{"path": corpus_path, "pointers": [{"pointer": p, "sha256": s} for p, s in pointers]}],
        "pairs_affected": 1,
        "before": "before",
        "after": "after",
        "cause": "cause",
        "pr": "#186",
        "owner_approval": approval,
        "expiry_or_review": "2027-03-09",
    }
    e.update(over)
    return e


def _ok_entry(tmp_path: Path, approval: str = "Ashe, 2026-12-09", pid: str = "G14", corpus_name: str = CORPUS, **over) -> dict:
    """A validator-valid entry: corpus has G14 (itin[2]=1019 stored); the ledger
    accepts itin[2]=149 (different from stored), so the corpus pinning passes."""
    corpus = _write_corpus(tmp_path, corpus_name, [("G14", _stored_body())])
    accepted = _sha({"legs": [{"distance_m": 149}]})
    return _ledger_entry(corpus, pid, [("/itineraries/2", accepted)], approval=approval, **over)


def _write_ledger(tmp_path: Path, entries: list[dict]) -> Path:
    p = tmp_path / "ledger.jsonl"
    p.write_text("\n".join(json.dumps(e) for e in entries) + "\n", encoding="utf-8")
    return p


def _write_md(tmp_path: Path, entries: list[dict]) -> Path:
    md = tmp_path / "ledger.md"
    md.write_text(core.render_ledger_markdown(entries), encoding="utf-8")
    return md


def _ok(tmp_path: Path, entries: list[dict]) -> tuple[Path, Path]:
    ledger = _write_ledger(tmp_path, entries)
    md = _write_md(tmp_path, entries)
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


# --- core: strict ledger coverage ---
def test_ledger_covers_strict_pointer_and_sha():
    replayed = _replayed_body()
    changes = core.diff_responses(_stored_body(), replayed)
    accepted = _sha(replayed["itineraries"][2])
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", accepted)])]
    # covered: change under /itineraries/2 and replayed itin[2] == accepted sha
    assert core.ledger_covers(ledger, CORPUS, "G14", changes, replayed) is ledger[0]
    # wrong pair
    assert core.ledger_covers(ledger, CORPUS, "G99", changes, replayed) is None
    # different file
    assert core.ledger_covers(ledger, "other.jsonl.gz", "G14", changes, replayed) is None
    # change outside the pointer (/itineraries/0)
    outside = [{"path": "$.itineraries[0].legs[0].distance_m", "before": 1, "after": 2}]
    assert core.ledger_covers(ledger, CORPUS, "G14", outside, replayed) is None
    # different value inside the pointer (replayed itin[2] != accepted sha)
    wrong_inside = _replayed_body(itin2=999)
    assert core.ledger_covers(ledger, CORPUS, "G14", changes, wrong_inside) is None
    # pending entry covers nothing
    pending = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", accepted)], approval="PENDING (owner to confirm)")]
    assert core.ledger_covers(pending, CORPUS, "G14", changes, replayed) is None


# --- validator: ok ---
def test_validate_ok(tmp_path):
    entries = [_ok_entry(tmp_path)]
    ledger, md = _ok(tmp_path, entries)
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert problems == [], problems


def test_validate_loads_gz_and_jsonl(tmp_path):
    p = tmp_path / "e.jsonl"
    p.write_text('{"a": 1}\n{"b": 2}\n', encoding="utf-8")
    assert len(core.load_jsonl(p)) == 2
    gz = tmp_path / "e.jsonl.gz"
    with gzip.open(gz, "wt", encoding="utf-8") as fh:
        fh.write('{"a": 1}\n')
    assert len(core.load_jsonl(gz)) == 1


# --- validator: failures ---
def test_validate_missing_required_field(tmp_path):
    bad = _ok_entry(tmp_path)
    bad.pop("cause")
    ledger, md = _ok(tmp_path, [bad])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("missing required field 'cause'" in p for p in problems)


def test_validate_unknown_field(tmp_path):
    bad = _ok_entry(tmp_path, extra="x")
    ledger, md = _ok(tmp_path, [bad])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("unknown field 'extra'" in p for p in problems)


def test_validate_duplicate_id(tmp_path):
    entries = [_ok_entry(tmp_path, id=["G14"]), _ok_entry(tmp_path, id=["G14"], before="other")]
    ledger, md = _ok(tmp_path, entries)
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("duplicate id 'G14'" in p for p in problems)


def test_validate_expired_review(tmp_path):
    e = _ok_entry(tmp_path, expiry_or_review="2020-01-01")
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("expired" in p for p in problems)


def test_validate_bad_expiry_format(tmp_path):
    e = _ok_entry(tmp_path, expiry_or_review="not-a-date")
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("ISO date" in p for p in problems)


def test_validate_missing_file_path(tmp_path):
    e = _ok_entry(tmp_path, file=[{"path": "tests/parity/does_not_exist.jsonl.gz", "pointers": [{"pointer": "/itineraries/2", "sha256": "0" * 64}]}])
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("does not exist" in p for p in problems)


def test_validate_markdown_stale(tmp_path):
    entries = [_ok_entry(tmp_path)]
    ledger = _write_ledger(tmp_path, entries)
    md = tmp_path / "ledger.md"
    md.write_text("stale content", encoding="utf-8")
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("stale" in p for p in problems)


def test_validate_markdown_missing(tmp_path):
    entries = [_ok_entry(tmp_path)]
    ledger = _write_ledger(tmp_path, entries)
    _, problems = ledger_mod.validate(ledger, tmp_path / "nope.md", today=TODAY)
    assert any("does not exist" in p for p in problems)


def test_validate_empty_ledger_ok(tmp_path):
    ledger, md = _ok(tmp_path, [])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert problems == [], problems


def test_validate_accepted_sha_equals_stored_is_rejected(tmp_path):
    """The accepted sha must differ from the stored corpus value (a real diff)."""
    corpus = _write_corpus(tmp_path, CORPUS, [("G14", _stored_body())])
    stored_sha = _sha(_stored_body()["itineraries"][2])
    e = _ledger_entry(corpus, "G14", [("/itineraries/2", stored_sha)])  # == stored -> no-op
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("equals the stored corpus value" in p for p in problems)


def test_validate_pointer_does_not_resolve(tmp_path):
    corpus = _write_corpus(tmp_path, CORPUS, [("G14", _stored_body())])
    e = _ledger_entry(corpus, "G14", [("/no/such/path", _sha({"legs": [{"distance_m": 1}]}))])
    ledger, md = _ok(tmp_path, [e])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert any("does not resolve" in p for p in problems)


# --- stale check: descriptor classification (small fixtures, no router) ---
def test_is_descriptor_detects_fingerprint_body():
    assert sg._is_descriptor({"_fingerprint": "abc", "bytes": 123}) is True
    assert sg._is_descriptor({"shape": {"itineraries": 0}}) is True
    assert sg._is_descriptor({"sha256": "deadbeef"}) is True


def test_is_descriptor_false_for_route_response():
    assert sg._is_descriptor({"itineraries": [{"legs": []}], "available_modes": ["walk"]}) is False
    # a descriptor key alongside a real itinerary is not treated as a pure descriptor
    assert sg._is_descriptor({"itineraries": [], "shape": 1}) is False


def test_classify_entry_four_categories():
    replayed_real = _replayed_body()
    stored_real = _stored_body()
    changes = core.diff_responses(stored_real, replayed_real)
    accepted = _sha(replayed_real["itineraries"][2])
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", accepted)])]
    # not_comparable: descriptor with a matching shape but a different sha256
    stored_desc = {"_fingerprint": "x", "sha256": "0" * 64, "shape": sg._descriptor_signature(replayed_real)}
    assert sg.classify_entry(stored_desc, replayed_real, ledger, CORPUS, "G14")[0] == "not_comparable"
    # identical: real bodies equal
    assert sg.classify_entry(stored_real, stored_real, ledger, CORPUS, "G14")[0] == "identical"
    # covered: real diff + ledger entry (strict: pointer + sha match)
    assert sg.classify_entry(stored_real, replayed_real, ledger, CORPUS, "G14")[0] == "covered"
    # uncovered: real diff, no ledger -> the only class that fails the plain check
    assert sg.classify_entry(stored_real, replayed_real, [], CORPUS, "G99")[0] == "uncovered"


def test_split_same_id_different_files_not_duplicate(tmp_path):
    deg = _write_corpus(tmp_path, "degraded.jsonl.gz", [("G15", _stored_body())])
    live = _write_corpus(tmp_path, "live.jsonl.gz", [("G15", _stored_body())])
    accepted = _sha({"legs": [{"distance_m": 149}]})
    e1 = _ledger_entry(deg, "G15", [("/itineraries/2", accepted)], id=["G15"])
    e2 = _ledger_entry(live, "G15", [("/itineraries/2", accepted)], id=["G15"])
    ledger, md = _ok(tmp_path, [e1, e2])
    _, problems = ledger_mod.validate(ledger, md, today=TODAY)
    assert problems == [], problems


# --- the real ledger (3 entries, strict schema, G15-live PENDING) ---
def test_real_ledger_valid_three_entries_pending():
    ledger_path = REPO / "tests/parity/ledger.jsonl"
    md_path = REPO / "docs/parity-ledger.md"
    entries, problems = ledger_mod.validate(ledger_path, md_path, today=TODAY)
    assert problems == [], problems
    assert len(entries) == 3
    g15 = [e for e in entries if "G15" in e["id"]]
    assert len(g15) == 2  # degraded + live, different files -> not a duplicate
    assert "PENDING (owner to confirm)" in {e["owner_approval"] for e in g15}
    assert "Ashe, 2026-12-09" in {e["owner_approval"] for e in g15}
    g14 = [e for e in entries if "G14" in e["id"]]
    assert len(g14) == 1
    # strict schema: file items carry 'pointers' (list of {pointer, sha256}), not 'pointer'
    pointers = {p["pointer"] for f in g14[0]["file"] for p in f["pointers"]}
    assert pointers == {"/itineraries/2"}
    assert all("sha256" in p for f in g14[0]["file"] for p in f["pointers"])
    # G15-live is PENDING and covers /itineraries/1 + /itineraries/2
    g15_live = [e for e in g15 if e["owner_approval"].startswith("PENDING")]
    assert len(g15_live) == 1
    g15_live_pointers = {p["pointer"] for f in g15_live[0]["file"] for p in f["pointers"]}
    assert g15_live_pointers == {"/itineraries/1", "/itineraries/2"}


# --- step 3: the six coverage cases ---
def test_uncovered_itineraries_deleted():
    """Deleting the covered itinerary (replayed /itineraries/2 gone) is NOT covered."""
    stored = _stored_body()
    replayed = {"itineraries": stored["itineraries"][:2]}  # itin[2] deleted
    changes = core.diff_responses(stored, replayed)
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", _sha({"legs": [{"distance_m": 149}]}))])]
    assert sg.classify_entry(stored, replayed, ledger, CORPUS, "G14")[0] == "uncovered"


def test_uncovered_error_body():
    """An error body (not the route response) is NOT covered."""
    stored = _stored_body()
    replayed = {"error": "boom"}
    changes = core.diff_responses(stored, replayed)
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", _sha({"legs": [{"distance_m": 149}]}))])]
    assert sg.classify_entry(stored, replayed, ledger, CORPUS, "G14")[0] == "uncovered"


def test_uncovered_change_outside_pointer():
    """A change under /itineraries/0 (outside the /itineraries/2 pointer) is NOT covered."""
    stored = {"itineraries": [{"legs": [{"distance_m": 254}]}, {"legs": [{"distance_m": 855}]}, {"legs": [{"distance_m": 149}]}]}
    replayed = {"itineraries": [{"legs": [{"distance_m": 999}]}, {"legs": [{"distance_m": 855}]}, {"legs": [{"distance_m": 149}]}]}
    changes = core.diff_responses(stored, replayed)
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", _sha({"legs": [{"distance_m": 149}]}))])]
    assert sg.classify_entry(stored, replayed, ledger, CORPUS, "G14")[0] == "uncovered"


def test_uncovered_different_value_inside_pointer():
    """A different value inside /itineraries/2 that the ledger did not accept is NOT covered."""
    stored = _stored_body()  # itin[2]=1019
    replayed = _replayed_body(itin2=999)  # itin[2]=999 != accepted 149
    changes = core.diff_responses(stored, replayed)
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", _sha({"legs": [{"distance_m": 149}]}))])]
    assert sg.classify_entry(stored, replayed, ledger, CORPUS, "G14")[0] == "uncovered"


def test_uncovered_pending_entry():
    """A PENDING entry covers nothing, even when the pointer+sha would match."""
    stored = _stored_body()
    replayed = _replayed_body(itin2=149)
    changes = core.diff_responses(stored, replayed)
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", _sha({"legs": [{"distance_m": 149}]}))], approval="PENDING (owner to confirm)")]
    assert sg.classify_entry(stored, replayed, ledger, CORPUS, "G14")[0] == "uncovered"


def test_covered_valid_accepted_case():
    """The valid accepted case: change under the pointer AND replayed value == accepted sha AND not PENDING -> covered."""
    stored = _stored_body()
    replayed = _replayed_body(itin2=149)
    changes = core.diff_responses(stored, replayed)
    ledger = [_ledger_entry(CORPUS, "G14", [("/itineraries/2", _sha({"legs": [{"distance_m": 149}]}))])]
    assert sg.classify_entry(stored, replayed, ledger, CORPUS, "G14")[0] == "covered"