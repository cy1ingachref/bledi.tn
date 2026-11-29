"""H2: tests for the Git LFS pointer check."""
from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "scripts"))
import check_lfs  # noqa: E402


def test_real_files_are_not_pointers() -> bool:
    return check_lfs.main() == 0


def test_detects_a_pointer(tmp_path: Path) -> None:
    p = tmp_path / "road_graph.npz"
    p.write_bytes(b"version https://git-lfs.github.com/spec/v1\n")
    assert check_lfs.is_pointer(p) is True
    p.write_bytes(b"\x93NUMPY real data")
    assert check_lfs.is_pointer(p) is False
