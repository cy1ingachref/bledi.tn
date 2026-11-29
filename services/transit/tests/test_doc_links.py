"""Tests for the README/docs relative-link checker."""
from __future__ import annotations

import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import check_doc_links as cdl  # noqa: E402


def test_real_docs_have_no_broken_links():
    assert cdl.check_files(REPO) == []


def test_detects_missing_relative_target(tmp_path):
    (tmp_path / "docs").mkdir()
    (tmp_path / "README.md").write_text(
        "[ok](docs/a.md) [bad](docs/missing.md) [ext](https://example.com)\n",
        encoding="utf-8")
    (tmp_path / "docs" / "a.md").write_text("# A\n", encoding="utf-8")
    broken = cdl.check_files(tmp_path)
    assert len(broken) == 1 and "docs/missing.md" in broken[0]
