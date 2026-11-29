# Transtu winter 2026-27 timetable images: legibility report

WP1 fetch + legibility check. No extraction or OCR-derived facts were applied;
no raw images are committed. Every image was fetched once (cached by SHA-256),
sequentially with a >=3 s delay, after `robots.txt` was checked.

Source page: https://www.transtu.tn/fr/0143-marche-horaire-hiver-2026-2027.html
Retrieved (UTC): 2026-11-29T00:40:16+00:00 (see `data/official/transtu/manifest.json`).

## Method

- `scripts/fetch_transtu_timetables.py` extracted all 18 unique image links
  from the page (the Metro/TGM link appears twice and was deduplicated).
- All images are JPEG, **787 x 984 px**. Pixel dimensions were read locally
  with Pillow; SHA-256 and byte sizes are in the committed manifest.
- Legibility was judged by direct visual inspection of the full-resolution
  images (one contact sheet for the eight not individually opened). No cloud
  OCR or third-party upload was used. Tesseract is **not installed** on this
  host, so an OCR-confidence number is **not available**; the verdict below is
  a human/vision assessment of the time digits, not an OCR score.

## Per-image verdict

All 18 images are legible for the HH:MM time entries. "Sharp" means the time
cells are high-contrast and unambiguously readable at native resolution.
Small Arabic destination spellings and orange line-number suffixes (e.g. و/ب/ك/ج,
no legend on the page) are the least crisp part and are **not** certified here.

| Station (page label) | File | Size | Legible times | Notes |
|---|---|---|---|---|
| Station de Bus Barcelone | BarceloneH26-27.jpg | 787x984 | yes | 23 rows read; small suffix letters unclear |
| Station de rabattement Slimen Kahia | SlimenKahiaH26-27.jpg | 787x984 | yes | 21 rows; dashes where no times printed |
| Station Bab Alioua | BabAliouaH26-27.jpg | 787x984 | yes | sharp |
| Station Charguia | CharguiaH26-27.jpg | 787x984 | yes | 11 rows read; dashes preserved |
| Station de rabattement El Montzah | MontazahH26-27.jpg | 787x984 | yes | sharp |
| Station de Bus Morneg | MornegH26-27.jpg | 787x984 | yes | sharp |
| Station de rabattement El Intilaka | IntilakaH26-27.jpg | 787x984 | yes | sharp; dashes in one row |
| Station Bellevue | BellevieH26-27.jpg | 787x984 | yes | sharp |
| Station Jardin Thameur | JThameurH26-27.jpg | 787x984 | yes | 26 rows read |
| Station de Bus Tunis Marine | TunisMarineH26-27.jpg | 787x984 | yes | 21 rows read |
| Station de rabattement Ariana | ArianaH26-27.jpg | 787x984 | yes | sharp |
| Station Carthage | CarthageH26-27.jpg | 787x984 | yes | sharp |
| Station de rabattement Khaireddine | KhaireddineH26-27.jpg | 787x984 | yes | sharp |
| Station Tebourba | TebourbaH26-27.jpg | 787x984 | yes | sharp |
| Station Belehouen | belehouenH26-27.jpg | 787x984 | yes | 16 rows read; post-midnight 00:xx times |
| Station de rabattement 10 Decembre | 10DecH26-27.jpg | 787x984 | yes | 12 rows read; URL needed percent-encoding for `é` |
| Le reste des lignes Bus | ResteLigneH26-27.jpg | 787x984 | yes | 29 rows (densest); times good, tiny labels fair |
| Station de Metro Tunis Marine | MetroTGMH26-27.jpg | 787x984 | yes | metro lines 1-6 + TGM; post-midnight 00:30 |

## Result

**No image is unreadable.** All 18 timetable images are legible enough for
reliable manual transcription of the departure/first/last times at 787x984 px.
The images give **first trips, last trips and a headway/interval** — not a full
list of every departure. Some times appear as `00:xx`/`00:00` (after midnight)
and some cells are printed as dashes; both must be preserved verbatim during
extraction (WP2).

The page states no effective dates; season validity ("winter 2026-27") comes
from the owner's config, not from the images. No reuse/terms text was visible
on the page as of 2026-11-29; the images remain unpublished (gitignored).

Stop here: do not start WP2 extraction until the owner replies.
