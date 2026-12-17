#!/usr/bin/env python3
"""Replay the parity request list against two running transit services.

Used by `.github/workflows/http-parity.yml` to compare current Python and Rust
HTTP bodies without relying on the stale recorded corpus. Both services must be
running in the same geometry profile (the workflow uses degraded: road graph
absent, rail graph and road overlay present).
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / "scripts"))

from compare_parity import compare_corpora  # noqa: E402
from parity_requests import all_requests  # noqa: E402
from record_parity_corpus import fetch  # noqa: E402


def replay(base: str, requests: list[tuple]) -> list[dict]:
    out = []
    for group, req_id, method, path, params in requests:
        req = (group, req_id, method, path, params)
        out.append({"id": req_id, "group": group, "method": method, "path": path,
                    "params": params, **fetch(base, req)})
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--python-url", required=True)
    ap.add_argument("--rust-url", required=True)
    ap.add_argument("--ids", nargs="*", default=None,
                    help="only replay these request ids (default: all 93)")
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args(argv)

    requests = all_requests()
    if args.ids:
        wanted = set(args.ids)
        requests = [req for req in requests if req[1] in wanted]
        missing = wanted - {req[1] for req in requests}
        if missing:
            ap.error(f"unknown request ids: {sorted(missing)}")

    python = replay(args.python_url, requests)
    rust = replay(args.rust_url, requests)
    result = compare_corpora(python, rust, 1e-6, "degraded")
    report = {
        "python_url": args.python_url,
        "rust_url": args.rust_url,
        "request_count": len(requests),
        "geometry_mode": "degraded",
        "counts": {k: result[k] for k in ("identical", "accepted_diff", "regressions")},
        "diff_classes": result["class_counts"],
        "details": result["details"],
    }
    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
    print(report["counts"])
    return 1 if result["regressions"] else 0


if __name__ == "__main__":
    sys.exit(main())
