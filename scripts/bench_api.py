#!/usr/bin/env python3
"""R0: benchmark any running transit base URL (cold + warm p50/p90/p99).

- Startup time and RSS are measured only for a locally launched service
  (`--start-command`), using /health readiness polling. For a remote base URL
  they are reported as null rather than guessed.
- Per endpoint: one cold call (fresh process/first query), then N warm calls.
- Percentiles use the nearest-rank definition; report raw samples count.
"""
from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import shlex
import statistics
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

from parity_requests import Request, all_requests

REPO = Path(__file__).resolve().parents[1]
USER_AGENT = "bledi-benchmark (+https://github.com/cy1ingachref/bledi.tn)"


def pct(values: list[float], p: float) -> float:
    if not values:
        return float("nan")
    s = sorted(values)
    k = max(0, math.ceil(p / 100.0 * len(s)) - 1)
    return s[k]


def call(base: str, req: Request, *, timeout: float = 180.0) -> tuple[float, int]:
    from record_parity_corpus import request_url
    url = request_url(base, req)
    r = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    t0 = time.perf_counter()
    try:
        with urllib.request.urlopen(r, timeout=timeout) as resp:
            resp.read()
            status = resp.status
    except urllib.error.HTTPError as exc:
        exc.read()
        status = exc.code
    return time.perf_counter() - t0, status


def wait_health(base: str, timeout_s: float) -> None:
    url = base.rstrip("/") + "/api/v1/health"
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=3) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise RuntimeError(f"service at {base} not healthy within {timeout_s}s")


def rss_mb(pid: int) -> float | None:
    """Best-effort RSS via /proc (Linux) or ps (macOS); None elsewhere."""
    try:
        if sys.platform.startswith("linux"):
            for line in Path(f"/proc/{pid}/status").read_text().splitlines():
                if line.startswith("VmRSS:"):
                    return int(line.split()[1]) / 1024.0
        if sys.platform == "darwin":
            out = subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)])
            return int(out.strip()) / 1024.0
    except Exception:
        pass
    return None


def summarize(samples: list[float]) -> dict:
    return {
        "n": len(samples),
        "p50_s": round(pct(samples, 50), 4),
        "p90_s": round(pct(samples, 90), 4),
        "p99_s": round(pct(samples, 99), 4),
        "min_s": round(min(samples), 4) if samples else None,
        "mean_s": round(statistics.fmean(samples), 4) if samples else None,
    }


def bench(base: str, *, warm_n: int, requests) -> dict:
    results: dict[str, dict] = {}
    for group, req_id, method, path, params in requests:
        cold, status = call(base, (group, req_id, method, path, params))
        warm = [call(base, (group, req_id, method, path, params))[0]
                for _ in range(warm_n)]
        results[req_id] = {
            "group": group, "path": path, "status": status,
            "cold_s": round(cold, 4),
            "warm": summarize(warm),
        }
        print(f"{req_id}: cold {cold:.3f}s warm p50 {results[req_id]['warm']['p50_s']:.3f}s")
    return results


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-url", default=None,
                    help="already-running service, e.g. http://localhost:8080")
    ap.add_argument("--start-command", default=None,
                    help="local command to launch the service (for startup/RSS)")
    ap.add_argument("--warm-n", type=int, default=10)
    ap.add_argument("--out", type=Path, default=None)
    ap.add_argument("--group", default=None, help="only benchmark one request group")
    args = ap.parse_args(argv)
    if not args.base_url and not args.start_command:
        ap.error("provide --base-url or --start-command")

    proc = None
    if args.start_command:
        t0 = time.perf_counter()
        proc = subprocess.Popen(shlex.split(args.start_command))  # no shell
        try:
            wait_health(args.base_url or "http://127.0.0.1:8000", 120)
        except RuntimeError as exc:
            print(f"ERROR: {exc}", file=sys.stderr)
            proc.terminate()
            return 2
        startup_s = round(time.perf_counter() - t0, 3)
    else:
        startup_s = None

    reqs = all_requests()
    if args.group:
        reqs = [r for r in reqs if r[0] == args.group or r[0].startswith(args.group)]
    try:
        results = bench(args.base_url or "http://127.0.0.1:8000",
                        warm_n=args.warm_n, requests=reqs)
    finally:
        if proc is not None:
            proc.terminate()
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()

    report = {
        "measured_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "base_url": args.base_url or "http://127.0.0.1:8000",
        "startup_s": startup_s,
        "rss_mb": rss_mb(proc.pid) if proc else None,
        "warm_n": args.warm_n,
        "endpoints": results,
    }
    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
