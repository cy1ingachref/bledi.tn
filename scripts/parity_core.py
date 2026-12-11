"""Pure logic for the parity accepted-diff ledger and the stale-golden check.

No network, no road_graph, no I/O beyond the paths passed in, so it is unit-testable
with small fixtures. The ledger JSONL is canonical; the markdown view is generated.

Strict coverage (ledger_covers): a diff is covered only if (a) every changed path is
under one of the entry's pointers for that corpus file, and (b) the replayed value at
each pointer matches the accepted sha256 (canonical JSON) stored in that file item.
An entry with owner_approval starting "PENDING" covers nothing.
"""
from __future__ import annotations

import gzip
import hashlib
import json
import re
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent

# Fields the ADR 0006 section 3 defines. Strict schema: missing = error, unknown = error.
LEDGER_REQUIRED = (
    "id",
    "file",
    "pairs_affected",
    "before",
    "after",
    "cause",
    "pr",
    "owner_approval",
    "expiry_or_review",
)


def load_jsonl(path: str | Path) -> list[dict[str, Any]]:
    """Read a JSONL file (optionally .gz) into a list of objects."""
    p = Path(path)
    opener = gzip.open if p.suffix == ".gz" else open
    with opener(p, "rt", encoding="utf-8") as fh:
        return [json.loads(line) for line in fh if line.strip()]


def load_corpus(path: str | Path) -> list[dict[str, Any]]:
    """Decode a stored parity corpus (JSONL, gzip or not) into entries."""
    return load_jsonl(path)


def _fmt(v: Any) -> str:
    if isinstance(v, (dict, list)):
        s = json.dumps(v, ensure_ascii=False, sort_keys=True)
    else:
        s = repr(v)
    return s if len(s) <= 200 else s[:197] + "..."


def diff_values(before: Any, after: Any, path: str = "$") -> list[dict[str, Any]]:
    """Deep-diff two JSON values; one record per changed leaf.

    Each record is {"path": <json path>, "before": <before>, "after": <after>}.
    Added/removed keys/indices show the missing side as None.
    """
    out: list[dict[str, Any]] = []
    if isinstance(before, dict) and isinstance(after, dict):
        for k in before.keys() | after.keys():
            if k not in before:
                out.append({"path": f"{path}.{k}", "before": None, "after": _fmt(after[k])})
            elif k not in after:
                out.append({"path": f"{path}.{k}", "before": _fmt(before[k]), "after": None})
            else:
                out.extend(diff_values(before[k], after[k], f"{path}.{k}"))
    elif isinstance(before, list) and isinstance(after, list):
        for i in range(max(len(before), len(after))):
            if i >= len(before):
                out.append({"path": f"{path}[{i}]", "before": None, "after": _fmt(after[i])})
            elif i >= len(after):
                out.append({"path": f"{path}[{i}]", "before": _fmt(before[i]), "after": None})
            else:
                out.extend(diff_values(before[i], after[i], f"{path}[{i}]"))
    elif before != after:
        out.append({"path": path, "before": _fmt(before), "after": _fmt(after)})
    return out


def diff_responses(before: Any, after: Any) -> list[dict[str, Any]]:
    """Diff two recorded/replayed responses (the whole body)."""
    return diff_values(before, after)


def _norm_path(p: str | Path) -> str:
    """Path as repo-root-relative posix (absolute paths are resolved under REPO_ROOT)."""
    ap = Path(p)
    if ap.is_absolute():
        try:
            return ap.resolve().relative_to(REPO_ROOT.resolve()).as_posix()
        except ValueError:
            return ap.as_posix()
    return ap.as_posix()


def canonical_sha256(value: Any) -> str:
    """sha256 of the canonical JSON (sorted keys, compact separators) of a value."""
    payload = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def resolve_json_pointer(body: Any, pointer: str) -> Any:
    """Resolve a JSON pointer (e.g. /itineraries/2) against a JSON body.

    Raises KeyError/IndexError/ValueError/TypeError if the pointer does not resolve.
    """
    if pointer in ("", "/"):
        return body
    cur = body
    for raw in pointer.strip("/").split("/"):
        tok = raw.replace("~1", "/").replace("~0", "~")
        if isinstance(cur, list):
            cur = cur[int(tok)]
        elif isinstance(cur, dict):
            cur = cur[tok]
        else:
            raise TypeError(f"cannot descend into {type(cur).__name__} at {pointer!r}")
    return cur


