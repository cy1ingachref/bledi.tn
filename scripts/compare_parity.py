#!/usr/bin/env python3
"""R0/Q1c: replay a recorded parity corpus against a second base URL.

Structural comparison: dict key order is ignored; list order is preserved;
floats compare with an explicit relative/absolute tolerance (default 1e-6,
matching scripts/record_parity_corpus.py). Output counts: identical,
accepted-diff, regression. A regression is any status change, any new/missing
key, any changed non-float scalar, a list length change, or a float outside
tolerance in a field that is not in the accepted-diff allowlist.

For a corpus tagged `geometry.mode: "live"`, polylines are compared by their
ENDPOINTS (exact, within the float tolerance) and PATH LENGTH (relative
tolerance 1%), not point-by-point. A different intermediate vertex sequence
that keeps both endpoints and the length is an accepted, classified diff: live
road routing legitimately resamples a path. Endpoint or length drift is a
regression. Every difference is classified in the report (`diff_classes`).

Fingerprinted large payloads (map roads/overlays/rail/network) are compared by
their parsed shape/counts; the raw SHA-256 is a HINT only, because JSON
serialisation of equal data may differ byte-for-byte.

Accepted diffs are semantic, not hand-waving: only volatile/provenance fields
may differ, and they are listed in ACCEPTED_DIFF_PATHS with a reason.
"""
from __future__ import annotations

import argparse
import gzip
import json
import math
import sys
from collections import Counter
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

from parity_requests import Request
from record_parity_corpus import USER_AGENT, fetch, request_url

REPO = Path(__file__).resolve().parents[1]
DEFAULT_CORPUS = REPO / "tests" / "parity"
FLOAT_TOLERANCE = 1e-6
# Live geometry: endpoints must match exactly (within FLOAT_TOLERANCE) and the
# polyline length may drift by at most 1%. Intermediate vertices are NOT
# compared point-by-point in live mode.
PATH_LENGTH_TOLERANCE = 0.01
EARTH_RADIUS_M = 6_371_008.8
# Scalars derived from the routed path. In live mode they inherit the same 1%
# tolerance as the path length; a 0.1 s rounding drift from a resampled path is
# not a routing regression.
GEOMETRY_DERIVED_FIELDS = frozenset(
    {"time_seconds", "duration_s", "distance_m", "straight_m"})
# Volatile measurement fields are excluded before comparison: timing varies
# per run and the raw-byte hash is not a semantic response field. They are not
# counted as accepted diffs either (an accepted diff is a semantic, explained
# difference).
VOLATILE_FIELDS = frozenset({"elapsed_s", "body_sha256"})
# Semantic fields allowed to differ, with reasons recorded in decision 0004.
ACCEPTED_DIFF_PATHS = frozenset()


def load_corpus(corpus_dir: Path) -> tuple[list[dict], dict]:
    manifest = json.loads((corpus_dir / "manifest.json").read_text(encoding="utf-8"))
    entries: list[dict] = []
    for rel in manifest["files"]:
        path = Path(rel)
        if not path.is_absolute():
            path = REPO / rel if (REPO / rel).exists() else corpus_dir / rel
        with gzip.open(path, "rt", encoding="utf-8") as fh:
            entries.extend(json.loads(line) for line in fh if line.strip())
    return entries, manifest


def close(a: float, b: float, tol: float) -> bool:
    return math.isclose(a, b, rel_tol=tol, abs_tol=tol)


def is_polyline(value: Any) -> bool:
    """A list of at least two [lat, lon] points (the shape used in responses)."""
    return (
        isinstance(value, list) and len(value) >= 2
        and all(
            isinstance(p, (list, tuple)) and len(p) >= 2
            and all(isinstance(x, (int, float)) and not isinstance(x, bool)
                    for x in p[:2])
            for p in value
        )
    )


def path_length_m(points: list) -> float:
    """Great-circle length of a [[lat, lon], ...] polyline in metres."""
    total = 0.0
    for (lat1, lon1), (lat2, lon2) in zip(points, points[1:]):
        p1, p2 = math.radians(float(lat1)), math.radians(float(lat2))
        dphi = p2 - p1
        dlam = math.radians(float(lon2) - float(lon1))
        h = math.sin(dphi / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dlam / 2) ** 2
        total += 2 * EARTH_RADIUS_M * math.asin(math.sqrt(h))
    return total


