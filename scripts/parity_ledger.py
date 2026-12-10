"""Validate the parity accepted-diff ledger (JSONL canonical) and render its markdown view.

Checks (exit non-zero with a clear message on failure):
  - schema: required fields present, correct types, no unknown fields
  - duplicate coverage (same pair id + corpus file in more than one entry; a pair id may span entries for different files/builds)
  - expired review dates (expiry_or_review < today)
  - entries whose corpus file path does not exist
  - the generated markdown view is up to date with the JSONL
"""
from __future__ import annotations

import argparse
import sys
from datetime import date
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import parity_core as core  # noqa: E402

LEDGER = core.REPO_ROOT / "tests/parity/ledger.jsonl"
MARKDOWN = core.REPO_ROOT / "docs/parity-ledger.md"
REQUIRED = core.LEDGER_REQUIRED
ALLOWED = set(REQUIRED)  # strict: unknown fields are errors


def validate(
    ledger_path: str | Path = LEDGER,
    markdown_path: str | Path = MARKDOWN,
    today: date | None = None,
) -> tuple[list[dict], list[str]]:
    """Return (entries, problems). problems is empty when the ledger is valid."""
    today = today or date.today()
    problems: list[str] = []
    entries = core.load_jsonl(ledger_path)
    seen_cov: dict[tuple[str, str], int] = {}
    for i, e in enumerate(entries, 1):
        where = f"entry {i} ({e.get('id') if isinstance(e, dict) else type(e).__name__})"
        if not isinstance(e, dict):
            problems.append(f"{where}: not a JSON object")
            continue
        for f in REQUIRED:
            if f not in e:
                problems.append(f"{where}: missing required field {f!r}")
        for f in e:
            if f not in ALLOWED:
                problems.append(f"{where}: unknown field {f!r}")
        if "id" in e:
            if not (isinstance(e["id"], list) and e["id"] and all(isinstance(x, str) and x for x in e["id"])):
                problems.append(f"{where}: 'id' must be a non-empty list of strings")
            else:
                # Duplicate = the SAME (pair id, corpus file) covered by more than one
                # entry. A pair id may legitimately appear in several entries when it
                # covers different files/builds (e.g. G15 degraded vs G15 live).
                keys = set()
                for f in e.get("file") or []:
                    if isinstance(f, dict) and "path" in f:
                        for pid in e["id"]:
                            keys.add((pid, core._norm_path(f["path"])))
                for pid, path in keys:
                    if (pid, path) in seen_cov:
                        problems.append(
                            f"{where}: duplicate id {pid!r} in file {path} (also in entry {seen_cov[(pid, path)]})"
                        )
                    else:
                        seen_cov[(pid, path)] = i
        if "file" in e:
            if not (isinstance(e["file"], list) and e["file"]):
                problems.append(f"{where}: 'file' must be a non-empty list")
            else:
                for f in e["file"]:
                    if not (isinstance(f, dict) and "path" in f and "pointer" in f):
                        problems.append(f"{where}: each file entry needs 'path' and 'pointer'")
                        continue
                    _p = Path(f["path"])
                    _full = _p if _p.is_absolute() else (core.REPO_ROOT / _p)
                    if not _full.exists():
                        problems.append(f"{where}: file path does not exist: {f['path']}")
        if "pairs_affected" in e and not isinstance(e["pairs_affected"], int):
            problems.append(f"{where}: 'pairs_affected' must be an integer")
        for f in ("before", "after", "cause", "pr", "owner_approval"):
            if f in e and (not isinstance(e[f], str) or not e[f].strip()):
                problems.append(f"{where}: {f!r} must be a non-empty string")
        if "expiry_or_review" in e:
            try:
                d = date.fromisoformat(str(e["expiry_or_review"])[:10])
                if d < today:
                    problems.append(
                        f"{where}: review date {e['expiry_or_review']} is expired (before {today})"
                    )
            except ValueError:
                problems.append(f"{where}: 'expiry_or_review' must be an ISO date (YYYY-MM-DD)")
    # markdown up to date with the JSONL
    if markdown_path and Path(markdown_path).exists():
        generated = core.render_ledger_markdown(entries)  # same relative canonical as the view
        if Path(markdown_path).read_text(encoding="utf-8") != generated:
            problems.append(
                f"markdown view {markdown_path} is stale; run: python scripts/parity_ledger.py render"
            )
    elif markdown_path:
        problems.append(f"markdown view {markdown_path} does not exist")
    return entries, problems


def render(ledger_path: str | Path = LEDGER, markdown_path: str | Path = MARKDOWN) -> int:
    entries = core.load_jsonl(ledger_path)
    text = core.render_ledger_markdown(entries)  # relative canonical header (portable)
    Path(markdown_path).parent.mkdir(parents=True, exist_ok=True)
    Path(markdown_path).write_text(text, encoding="utf-8")
    print(f"wrote {markdown_path} ({len(entries)} entries)")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("command", choices=["validate", "render"], nargs="?", default="validate")
    ap.add_argument("--ledger", default=str(LEDGER))
    ap.add_argument("--markdown", default=str(MARKDOWN))
    ap.add_argument("--today", default=None, help="override today (YYYY-MM-DD) for expiry checks")
    args = ap.parse_args(argv)
    today = date.fromisoformat(args.today) if args.today else None
    if args.command == "render":
        return render(args.ledger, args.markdown)
    _, problems = validate(args.ledger, args.markdown, today=today)
    if problems:
        print(f"LEDGER INVALID: {len(problems)} problem(s)", file=sys.stderr)
        for p in problems:
            print(f"  - {p}", file=sys.stderr)
        return 1
    print(f"OK: ledger valid (schema, ids, expiry, files, markdown consistent).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())