#!/usr/bin/env python3
"""Check that relative markdown links and #anchors in docs resolve.

Skips http(s) and mailto links. Reports every broken relative target or anchor
with file:line. Exits non-zero if any are broken.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import unquote

REPO = Path(__file__).resolve().parents[1]
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
HEADING_RE = re.compile(r"^#{1,6}\s+(.+?)\s*#*\s*$")


def slugify(heading: str) -> str:
    """GitHub-style heading slug: lowercase, keep word chars/hyphens, spaces to -."""
    plain = re.sub(r"`([^`]*)`", r"\1", heading)
    plain = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", plain)
    plain = re.sub(r"[^\w\- ]", "", plain.lower(), flags=re.UNICODE)
    return re.sub(r"\s+", "-", plain.strip())


def anchors(path: Path) -> set[str]:
    found: set[str] = set()
    counts: dict[str, int] = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        m = HEADING_RE.match(line)
        if not m:
            continue
        base = slugify(m.group(1))
        n = counts.get(base, 0)
        counts[base] = n + 1
        found.add(base if n == 0 else f"{base}-{n}")
    return found


def check_files(root: Path) -> list[str]:
    files = [root / "README.md"]
    files += sorted((root / "docs").rglob("*.md"))
    broken: list[str] = []
    cache: dict[Path, set[str]] = {}
    for path in files:
        text = path.read_text(encoding="utf-8")
        for m in LINK_RE.finditer(text):
            raw = m.group(1).strip()
            if raw.startswith(("http://", "https://", "mailto:")):
                continue
            file_part, sep, anchor = raw.partition("#")
            target = file_part.strip()
            resolved = (path.parent / target).resolve() if target else path
            line = text[:m.start()].count("\n") + 1
            if not resolved.exists():
                broken.append(f"{path.relative_to(root)}:{line}: {target}")
                continue
            if not sep or not anchor or resolved.suffix != ".md":
                continue
            if resolved not in cache:
                cache[resolved] = anchors(resolved)
            if unquote(anchor) not in cache[resolved]:
                broken.append(f"{path.relative_to(root)}:{line}: #{anchor} (in {target or 'this file'})")
    return broken


def main() -> int:
    broken = check_files(REPO)
    if broken:
        print("Broken relative links or anchors:")
        for item in broken:
            print(" ", item)
        return 1
    print("OK: all relative markdown links and anchors resolve")
    return 0


if __name__ == "__main__":
    sys.exit(main())
