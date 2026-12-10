"""Pure logic for the parity accepted-diff ledger and the stale-golden check.

No network, no road_graph, no I/O beyond the paths passed in, so it is unit-testable
with small fixtures. The ledger JSONL is canonical; the markdown view is generated.
"""
from __future__ import annotations

import gzip
import json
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


def ledger_covers(
    ledger: list[dict[str, Any]], file_path: str | Path, pair_id: str
) -> dict[str, Any] | None:
    """Return the ledger entry covering (file_path, pair_id), else None.

    Paths are compared repo-root-relative so an absolute corpus path (as the stale
    check passes) matches the ledger's relative path.
    """
    norm = _norm_path(file_path)
    for entry in ledger:
        if pair_id not in (entry.get("id") or []):
            continue
        for f in entry.get("file") or []:
            if _norm_path(f.get("path", "")) == norm:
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
        files = ", ".join(
            f"`{f.get('path')}` `{f.get('pointer')}`" for f in e.get("file", [])
        )
        lines += [
            f"## Entry {i} — {', '.join(e.get('id', []))}",
            "",
            f"- pairs_affected: {e.get('pairs_affected')}",
            f"- files: {files}",
            f"- before: {e.get('before')}",
            f"- after: {e.get('after')}",
            f"- cause: {e.get('cause')}",
            f"- pr: {e.get('pr')}",
            f"- owner_approval: {e.get('owner_approval')}",
            f"- expiry_or_review: {e.get('expiry_or_review')}",
            "",
        ]
    return "\n".join(lines) + "\n"