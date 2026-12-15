"""Validate the parity accepted-diff ledger (JSONL canonical) and render its markdown view.

Checks (exit non-zero with a clear message on failure):
  - schema: required fields present, correct types, no unknown fields
  - strict file items: 'path' + 'pointers' (non-empty list of {pointer, sha256});
    sha256 is 64-hex, pointer is a JSON pointer, it resolves in the corpus for the
    entry's id, and the accepted sha256 differs from the stored corpus value (a real
    diff must be accepted, not a no-op)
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

_CORPUS_CACHE: dict[str, list[dict]] = {}


def _load_corpus_cached(path: str | Path) -> list[dict]:
    key = core._norm_path(path)
    if key not in _CORPUS_CACHE:
        _CORPUS_CACHE[key] = core.load_corpus(core.REPO_ROOT / key)
    return _CORPUS_CACHE[key]


def _check_file_item_strict(f: dict, entry_id: list[str], where: str, problems: list[str]) -> None:
    """Validate one strict file item and pin its accepted values against the corpus.

    'pointers' is a non-empty list of {pointer, sha256}; the pointer must resolve in
    the corpus for the entry's id, and the accepted sha256 must differ from the stored
    corpus value (so the entry really pins a changed value, not a no-op).
    """
    if not (isinstance(f, dict) and "path" in f and "pointers" in f):
        problems.append(f"{where}: each file entry needs 'path' and 'pointers' (list of {{pointer, sha256}})")
        return
    pointers = f["pointers"]
    if not (isinstance(pointers, list) and pointers):
        problems.append(f"{where}: 'pointers' must be a non-empty list")
        return
    full = Path(f["path"])
    if not full.is_absolute():
        full = core.REPO_ROOT / full
    if not full.exists():
        problems.append(f"{where}: file path does not exist: {f['path']}")
        return
    try:
        corpus = _load_corpus_cached(f["path"])
    except Exception as exc:  # noqa: BLE001
        problems.append(f"{where}: cannot load corpus {f['path']}: {exc}")
        return
    bodies = [e.get("body") for e in corpus if e.get("id") in set(entry_id) and "body" in e]
    if not bodies:
        problems.append(f"{where}: no corpus entry with id {entry_id!r} in {f['path']}")
        return
    for p in pointers:
        if not (isinstance(p, dict) and "pointer" in p and "sha256" in p):
            problems.append(f"{where}: each pointer needs 'pointer' and 'sha256'")
            continue
        ptr = p["pointer"]
        sha = str(p["sha256"])
        if not (isinstance(ptr, str) and ptr.startswith("/")):
            problems.append(f"{where}: pointer must be a JSON pointer string starting with '/' (got {ptr!r})")
            continue
        if not (len(sha) == 64 and all(c in "0123456789abcdef" for c in sha.lower())):
            problems.append(f"{where}: sha256 must be a 64-char hex string (got {sha!r})")
            continue
        resolved_any = False
        sha_matches_stored = False
        for body in bodies:
            try:
                val = core.resolve_json_pointer(body, ptr)
            except (KeyError, IndexError, ValueError, TypeError):
                continue
            resolved_any = True
            if core.canonical_sha256(val) == sha:
                sha_matches_stored = True
                break
        if not resolved_any:
            problems.append(f"{where}: pointer {ptr!r} does not resolve in corpus {f['path']} for id {entry_id!r}")
        elif sha_matches_stored:
            problems.append(
                f"{where}: accepted sha256 for {ptr!r} equals the stored corpus value "
                f"(no real diff is accepted; the ledger must pin a changed value)"
            )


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
                    _check_file_item_strict(f, e.get("id") or [], where, problems)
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
    print(f"OK: ledger valid (schema, strict pointers/corpus pinning, ids, expiry, files, markdown consistent).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())