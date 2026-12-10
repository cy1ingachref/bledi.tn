"""Stale-golden check (ADR 0006 section 4, implemented for phase 1).

Replays a corpus group against the CURRENT Python router in both builds
(degraded: road missing; live: road loaded), decodes the stored corpus (not gzip
bytes), and prints a diff report per pair: identical / differs (with the changed
fields) / covered by a ledger entry.

Exit code rule per ADR: non-zero ONLY for diffs NOT covered by the ledger.
`--report-only` forces exit 0 (report only). Never writes to tests/parity or any
tracked file (read-only; prints to stdout).
"""
from __future__ import annotations

import argparse
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import parity_core as core  # noqa: E402

LEDGER = core.REPO_ROOT / "tests/parity/ledger.jsonl"
GROUP_FILE = {
    "golden": "corpus_golden.jsonl.gz",
    "measured": "corpus_measured.jsonl.gz",
}

# Recorded bodies that are metadata/descriptors instead of the route/plan response.
DESCRIPTOR_KEYS = ("_fingerprint", "bytes", "sha256", "shape")


def _is_descriptor(body) -> bool:
    """True when a stored body is a descriptor (fingerprint/bytes/sha256/shape)
    and not the actual route/plan response (no 'itineraries'). Such a pair cannot
    be diffed and is reported 'not comparable (fingerprint only)'."""
    return (
        isinstance(body, dict)
        and "itineraries" not in body
        and any(k in body for k in DESCRIPTOR_KEYS)
    )


def classify_entry(stored_body, replayed, ledger, corpus_path, pair_id):
    """Classify one stored/replayed pair. Returns (class, changes).

    class is one of: identical, covered, uncovered, not_comparable.
    A descriptor stored body is not_comparable (never a regression); a real diff
    is covered when a ledger entry covers (corpus_path, pair_id), else uncovered.
    """
    if _is_descriptor(stored_body):
        return "not_comparable", []
    changes = core.diff_responses(stored_body, replayed)
    if not changes:
        return "identical", changes
    if core.ledger_covers(ledger, corpus_path, pair_id) is not None:
        return "covered", changes
    return "uncovered", changes


def _client(road_missing: bool):
    from fastapi.testclient import TestClient

    from bledi_transit.main import Config, create_app

    if road_missing:
        os.environ["ROAD_GRAPH_PATH"] = "/nonexistent/road_graph.npz"
    else:
        os.environ.pop("ROAD_GRAPH_PATH", None)
    os.environ.pop("RAIL_GRAPH_PATH", None)
    client = TestClient(create_app(Config.from_env()))
    client.__enter__()
    return client


def _replay(client, entry):
    resp = client.request(entry.get("method", "GET"), entry["path"], params=entry.get("params") or {})
    return resp.json() if resp.headers.get("content-type", "").startswith("application/json") else resp.text


def check_build(build: str, corpus_path: Path, ledger, report_only: bool) -> tuple[int, int, int, int, list[str]]:
    """Replay one build's corpus group.

    Returns (identical, covered, uncovered, not_comparable, lines).
    """
    road_missing = build == "degraded"
    client = _client(road_missing)
    entries = [e for e in core.load_corpus(corpus_path) if e.get("group") == "golden"] if corpus_path.name == "corpus_golden.jsonl.gz" else core.load_corpus(corpus_path)
    identical = covered = uncovered = not_comparable = 0
    lines: list[str] = []
    try:
        for e in entries:
            pair_id = e["id"]
            replayed = _replay(client, e)
            kind, changes = classify_entry(e.get("body"), replayed, ledger, corpus_path, pair_id)
            if kind == "identical":
                identical += 1
                continue
            shown = "; ".join(f"{c['path']}: {c['before']} -> {c['after']}" for c in changes[:4])
            if kind == "not_comparable":
                not_comparable += 1
                lines.append(f"  {pair_id}: NOT COMPARABLE (fingerprint only; stored body is a descriptor, not the route/plan response)")
            elif kind == "covered":
                covered += 1
                lines.append(f"  {pair_id}: COVERED by ledger ({len(changes)} changed field(s)); {shown}")
            else:  # uncovered
                uncovered += 1
                lines.append(f"  {pair_id}: DIFFERS NOT COVERED ({len(changes)} changed field(s)); {shown}")
    finally:
        client.__exit__(None, None, None)
    return identical, covered, uncovered, not_comparable, lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--group", default="golden")
    ap.add_argument("--degraded-corpus", default=str(core.REPO_ROOT / "tests/parity/degraded/corpus_golden.jsonl.gz"))
    ap.add_argument("--live-corpus", default=str(core.REPO_ROOT / "tests/parity/live/corpus_golden.jsonl.gz"))
    ap.add_argument("--ledger", default=str(LEDGER))
    ap.add_argument("--report-only", action="store_true", help="always exit 0; never fail on uncovered diffs")
    ap.add_argument("--builds", default="degraded,live")
    args = ap.parse_args(argv)

    ledger = core.load_jsonl(args.ledger)
    t0 = time.time()
    print(f"stale-golden check: group={args.group} builds={args.builds} ledger={args.ledger}")
    total_id = total_cov = total_unc = total_nc = 0
    uncovered_any = False
    for build in args.builds.split(","):
        build = build.strip()
        corpus = args.degraded_corpus if build == "degraded" else args.live_corpus
        corpus_path = Path(corpus)
        if not corpus_path.exists():
            print(f"[{build}] corpus missing: {corpus_path}", file=sys.stderr)
            total_unc += 1
            uncovered_any = True
            continue
        print(f"\n=== build: {build} (road {'missing' if build == 'degraded' else 'loaded'}) ===")
        ident, cov, unc, nc, lines = check_build(build, corpus_path, ledger, args.report_only)
        total_id += ident
        total_cov += cov
        total_unc += unc
        total_nc += nc
        uncovered_any = uncovered_any or unc > 0
        print(f"  pairs: {ident} identical, {cov} differs-covered, {unc} differs-uncovered, {nc} not-comparable")
        for line in lines:
            print(line)

    elapsed = time.time() - t0
    print(
        f"\nSUMMARY (4 counts): {total_id} identical | {total_cov} differs-covered | "
        f"{total_unc} differs-uncovered | {total_nc} not-comparable  ({elapsed:.1f}s)"
    )
    if uncovered_any and not args.report_only:
        print("RESULT: FAIL - real diffs not covered by the ledger (new regressions / need ledger entries).", file=sys.stderr)
        return 1
    print("RESULT: PASS" + (" (report-only)" if args.report_only else ""))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())