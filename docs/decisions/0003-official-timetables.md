# Decision 0003 — Official Transtu timetables

Status: accepted (owner stance, November 2026). Date: 2026-11-29.

## Decision

Replace third-party/estimated departure data for Greater Tunis Transtu lines
with facts extracted from Transtu's own published winter 2026-2027 timetables,
loaded as an **overlay** next to the pinned seeds. No pinned seed file is edited.

1. **No contact.** The owner decided not to contact Transtu or Tunismapper, and
   not to send emails or open requests on the owner's behalf. Facts come from
   public official pages with attribution.
2. **From the public page.** Source:
   `https://www.transtu.tn/fr/0143-marche-horaire-hiver-2026-2027.html`.
   The live domain is `transtu.tn` (the old `transtu.com.tn` is obsolete).
3. **No reuse terms were visible on that page as of 2026-11-29.** Therefore the
   source JPGs are NOT committed: they stay in `data/official/_raw/` (gitignored).
   Only extracted facts (times, frequencies, line numbers, season) are published,
   each with source URL, retrieval date and image SHA-256. Do not upload images
   to third-party OCR services without asking the owner.
4. **Human review required.** OCR output alone is never applied; every entry is
   `ocr_unreviewed` until the owner marks it `verified` (WP3).
5. **Overlay, never a seed edit.** `scripts/verify_seed.py` pins digests; the
   official data is a separate overlay file loaded at runtime.

## Consequences

- WP1 fetch + legibility is a small PR; the agent stops after it and reports.
- Season dates, day-type handling, and scope ("reste des lignes", metro/TGM)
  remain owner decisions (D1-D4 in the handoff) and are not guessed.
