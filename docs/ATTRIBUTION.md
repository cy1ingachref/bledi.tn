# Attribution and credits

This file credits every data source used by bledi.tn. Source names are kept
verbatim here, in [docs/provenance.md](provenance.md),
[data/SOURCES.md](../data/SOURCES.md), [LICENSE.TODO](../LICENSE.TODO), in-app
credits, and the `source` / `license_status` fields of data files. Removing or
softening a name here or there is not allowed.

## OpenStreetMap

OSM-derived road/rail graphs, geometry caches and the open profile seed:
**© OpenStreetMap contributors**, licensed under ODbL. Attribution is required;
ODbL share-alike terms apply where relevant.

## Official sources

- **Transtu** (Société de Transport de Tunis) — metro/TGM and bus timetables.
  - Official winter 2026-2027 timetable page:
    `https://www.transtu.tn/fr/0143-marche-horaire-hiver-2026-2027.html`.
    Source images are gitignored; only extracted facts are published. No reuse
    terms were visible on the page as of 2026-11-29.
  - **Transtu PDF (Tebourba.pdf)** — 4 lines tagged `official-public`
    (confirmation against the publication still pending).
  - Official public station lists — 266 stations (inferred from mode).
- **SNCFT / ONCF** — rail and metro/TGM lines tagged `official-public` as a
  heuristic; specific citations still to be gathered.
- **RFR** — state buses.

## Third-party sources with unverified redistribution terms

- **Tunismapper** — 227 of 232 legacy lines and 1,315 of 1,711 legacy stations
  (`unknown-third-party`), plus a tunismapper line-details URL record.
- **BizerteConnect** — 117 `bc_bus_*` lines (`third-party-public-api`), from an
  undocumented JSON API; not routable (no stops published).

## Other sources referenced in research

- **Wikipedia** — metro line station lists (to be structured).
- **destination-tunis.fr** — louage fares (reader-verified).
- **sncft.com.tn**, **ctn.com.tn**, **tunisair.com**, **bizerteconnect.com** —
  schedule sources discussed in research docs; not yet applied.

## In-app credits

The Flutter client attributes map tiles: `© OpenStreetMap contributors`.
Web credits must be added when an overlaid official timetable first ships
(Track C of the Rust-migration handoff); until then no official data is applied.

## Status

The dataset license is undecided — see [LICENSE.TODO](../LICENSE.TODO) and the
full audit in [docs/provenance.md](provenance.md). This file records credit,
not a license grant.
