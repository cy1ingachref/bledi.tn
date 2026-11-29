#!/usr/bin/env python3
"""WP1: fetch Transtu winter-2026-27 timetable images politely.

- Checks robots.txt first via urllib.robotparser and refuses disallowed paths.
- Extracts image links (and their station labels) from the source PAGE, never
  builds URLs from a name pattern.
- Downloads sequentially with >=3 s delay, User-Agent from the handoff.
- Caches by SHA-256 in a gitignored raw folder; never commits images.
- Writes a committed manifest with page URL, retrieval time, and per-image
  URL/label/bytes/SHA-256/pixel dimensions.

No OCR, no extraction: WP1 is fetch + legibility only.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import html
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import urllib.robotparser
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
DEFAULT_PAGE = "https://www.transtu.tn/fr/0143-marche-horaire-hiver-2026-2027.html"
DEFAULT_RAW = REPO / "data" / "official" / "_raw"
DEFAULT_MANIFEST = REPO / "data" / "official" / "transtu" / "manifest.json"
USER_AGENT = "bledi.tn-timetable-fetch (+https://github.com/cy1ingachref/bledi.tn)"
DELAY_SEC = 3.0
IMAGE_RE = re.compile(r'<a\b[^>]*href=["\']([^"\']+)["\'][^>]*>(.*?)</a>', re.I | re.S)


class FetchError(Exception):
    pass


def _get(url: str, timeout: int = 60) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.read()
    except urllib.error.HTTPError as exc:
        raise FetchError(f"HTTP {exc.code} from {url}") from exc
    except (urllib.error.URLError, TimeoutError) as exc:
        raise FetchError(f"{type(exc).__name__}: {exc} for {url}") from exc


def check_robots(page_url: str, *, parser=None) -> urllib.robotparser.RobotFileParser:
    parts = urllib.parse.urlsplit(page_url)
    robots_url = f"{parts.scheme}://{parts.netloc}/robots.txt"
    rp = parser or urllib.robotparser.RobotFileParser()
    rp.set_url(robots_url)
    rp.read()
    return rp


def extract_links(page_html: str, page_url: str) -> list[dict]:
    """Return [{url, label}] for image links found on the page (deduplicated)."""
    out: list[dict] = []
    seen: set[str] = set()
    for href, inner in IMAGE_RE.findall(page_html):
        url = urllib.parse.urljoin(page_url, html.unescape(href.strip()))
        parts = urllib.parse.urlsplit(url)
        path = urllib.parse.quote(urllib.parse.unquote(parts.path), safe="/%:@&=+$,;~()*!'-")
        url = urllib.parse.urlunsplit((parts.scheme, parts.netloc, path, parts.query, parts.fragment))
        if not re.search(r"\.(jpe?g|png)$", urllib.parse.urlsplit(url).path, re.I):
            continue
        # Only timetable images live under /uploads/FCK_files/; decorative
        # site images (/images/...) must never enter the manifest.
        if "/uploads/FCK_files/" not in urllib.parse.urlsplit(url).path:
            continue
        label = html.unescape(re.sub(r"<[^>]+>", "", inner))
        label = " ".join(label.split())
        if url in seen:
            continue
        seen.add(url)
        out.append({"url": url, "label": label})
    return out


def image_size(path: Path) -> tuple[int, int]:
    from PIL import Image
    with Image.open(path) as im:
        return im.size


def fetch_all(page_url: str, raw_dir: Path, *, sleep=time.sleep, fetcher=_get,
              rp=None) -> dict:
    robot = rp if rp is not None else check_robots(page_url)
    if not robot.can_fetch(USER_AGENT, page_url):
        raise FetchError(f"robots.txt disallows the page: {page_url}")
    page_html = fetcher(page_url).decode("utf-8", "replace")
    links = extract_links(page_html, page_url)
    if not links:
        raise FetchError("no timetable image links found on the page")

    raw_dir.mkdir(parents=True, exist_ok=True)
    retrieved = dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")
    images = []
    for i, link in enumerate(links):
        if not robot.can_fetch(USER_AGENT, link["url"]):
            print(f"SKIP (robots): {link['url']}", file=sys.stderr)
            continue
        # Cache check is by URL-derived digest only after fetching; to avoid
        # re-fetching, keep a small url->sha index in the raw folder.
        index_path = raw_dir / "_url_index.json"
        cache: dict[str, str] = {}
        if index_path.exists():
            try:
                cache = json.loads(index_path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError):
                cache = {}
        cached_digest = cache.get(link["url"])
        if cached_digest and (raw_dir / f"{cached_digest[:16]}.jpg").exists():
            digest = cached_digest
            data = (raw_dir / f"{cached_digest[:16]}.jpg").read_bytes()
            print(f"[{i+1}/{len(links)}] {link['label']}: cached {digest[:12]}")
        else:
            if i:
                sleep(DELAY_SEC)  # polite: at least 3 s between network image requests
            data = fetcher(link["url"])
            digest = hashlib.sha256(data).hexdigest()
            path = raw_dir / f"{digest[:16]}.jpg"
            if not path.exists():
                path.write_bytes(data)  # cached by SHA-256; never committed
            cache[link["url"]] = digest
            index_path.write_text(json.dumps(cache, ensure_ascii=False, indent=2), encoding="utf-8")
        path = raw_dir / f"{digest[:16]}.jpg"
        try:
            w, h = image_size(path)
        except Exception as exc:
            w = h = None
            print(f"WARN: cannot read dimensions for {link['url']}: {exc}", file=sys.stderr)
        images.append({
            "url": link["url"], "label": link["label"],
            "bytes": len(data), "sha256": digest,
            "width": w, "height": h,
            "raw_path": str(path.relative_to(REPO)) if path.is_relative_to(REPO) else str(path),
        })
        if not cache.get(link["url"]) or cached_digest is None:
            print(f"[{i+1}/{len(links)}] {link['label']}: {len(data):,} bytes, {w}x{h}")
    if not images:
        raise FetchError("robots.txt disallowed every image")
    return {
        "page_url": page_url,
        "retrieved_at": retrieved,
        "user_agent": USER_AGENT,
        "delay_sec": DELAY_SEC,
        "license_note": "Images are copyrighted; not committed. Only extracted facts are published.",
        "images": images,
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--page", default=DEFAULT_PAGE)
    ap.add_argument("--raw-dir", type=Path, default=DEFAULT_RAW)
    ap.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST)
    args = ap.parse_args(argv)
    try:
        manifest = fetch_all(args.page, args.raw_dir)
    except FetchError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2
    args.manifest.parent.mkdir(parents=True, exist_ok=True)
    args.manifest.write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {args.manifest} ({len(manifest['images'])} images)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