def diff_class(message: str) -> str:
    """Classify a difference message for the report's diff_classes tally."""
    for name in ("endpoint_mismatch", "path_length_drift",
                 "intermediate_points_differ", "geometry-derived", "sha256 hint",
                 "missing on one side", "list length"):
        if name in message:
            return name
    return "structural"


def compare(a: Any, b: Any, tol: float, path: str = "",
            geometry_mode: str = "degraded") -> tuple[list[str], list[str]]:
    """Return (regressions, accepted_diffs) as human-readable paths."""
    regressions: list[str] = []
    accepted: list[str] = []
    # Live geometry: endpoints exact (within tol), length within 1%. A
    # different set of intermediate vertices is reported, not rejected.
    if geometry_mode == "live" and is_polyline(a) and is_polyline(b):
        ends_ok = all(
            close(float(x), float(y), tol)
            for start_a, start_b in ((a[0], b[0]), (a[-1], b[-1]))
            for x, y in zip(start_a[:2], start_b[:2])
        )
        if not ends_ok:
            regressions.append(
                f"geometry.endpoint_mismatch: {path} {a[0]}->{a[-1]} vs {b[0]}->{b[-1]}")
            return regressions, accepted
        len_a, len_b = path_length_m(a), path_length_m(b)
        if not close(len_a, len_b, PATH_LENGTH_TOLERANCE):
            regressions.append(
                f"geometry.path_length_drift: {path} {len_a:.1f}m vs {len_b:.1f}m "
                f"(tol {PATH_LENGTH_TOLERANCE:.0%})")
            return regressions, accepted
        if len(a) != len(b) or any(x != y for x, y in zip(a, b)):
            accepted.append(
                f"geometry.intermediate_points_differ: {path} {len(a)} vs {len(b)} "
                f"points; endpoints and {len_a:.1f}m length match")
        return regressions, accepted
    # Fingerprinted large payloads (map roads/overlays/rail/network): the raw
    # SHA-256 is a HINT only — JSON serialisation of equal data may differ
    # byte-for-byte (key order, whitespace, float formatting). Compare the
    # parsed shape/counts instead; a differing hash is reported, not counted.
    if (isinstance(a, dict) and isinstance(b, dict)
            and a.get("_fingerprint") and b.get("_fingerprint")):
        sa, sb = a.get("shape", {}), b.get("shape", {})
        # Key order in a parsed object is never semantic.
        if isinstance(sa, dict) and isinstance(sb, dict):
            sa = dict(sa, keys=sorted(sa.get("keys", [])))
            sb = dict(sb, keys=sorted(sb.get("keys", [])))
        r, _ = compare(sa, sb, tol,
                       f"{path}.shape" if path else "shape", geometry_mode)
        regressions += r
        if a.get("sha256") != b.get("sha256"):
            accepted.append(
                f"{path}.sha256 hint differs ({str(a.get('sha256'))[:12]} != "
                f"{str(b.get('sha256'))[:12]}); shape compared")
        return regressions, accepted
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(set(a) | set(b)):
            child = f"{path}.{key}" if path else key
            if key not in a or key not in b:
                (accepted if child.split(".")[-1] in ACCEPTED_DIFF_PATHS else regressions).append(
                    f"{child}: missing on one side")
                continue
            r, acc = compare(a[key], b[key], tol, child, geometry_mode)
            regressions += r
            accepted += acc
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            regressions.append(f"{path}: list length {len(a)} != {len(b)}")
        else:
            for i, (x, y) in enumerate(zip(a, b)):
                r, acc = compare(x, y, tol, f"{path}[{i}]", geometry_mode)
                regressions += r
                accepted += acc
    elif isinstance(a, bool) or isinstance(b, bool):
        if a != b:
            regressions.append(f"{path}: {a!r} != {b!r}")
    elif isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if not close(float(a), float(b), tol):
            field = path.split(".")[-1]
            if (geometry_mode == "live" and field in GEOMETRY_DERIVED_FIELDS
                    and close(float(a), float(b), PATH_LENGTH_TOLERANCE)):
                accepted.append(
                    f"{path}: {a} != {b} (geometry-derived, within "
                    f"{PATH_LENGTH_TOLERANCE:.0%})")
            elif field in ACCEPTED_DIFF_PATHS:
                accepted.append(f"{path}: {a} != {b}")
            else:
                regressions.append(f"{path}: {a} != {b} (tol {tol})")
    elif a != b:
        if path.split(".")[-1] in ACCEPTED_DIFF_PATHS:
            accepted.append(f"{path}: {a!r} != {b!r}")
        else:
            regressions.append(f"{path}: {a!r} != {b!r}")
    return regressions, accepted


