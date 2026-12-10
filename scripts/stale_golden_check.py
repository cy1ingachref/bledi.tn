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


def check_build(build: str, corpus_path: Path, ledger, report_only: bool) -> tuple[int, int, int, list[str]]:
    """Replay one build's corpus group. Returns (identical, covered, uncovered, lines)."""
    road_missing = build == "degraded"
    client = _client(road_missing)
    entries = [e for e in core.load_corpus(corpus_path) if e.get("group") == "golden"] if corpus_path.name == "corpus_golden.jsonl.gz" else core.load_corpus(corpus_path)
    identical = covered = uncovered = 0
    lines: list[str] = []
    try:
        for e in entries:
            replayed = _replay(client, e)
            changes = core.diff_responses(e.get("body"), replayed)
            if not changes:
                identical += 1
                continue
            entry = core.ledger_covers(ledger, corpus_path, e["id"])
            if entry is not None:
                covered += 1
                shown = "; ".join(f"{c['path']}: {c['before']} -> {c['after']}" for c in changes[:4])
                lines.append(f"  {e['id']}: COVERED by ledger entry {entry.get('id')} ({len(changes)} changed field(s)); {shown}")
            else:
                uncovered += 1
                shown = "; ".join(f"{c['path']}: {c['before']} -> {c['after']}" for c in changes[:4])
                lines.append(f"  {e['id']}: DIFFERS NOT COVERED ({len(changes)} changed field(s)); {shown}")
    finally:
        client.__exit__(None, None, None)
    return identical, covered, uncovered, lines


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
    total_id = total_cov = total_unc = 0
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
        ident, cov, unc, lines = check_build(build, corpus_path, ledger, args.report_only)
        total_id += ident
        total_cov += cov
        total_unc += unc
        uncovered_any = uncovered_any or unc > 0
        print(f"  pairs: {ident} identical, {cov} differs-but-covered, {unc} differs-not-covered")
        for line in lines:
            print(line)

    elapsed = time.time() - t0
    print(
        f"\nSUMMARY: {total_id} identical, {total_cov} covered-by-ledger, "
        f"{total_unc} not-covered across {args.builds}  ({elapsed:.1f}s)"
    )
    if uncovered_any and not args.report_only:
        print("RESULT: FAIL — diffs not covered by the ledger (new regressions / need ledger entries).", file=sys.stderr)
        return 1
    print("RESULT: PASS" + (" (report-only)" if args.report_only else ""))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())