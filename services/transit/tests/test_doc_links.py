"""Anchor validation in the repo's docs link checker."""
from __future__ import annotations

import importlib.util
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[3] / "scripts" / "check_doc_links.py"
_spec = importlib.util.spec_from_file_location("check_doc_links", SCRIPT)
check_doc_links = importlib.util.module_from_spec(_spec)
assert _spec.loader is not None
_spec.loader.exec_module(check_doc_links)


def test_real_docs_have_no_broken_links() -> None:
    repo = Path(__file__).resolve().parents[3]
    assert check_doc_links.check_files(repo) == []


def test_slugify_and_duplicate_heading_anchors(tmp_path: Path) -> None:
    page = tmp_path / "page.md"
    page.write_text("# One\n\n## Foo Bar\n\n## Foo Bar\n", encoding="utf-8")
    assert check_doc_links.anchors(page) == {"one", "foo-bar", "foo-bar-1"}


def test_check_files_reports_broken_anchors(tmp_path: Path) -> None:
    docs = tmp_path / "docs"
    docs.mkdir()
    (docs / "page.md").write_text("## Real Heading\n", encoding="utf-8")
    (tmp_path / "README.md").write_text(
        "[ok](docs/page.md#real-heading) [bad](#nope) [bad2](docs/page.md#missing)\n",
        encoding="utf-8",
    )
    broken = check_doc_links.check_files(tmp_path)
    assert any("#nope" in item for item in broken)
    assert any("#missing" in item for item in broken)
    assert not any("#real-heading" in item for item in broken)