def replay(base: str, entries: list[dict], *, delay: float = 0.0,
           fetcher=None) -> list[dict]:
    out = []
    for i, e in enumerate(entries):
        if i and delay:
            import time
            time.sleep(delay)
        req = (e["group"], e["id"], e["method"], e["path"], e["params"])
        out.append({"id": e["id"], "group": e["group"], "method": e["method"],
                    "path": e["path"], "params": e["params"],
                    **fetch(base, req, fetcher=fetcher)})
    return out


def strip_volatile(e: dict) -> dict:
    return {k: v for k, v in e.items() if k not in VOLATILE_FIELDS}


def compare_corpora(recorded: list[dict], replayed: list[dict], tol: float,
                    geometry_mode: str = "degraded") -> dict:
    by_id = {e["id"]: e for e in replayed}
    identical = accepted_diff = regressions = 0
    details: list[dict] = []
    class_counts: Counter[str] = Counter()
    for raw in recorded:
        e = strip_volatile(raw)
        other_raw = by_id.get(e["id"])
        if other_raw is None:
            regressions += 1
            details.append({"id": e["id"], "regressions": ["missing in replay"]})
            continue
        other = strip_volatile(other_raw)
        r, acc = compare(e, other, tol, geometry_mode=geometry_mode)
        if r:
            regressions += 1
            details.append({"id": e["id"], "regressions": r[:10], "accepted": acc[:10]})
        elif acc:
            accepted_diff += 1
            details.append({"id": e["id"], "accepted": acc[:10]})
        else:
            identical += 1
    for detail in details:
        classes = sorted({diff_class(m) for m in
                          detail.get("regressions", []) + detail.get("accepted", [])})
        detail["classes"] = classes
        class_counts.update(classes)
    return {
        "identical": identical, "accepted_diff": accepted_diff,
        "regressions": regressions, "details": details,
        "class_counts": dict(sorted(class_counts.items())),
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-url", required=True)
    ap.add_argument("--corpus", type=Path, default=DEFAULT_CORPUS)
    ap.add_argument("--tolerance", type=float, default=FLOAT_TOLERANCE,
                    help=f"relative+absolute float tolerance (default {FLOAT_TOLERANCE})")
    ap.add_argument("--delay", type=float, default=0.0)
    ap.add_argument("--out", type=Path, default=None)
    ap.add_argument("--geometry-mode", choices=("degraded", "live"), default=None,
                    help="override the mode tagged in the corpus manifest")
    args = ap.parse_args(argv)
    entries, manifest = load_corpus(args.corpus)
    geometry_mode = args.geometry_mode or manifest.get("geometry", {}).get("mode", "degraded")
    replayed = replay(args.base_url, entries, delay=args.delay)
    result = compare_corpora(entries, replayed, args.tolerance, geometry_mode)
    report = {
        "compared_at": manifest["recorded_at"],
        "source_commit_sha": manifest.get("commit_sha"),
        "data_profile": manifest.get("data_profile"),
        "geometry_mode": geometry_mode,
        "second_base_url": args.base_url,
        "tolerance": args.tolerance,
        "path_length_tolerance": PATH_LENGTH_TOLERANCE if geometry_mode == "live" else None,
        "volatile_fields_excluded": sorted(VOLATILE_FIELDS),
        "accepted_diff_paths": sorted(ACCEPTED_DIFF_PATHS),
        "counts": {k: result[k] for k in ("identical", "accepted_diff", "regressions")},
        "diff_classes": result["class_counts"],
        "details": result["details"],
    }
    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
    print(json.dumps(report["counts"], indent=2))
    return 1 if result["regressions"] else 0


if __name__ == "__main__":
    sys.exit(main())
