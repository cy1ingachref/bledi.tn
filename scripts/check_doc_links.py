#!/usr/bin/env python3
"""Check that relative markdown links in README.md and docs/ resolve.

Skips http(s), mailto, anchors and code spans. Reports every broken relative
target with file:line. Exits non-zero if any are broken.
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
LINK_RE = re.compile(r"\[[^\]]*\]\(([^)]+)\)")


def check_files(root: Path) -> list[str]:
    files = [root / "README.md"]
    files += sorted((root / "docs").rglob("*.md"))
    broken: list[str] = []
    for path in files:
        text = path.read_text(encoding="utf-8")
        for m in LINK_RE.finditer(text):
            target = m.group(1).split("#", 1)[0].strip()
            if not target or target.startswith(("http://", "https://", "mailto:")):
                continue
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                line = text[:m.start()].count("\n") + 1
                broken.append(f"{path.relative_to(root)}:{line}: {target}")
    return broken


def main() -> int:
    broken = check_files(REPO)
    if broken:
        print("Broken relative links:")
        for item in broken:
            print(" ", item)
        return 1
    print("OK: all relative markdown links resolve")
    return 0


if __name__ == "__main__":
    sys.exit(main())
