# D2 — Tunisian open-data portal licences (retrieved 2026-12-12)

**Status:** Licence text retrieved and archived for the ministry referential and the TRANSTU datasets. The OTL page was also retrieved and ruled out as the applicable transport licence. This closes the “hold pending licence retrieval” items in `docs/reports/open-stations-assessment.md` **for review**; it is not a merge approval.

**Scope:** the nine source families in `tunisia-transport-stations-2026-12-04.json`
(`ministry_2022`, `transtu_bus_2019`, `transtu_metro_2022`, `transtu_lines_2019`,
`transtu_lines_2022`, `srtm_2018`, `osm`, `geonames`, `wikidata`, `djerba_2017`).

**Important:** the live portals `data.transport.tn` and `catalogue-data.transport.tn` are not reachable from this machine (TCP connect timeouts). All evidence below is from Internet Archive Wayback captures, with the capture URL, timestamp, byte size and SHA-256 recorded. The captures are in `d2-licence-2026-12-12/captures/`.

## 1. National open-data licence (the default for ministry/TRANSTU data)

The national portal points to the PDF
`/documents/9/Licence_nationale_de_données_publiques_ouvertes.pdf`.
The latest archived copy was retrieved from
`https://web.archive.org/web/20261008153918id_/https://www.data.gov.tn/documents/9/Licence_nationale_de_donn%C3%A9es_publiques_ouvertes.pdf`
(snapshot `20261008153918`; 118,005 bytes; SHA-256
`156c08c1a8d7b9534b2fb7075dbb26d84c8afae445ee33b66dbace7b38aeb119`).
Plain text is in `captures/national_license.txt`.

Relevant clauses (translated; the original is French):

- **Article 2** — the producer grants the user a personal, non-exclusive, free
  right to reuse the data made available through the open-data portal (national
  or sectoral), with no separate request. The authorisation is valid worldwide
  and for an unlimited duration.
- **Article 3** — the user may reproduce, copy, publish and transmit; distribute
  and redistribute; adapt, modify, extract and transform; and **exploit for
  commercial purposes**, including commercial web/mobile applications.
- **Article 4** — reuse is valid only with a prior indication of the data’s
  authorship/source (at minimum the producer name) and the date of its last
  update. The indication must not imply official endorsement.
- **Article 7** — the licence was designed to be compatible with any free licence
  requiring at least attribution, and is specifically compatible with the UK Open
  Government Licence, **Creative Commons Attribution (CC-BY)**, and Open Data
  Commons Attribution (ODC-BY).

This is the licence that makes the ministry’s “Other (Attribution)” CKAN value
usable: it is an attribution licence, permits commercial and non-commercial use,
and is explicitly CC-BY compatible. It does **not** remove the attribution
requirement, and it does not override any producer-specific licence under
Article 6.

## 2. Ministry “Référentiel National d’Arrêt” (2022)

- Portal: `https://catalogue-data.transport.tn/fr/dataset/referentiel-national-d-arret`
- Archived page: `https://web.archive.org/web/20260611155629id_/https://catalogue-data.transport.tn/fr/dataset/referentiel-national-d-arret`
  (snapshot `20260611155629`; 56,074 bytes; SHA-256
  `62cfd99627d5db5ff1e765efcd8ab779cd907c0bf934f41f09d30994f61439b9`).
- Dataset metadata: `"schema:license": "Other (Attribution)"`; page footer:
  “Other (Attribution) — Ministère des Transports”.
- The page itself contains **no clause-level licence text**. The applicable text
  is the national licence in section 1. The ministry page is therefore
  “attribution-only” in metadata, but the national licence supplies the terms.

## 3. TRANSTU bus-station positions (2019)

- Portal: `https://data.transport.tn/dataset/positions-geographiques-des-stations-du-reseau-bus-de-la-transtu`
- Archived page: `https://web.archive.org/web/20250521151650id_/http://data.transport.tn/dataset/positions-geographiques-des-stations-du-reseau-bus-de-la-transtu`
  (snapshot `20250521151650`; 20,902 bytes; SHA-256
  `fab6c1b77516cbe40878af11cf988d91cdee24e300c3d6d5a4b93ee43661a2c3`).
- Footer, verbatim: “**Sauf indication contraire, data.transport.tn est autorisé sous la licence internationale Creative Commons Attribution 4.0**”.
- Navigation label: “Licence Tunisienne d’ouverture des données publiques”.
- The dataset-level CKAN licence is not populated in the static page; the portal
  default is CC BY 4.0 unless the dataset says otherwise. No dataset-specific
  “otherwise” was found on the archived page.

## 4. TRANSTU bus-line itineraries (2019 and 2022)

- Portal: `https://data.transport.tn/dataset/les-itineraires-des-lignes-du-reseau-bus-de-la-transtu`
- Archived page: `https://web.archive.org/web/20250711092413id_/http://data.transport.tn/dataset/les-itineraires-des-lignes-du-reseau-bus-de-la-transtu`
  (snapshot `20250711092413`; 20,645 bytes; SHA-256
  `bcc45f362390d0ccf8a4b7ef8477f1d9c3b97b302d09df76948764298aeb32d7`).
- Same footer and same “Sauf indication contraire … Creative Commons Attribution
  4.0” statement as section 3.
- The page also contains a separate EULA-style clause text (“concession … valable
  dans le monde entier … non exclusive, à titre gracieux … Article 3 —
  Étendue de la réutilisation”). That clause belongs to the page’s terms of use,
  not to the dataset’s CC BY 4.0 default. It should not be read as a
  dataset-level restriction; if the owner wants certainty, ask TRANSTU to confirm
  which text governs the dataset.

