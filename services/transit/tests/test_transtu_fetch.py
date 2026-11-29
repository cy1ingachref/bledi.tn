"""WP1 tests: polite Transtu fetch (robots, links, cache, manifest shape)."""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO / "scripts"))

import fetch_transtu_timetables as f  # noqa: E402


PAGE = """
<html><body>
<h3><a href="https://www.transtu.tn/uploads/FCK_files/BarceloneH26-27.jpg">Station de Bus Barcelone</a></h3>
<h3><a href="https://www.transtu.tn/uploads/FCK_files/10D&eacute;cH26-27.jpg">Station de rabattement 10 Décembre</a></h3>
<a href="https://www.transtu.tn/uploads/FCK_files/MetroTGMH26-27.jpg">Station de Metro Tunis Marine</a>
<a href="https://www.transtu.tn/uploads/FCK_files/MetroTGMH26-27.jpg">duplicate</a>
<a href="/images/logo.png">logo</a>
</body></html>
"""


def test_extract_links_labels_and_dedupe():
    links = f.extract_links(PAGE, f.DEFAULT_PAGE)
    assert len(links) == 3  # deduplicated, logo excluded (not a timetable link)
    assert links[0]["label"] == "Station de Bus Barcelone"
    assert "Décembre" in links[1]["label"]
    assert "%C3%A9" in links[1]["url"]  # non-ASCII path percent-encoded


def test_user_agent_and_delay():
    assert "+https://github.com/cy1ingachref/bledi.tn" in f.USER_AGENT
    assert f.DELAY_SEC >= 3.0


def test_fetch_all_respects_robots_and_delays(tmp_path):
    class RP:
        def can_fetch(self, agent, url):
            return "backend" not in url

    calls = []

    def fake_fetch(url):
        calls.append(url)
        if url == f.DEFAULT_PAGE:
            return PAGE.encode()
        # Fixed minimal JPEG bytes (1x1) so no PIL dependency in the test env.
        import base64
        return base64.b64decode(
            "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAABAAEDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD5/ooooA//2Q=="
        )

    delays = []
    m = f.fetch_all(f.DEFAULT_PAGE, tmp_path / "raw", fetcher=fake_fetch,
                    sleep=delays.append, rp=RP())
    assert len(m["images"]) == 3
    assert all(d >= 3.0 for d in delays)  # sequential politeness
    assert calls[0] == f.DEFAULT_PAGE
    # Dimensions are read via Pillow when available (local), but CI may not
    # have it: the manifest records None there and that is not a failure.
    assert all(im["bytes"] > 0 and len(im["sha256"]) == 64 for im in m["images"])
    assert (tmp_path / "raw").exists()


def test_cached_fetch_does_not_redownload(tmp_path):
    class RP:
        def can_fetch(self, agent, url):
            return True

    calls = []

    def fake_fetch(url):
        calls.append(url)
        return PAGE.encode() if url == f.DEFAULT_PAGE else b"same-image"

    raw = tmp_path / "raw"
    f.fetch_all(f.DEFAULT_PAGE, raw, fetcher=fake_fetch, sleep=lambda _: None, rp=RP())
    first = len(calls)
    f.fetch_all(f.DEFAULT_PAGE, raw, fetcher=fake_fetch, sleep=lambda _: None, rp=RP())
    # second run only fetches the page; all images served from the sha index
    assert len(calls) == first + 1