def json_path_to_pointer(path: str) -> str:
    """Convert a diff JSON path ($.a.b[0].c) to a JSON pointer (/a/b/0/c)."""
    if path == "$":
        return ""
    s = path[1:] if path.startswith("$") else path
    s = re.sub(r"\.([A-Za-z_][A-Za-z0-9_]*)", r"/\1", s)
    s = re.sub(r"\[(\d+)\]", r"/\1", s)
    return s


def entry_pointers_for_file(entry: dict, file_path: str | Path) -> list[dict] | None:
    """The [{pointer, sha256}] list for the file item in `entry` matching file_path.

    Strict schema: each file item carries a `pointers` list of {pointer, sha256}
    (accepted canonical-JSON hashes of the replayed value at that pointer). Returns
    None if the file has no item or the item has no usable `pointers` list.
    """
    norm = _norm_path(file_path)
    for f in entry.get("file") or []:
        if _norm_path(f.get("path", "")) == norm:
            pointers = f.get("pointers")
            if isinstance(pointers, list) and pointers:
                return pointers
            return None
    return None


def ledger_covers(
    ledger: list[dict[str, Any]],
    file_path: str | Path,
    pair_id: str,
    changes: list[dict[str, Any]],
    replayed_body: Any,
) -> dict[str, Any] | None:
    """Strictly return the ledger entry covering (file_path, pair_id) with this diff, else None.

    A diff is covered ONLY if BOTH hold:
      (a) every changed path (as a JSON pointer) is under one of the entry's pointers
          for that corpus file (so the diff is confined to the accepted itineraries), and
      (b) the replayed value at EACH pointer matches the accepted sha256 stored in that
          file item (canonical JSON). So the ledger pins the exact expected value at the
          pointer and the current router must reproduce it.
    An entry whose owner_approval starts with PENDING covers nothing (returns None).
    Paths are compared repo-root-relative so an absolute corpus path matches the
    ledger's relative path.
    """
    norm = _norm_path(file_path)
    for entry in ledger:
        if pair_id not in (entry.get("id") or []):
            continue
        approval = (entry.get("owner_approval") or "")
        if approval.strip().upper().startswith("PENDING"):
            continue  # PENDING covers nothing (step 2)
        pointers = entry_pointers_for_file(entry, file_path)
        if not pointers:
            continue
        # (a) every changed path under one of the pointers
        confined = True
        for c in changes:
            cp = json_path_to_pointer(c["path"])
            if not any(cp == p["pointer"] or cp.startswith(p["pointer"].rstrip("/") + "/") for p in pointers):
                confined = False
                break
        if not confined:
            continue
        # (b) replayed value at each pointer matches the accepted sha256
        hashes_match = True
        for p in pointers:
            try:
                val = resolve_json_pointer(replayed_body, p["pointer"])
            except (KeyError, IndexError, ValueError, TypeError):
                hashes_match = False
                break
            if canonical_sha256(val) != p["sha256"]:
                hashes_match = False
                break
        if hashes_match:
            return entry
    return None


def render_ledger_markdown(
    entries: list[dict[str, Any]], canonical: str | Path = "tests/parity/ledger.jsonl"
) -> str:
    """Render the generated markdown view of the ledger (the JSONL is canonical)."""
    lines = [
        "# Parity accepted-diff ledger",
        "",
        f"Canonical source: `{canonical}` (JSONL). This markdown is GENERATED — "
        "edit the JSONL and regenerate (`python scripts/parity_ledger.py render`). "
        "A diff is accepted only by an explicit entry here.",
        "",
    ]
    if not entries:
        lines.append("_No entries._")
        return "\n".join(lines) + "\n"
    for i, e in enumerate(entries, 1):
        files = "; ".join(
            f"`{f.get('path')}` -> "
            + ", ".join(
                f"`{p.get('pointer')}`@sha:{str(p.get('sha256'))[:12]}..." for p in (f.get("pointers") or [])
            )
            for f in e.get("file", [])
        )
        lines += [
            f"## Entry {i} — {', '.join(e.get('id', []))}",
            "",
            f"- pairs_affected: {e.get('pairs_affected')}",
            f"- files (pointer -> accepted sha256 of replayed value): {files}",
            f"- before: {e.get('before')}",
            f"- after: {e.get('after')}",
            f"- cause: {e.get('cause')}",
            f"- pr: {e.get('pr')}",
            f"- owner_approval: {e.get('owner_approval')}",
            f"- expiry_or_review: {e.get('expiry_or_review')}",
            "",
        ]
    return "\n".join(lines) + "\n"