## 5. SRT Médenine stations (2018)

- Portal: `https://catalogue-data.transport.tn/dataset/liste-des-stations-de-la-srtm`
- The lead records this source as “Attribution (portal terms)”. It is published
  on the same national transport portal, whose footer is the CC BY 4.0 default
  quoted in section 3. A page-specific SRT footer was not separately captured
  in this pass; treat the SRTM rows as **portal-default CC BY 4.0 with
  attribution**, pending a page-specific capture if the owner needs clause-level
  certainty.

## 6. OTL page (Ministère de l’Industrie) — not applicable

- `http://data.industrie.gov.tn/licence/`
  (snapshot `20240520234519`; 29,101 bytes; SHA-256
  `11cf9a1d2fbb8fb9fdae13890e2e57c3b44bb121e6f72d66315cb254878ff18c`).
- Verbatim opening: “La présente licence permet la réutilisation **non commerciale**
  de l’ensemble des informations et données mises à disposition par le producteur
  dans les conditions prévues ci-dessous.”
- Article 2 grants a personal, non-exclusive, free, worldwide, perpetual right,
  but only for **non-commercial** reuse.
- This is the industry/ministry OTL, not the transport portal licence. It must
  **not** be used as the licence for the ministry/TRANSTU/SRT transport records,
  because it would forbid the commercial use that the national licence and CC BY
  4.0 permit.

## 7. What this means for the 9,031-record lead

| Measure | Count |
|---|---:|
| Total lead records | 9,031 |
| Records carrying any `djerba_2017` (CC BY-SA 4.0) | 223 |
| Records **not** carrying Djerba (maximum mergeable set) | **8,808** |
| Records with any open source (`osm`/`geonames`/`wikidata`) | 3,651 |
| Records with any ministry/TRANSTU/SRT source | 8,146 |
| Records only open (no ministry/TRANSTU/SRT/Djerba) | 698 |
| Records only ministry/TRANSTU/SRT (no open/Djerba) | 5,376 |
| Records mixed open + attribution | 2,734 |
| Records carrying Djerba and an attribution source (also excluded) | 36 |
| Records carrying Djerba only | 4 |

Of the 8,808 non-Djerba records:

- **698** are open-only (OSM/GeoNames/Wikidata) and need only their normal
  attribution/share-alike handling.
- **8,110** are attribution records from ministry/TRANSTU/SRT. Under the national
  licence / CC BY 4.0 they may be combined and redistributed with attribution,
  subject to the owner’s merge approval and the ODbL share-alike treatment of the
  OSM-derived database.
- **36** Djerba records that also carry an attribution source are excluded in
  full, because the CC BY-SA 4.0 share-alike term would attach to the combined
  record/database. The owner’s 2026-12-05 decision excludes Djerba outright.

The practical ceiling for the open profile is therefore **8,808 stations**, not
9,031. The current open seed has 4,103 OSM-only stations; the lead’s non-Djerba
set is 8,808 records, so a merge would be a potential 4,705 additional records
after de-duplication (the current seed and the lead are not exact subsets).

A stripped inventory with no photo URLs is outside the repo, at
`Downloads/tunisia-transport-data/d2-licence-2026-12-12/station_inventory_all.csv`
(9,031 rows, with `license_family`, eligibility flags and the Djerba exclusion).
`five_file_stations.csv` (230 names drawn from the five user files) lists
candidate lead records and confidence; 147 names have a direct match and 83 do
not, of which 76 still have a best fuzzy candidate for review.

## 8. Required attribution strings

Use the producer name and the last-update date, at minimum:

- Ministry: “Ministère des Transports et de la Logistique, *Référentiel National
  des Arrêts* (2022), via data.transport.tn.”
- TRANSTU: “Société des Transports de Tunis, data.transport.tn (positions /
  itineraries), CC BY 4.0.”
- SRT Médenine: “Société Régionale de Transport de Médenine, data.transport.tn,
  CC BY 4.0.”
- OSM: “© OpenStreetMap contributors, ODbL 1.0.”
- GeoNames: “GeoNames, CC BY 4.0.”
- Wikidata: “Wikidata, CC0.”

The national licence also requires the date of the last update. Keep the
`last_edited`/`as_of` fields with each record; do not strip them.

## 9. What still needs the owner

- **Merge approval.** The 2026-12-05 owner decision says ministry/TRANSTU/SRT
  “wait for licence text before any merge”. The text is now retrieved (D2), but
  the owner has not approved the merge. Do not change `DATA_PROFILE` or write a
  new open seed without that approval.
- **SRTM page-specific text.** Capture the SRT dataset page footer if clause-level
  certainty is required.
- **ODbL share-alike.** The combined database will contain OSM-derived data; the
  ODbL share-alike obligations still apply to the database and any derivative.
- **Djerba.** Keep the 223 records excluded; do not “include them with a different
  licence” or mix them into the open seed.

## 10. Limitations

- This is not a legal opinion. It records the published text and its compatibility
  with CC BY 4.0; the owner or a lawyer should make any final call.
- The live portals were unreachable; evidence is from archived snapshots. A
  re-check against the live pages is advisable before a production merge.
- The ministry page’s “Other (Attribution)” is a CKAN label, not a full licence
  text. The national licence PDF is the applicable terms document.
- The OTL page’s non-commercial limit is a separate industry licence and is not
  the transport dataset licence.