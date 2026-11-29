# Roadmap

## Current state

Two services (transit routing in Python, accounts in Rust), a React web app
that also serves as the gateway, and a Flutter client. Seed data covers 379
lines and 7,452 stations countrywide. See [architecture](architecture.md) for
how the parts fit and [provenance](provenance.md) for the data-source audit.

Historical phase reports (moved out of the repo root by the M5 cleanup) are in
[docs/reports/](reports/): `design-issues.md`, `fix_report.md`,
`phase1_report.md`, `phase2_report.md`, `phase3a_report.md`, `phase3c_report.md`,
and the raw route snapshots in `reports/data/`. They are reference material,
not current plans.

## Previously planned phases (kept for context, not commitments)

The files below were the original planning documents and are now superseded by
this roadmap and the README. They are retained only as historical reference.

### Data sources considered

- **SNTRI** — intercity buses; official schedules may exist as PDFs, no known API.
- **SNCFT / ONCF** — trains and TGM; timetables published on the official site.
- **Transtu** — Tunis metro léger + buses; the official site at `transtu.tn` is
  live (verified 2026-11-29), with winter 2026-27 timetable JPGs. WP1 fetched and
  checked legibility (`docs/reports/transtu-timetable-legibility.md`); images stay
  gitignored. Extraction/review is a separate work package.
- **SRTG** — regional transport; possibly PDF schedules.
- **Louages** — shared intercity vans; no official data; would need
  crowdsourcing and field research.
- **OpenStreetMap** — partial Tunisia coverage; ODbL-licensed; useful for
  geometries and some stop locations.

### Places data

Options that have been considered: OSM (free, partial), Google Places (paid),
Foursquare (freemium), Facebook Places (limited API), and manual
crowdsourcing. None of the places/ratings features are implemented in the
current codebase.

### Louage research strategy that was discussed

Field visits to louage stations, community crowdsourcing (forms, social groups),
interviewing station chiefs, and scraping existing informal data. This remains
unstarted.

## Items flagged as future / aspirational

The following are not implemented and are not on the critical path for the
current pilot:

- PostGIS / PostgreSQL backend replacing the in-memory seed.
- Places database with ratings and photos.
- Live location sharing.
- Full nationwide coverage with licensable data sources replacing Tunismapper.

## Pilot scope

The seed data is countrywide, but the pilot region for routing tuning is
**Greater Tunis**, defined in `scripts/geo_config.py` as
`(south 36.60, west 9.95, north 36.95, east 10.45)`. The coverage report breaks
out station/line matches inside and outside this box. Note the box excludes
Cap Bon (36.45) and Sfax; whether to extend it is an owner decision.

## Data-source replacement

See `docs/provenance.md` for the current provenance audit. The main unresolved
question is the Tunismapper-derived data: either confirm its terms are acceptable
or replace it with licensable sources (Transtu PDFs, SNCFT, OSM, or own field
data) before claiming a license for the repository.
