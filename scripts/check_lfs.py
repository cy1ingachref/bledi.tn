#!/usr/bin/env python3
"""H2: fail early with clear instructions when Git LFS objects are pointers.

A fresh clone without `git lfs pull` has `data/road_graph.npz` as a ~134-byte
text pointer; loading it as an .npz then fails deep in the router. This check
is safe to run before tests or docker compose.
"""
from __future__ import annotations

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
POINTER = b"version https://git-lfs"
CHECKED = [
    REPO / "data" / "road_graph.npz",
    REPO / "data" / "rail_graph.npz",
]


def is_pointer(path: Path) -> bool:
    try:
        with path.open("rb") as fh:
            return fh.read(len(POINTER)) == POINTER
    except OSError:
        return False


def main() -> int:
    missing = [p for p in CHECKED if is_pointer(p)]
    if missing:
        print("Git LFS objects are still pointers:")
        for p in missing:
            print(f"  {p.relative_to(REPO)}")
        print("Fix with: git lfs install && git lfs pull")
        return 1
    print("OK: Git LFS objects are materialised")
    return 0


if __name__ == "__main__":
    sys.exit(main())
