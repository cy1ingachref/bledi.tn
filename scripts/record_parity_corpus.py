#!/usr/bin/env python3
"""R0/Q1c: record a tagged parity corpus from a running transit service.

Requests come from scripts/parity_requests.py (golden pairs, port-plan queries,
edge cases, catalog endpoints). Stores one gzip-compressed JSONL file per group
under the chosen directory (for example tests/parity/degraded or
tests/parity/live), small enough to commit. No response is fabricated: every
entry is a real HTTP request/response pair with status, headers subset and body.
The manifest records the source commit, DATA_PROFILE and the real geometry mode
read from /api/v1/health at recording time.
"""
from __future__ import annotations

import argparse
import datetime as dt
import gzip
import hashlib
import json
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

from parity_requests import PREFIX, Request, all_requests

REPO = Path(__file__).resolve().parents[1]
DEFAULT_OUT = REPO / "tests" / "parity"
USER_AGENT = "bledi-parity-recorder (+https://github.com/cy1ingachref/bledi.tn)"
FLOAT_TOLERANCE = 1e-6  # documented; shared with the comparator
# Bodies larger than this are stored as a structural fingerprint instead of the
# full payload, so the corpus stays small. The fingerprint (count + sorted
# top-level keys + raw SHA-256) still detects any semantic drift deterministically.
MAX_BODY_BYTES = 200_000


class RecordError(Exception):
    pass


def request_url(base: str, req: Request) -> str:
    _, _, _, path, params = req
    url = base.rstrip("/") + path
    if params:
        url += "?" + urllib.parse.urlencode(params)
    return url


def fetch(base: str, req: Request, *, timeout: float = 180.0,
          fetcher=None) -> dict:
    url = request_url(base, req)
    if fetcher is not None:
        status, body = fetcher(url)
    else:
        r = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        try:
            with urllib.request.urlopen(r, timeout=timeout) as resp:
                status, body = resp.status, resp.read()
        except urllib.error.HTTPError as exc:
            if exc.code == 429 and timeout:  # wait out the fixed-window backstop
                retry_after = int(exc.headers.get("Retry-After") or 5)
                time.sleep(min(retry_after, 65) + 1)
                r2 = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
                with urllib.request.urlopen(r2, timeout=timeout) as resp2:
                    status, body = resp2.status, resp2.read()
            else:
                status, body = exc.code, exc.read()
        except (urllib.error.URLError, TimeoutError) as exc:
            raise RecordError(f"{type(exc).__name__} for {url}: {exc}") from exc
    digest = hashlib.sha256(body).hexdigest()
    if len(body) > MAX_BODY_BYTES:
        # Large static geometry payloads: keep a deterministic fingerprint.
        try:
            head = json.loads(body.decode("utf-8"))
            if isinstance(head, dict):
                shape = {"keys": sorted(head.keys()),
                         "counts": {k: len(v) for k, v in head.items()
                                    if isinstance(v, (list, dict))}}
            elif isinstance(head, list):
                shape = {"length": len(head)}
            else:
                shape = {}
        except (UnicodeDecodeError, json.JSONDecodeError):
            shape = {}
        parsed = {"_fingerprint": True, "bytes": len(body), "sha256": digest,
                  "shape": shape}
    else:
        try:
            parsed = json.loads(body.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            parsed = body.decode("utf-8", "replace")
    return {
        "status": status,
        "body": parsed,
        "body_sha256": digest,
        "body_fingerprinted": len(body) > MAX_BODY_BYTES,
    }


def git_sha() -> str:
    """The source commit the corpus was recorded from (not the later commit storing it)."""
    try:
        return subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=REPO, text=True,
        ).strip()
    except (OSError, subprocess.CalledProcessError) as exc:
        raise RecordError(f"cannot read the source commit SHA: {exc}") from exc


def geometry_status(base: str, *, fetcher=None, timeout: float = 180.0) -> dict:
    """Read the real graph status from the service being recorded.

    Never infer it from local files: the corpus can be recorded against a
    container without the mounted road graph even when the host has it. The
    injected fetcher keeps tests hermetic (no DNS, no live service).
    """
    url = base.rstrip("/") + "/api/v1/health"
    if fetcher is not None:
        _, body = fetcher(url)
    else:
        r = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(r, timeout=timeout) as resp:
            body = resp.read()
    health = json.loads(body.decode("utf-8"))
    if "geometry_mode" not in health or "road_graph" not in health:
        raise RecordError(
            "health response has no geometry fields; record against an updated "
            "transit service so the corpus mode is real, not guessed"
        )
    return {
        "mode": health["geometry_mode"],
        "road_graph": health["road_graph"],
        "rail_graph": health.get("rail_graph", "unknown"),
    }


def record(base: str, out_dir: Path, *, requests=None, fetcher=None,
           geometry: dict | None = None, commit_sha: str | None = None,
           data_profile: str = "legacy", delay: float = 0.0) -> dict:
    reqs = requests if requests is not None else all_requests()
    # Explicit metadata is for hermetic tests; real recording always reads the
    # health of the service it records and the current git commit.
    if geometry is None:
        geometry = geometry_status(base, fetcher=fetcher)
    if commit_sha is None:
        commit_sha = git_sha()
    out_dir.mkdir(parents=True, exist_ok=True)
    groups: dict[str, list[dict]] = {}
    started = time.perf_counter()
    for i, (group, req_id, method, path, params) in enumerate(reqs):
        if i and delay:
            time.sleep(delay)  # stay under the gateway rate limiter when needed
        t0 = time.perf_counter()
        result = fetch(base, (group, req_id, method, path, params), fetcher=fetcher)
        elapsed = time.perf_counter() - t0
        entry = {
            "id": req_id, "group": group, "method": method, "path": path,
            "params": params, "elapsed_s": round(elapsed, 4), **result,
        }
        groups.setdefault(group, []).append(entry)
        print(f"[{len(groups):02d}] {req_id}: {result['status']} {elapsed:.3f}s")
    files = []
    for group, entries in groups.items():
        safe = group.replace(":", "_").replace("/", "_")
        path = out_dir / f"corpus_{safe}.jsonl.gz"
        payload = "".join(json.dumps(e, ensure_ascii=False, sort_keys=True) + "\n"
                          for e in entries)
        path.write_bytes(gzip.compress(payload.encode("utf-8"), mtime=0))
        try:
            files.append(str(path.relative_to(REPO)))
        except ValueError:
            files.append(str(path))
    manifest = {
        "recorded_at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "commit_sha": commit_sha,
        "data_profile": data_profile,
        "base_url": base,
        "user_agent": USER_AGENT,
        "float_tolerance": FLOAT_TOLERANCE,
        "geometry": geometry,
        "request_count": len(reqs),
        "elapsed_s": round(time.perf_counter() - started, 2),
        "files": files,
    }
    (out_dir / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return manifest


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--base-url", required=True)
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT)
    ap.add_argument("--delay", type=float, default=0.0,
                    help="seconds between requests (use >=0.12 behind nginx 10r/s)")
    ap.add_argument("--commit-sha", default=None,
                    help="source commit (default: git rev-parse HEAD)")
    ap.add_argument("--data-profile", default="legacy",
                    help="DATA_PROFILE the recorded service runs with")
    args = ap.parse_args(argv)
    try:
        m = record(args.base_url, args.out, delay=args.delay,
                   commit_sha=args.commit_sha, data_profile=args.data_profile)
    except RecordError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2
    print(
        f"recorded {m['request_count']} requests into {args.out} "
        f"(geometry mode: {m['geometry']['mode']})"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
