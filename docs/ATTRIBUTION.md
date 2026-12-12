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

## Tunisian open-data portals (D2, 2026-12-12)

The ministry referential and the TRANSTU/SRT datasets are published on the
Tunisian open-data portals. Their terms were retrieved from archived portal
pages and the national licence PDF; see `docs/reports/d2-data-licence.md`.

- **Référentiel National des Arrêts (2022)** — Ministère des Transports et de la
  Logistique, via `data.transport.tn` / `catalogue-data.transport.tn`. The
  dataset metadata says “Other (Attribution)”; the applicable text is the
  **Licence nationale de données publiques ouvertes** (Décret Gouvernemental
  n° 2021-3 du 6 janvier 2021), which is compatible with CC BY 4.0. Attribution:
  “Ministère des Transports et de la Logistique, *Référentiel National des
  Arrêts* (2022), via data.transport.tn.”
- **TRANSTU bus stations and itineraries** — Société des Transports de Tunis,
  via `data.transport.tn`. Portal footer: “Sauf indication contraire,
  data.transport.tn est autorisé sous la licence internationale Creative Commons
  Attribution 4.0”. Attribution: “Société des Transports de Tunis,
  data.transport.tn, CC BY 4.0.”
- **SRT Médenine stations** — Société Régionale de Transport de Médenine, via
  `data.transport.tn`. Same portal default CC BY 4.0. Attribution: “Société
  Régionale de Transport de Médenine, data.transport.tn, CC BY 4.0.”
- The **OTL** page (`data.industrie.gov.tn/licence/`) is a **non-commercial**
  industry licence; it is not the transport dataset licence and must not be used
  for these records.
- **Djerba bus stations (2017)** — CC BY-SA 4.0; **excluded** from any merged
  open set (owner decision 2026-12-05). Do not redistribute.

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
