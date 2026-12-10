# Documentation index

Start with [quick-start.md](quick-start.md) to run the stack, then
[architecture.md](architecture.md) for service boundaries. Owner choices are in
[decisions/0002-owner-decisions.md](decisions/0002-owner-decisions.md); measured
results and QA runs are under [reports/](reports/).

## Guides

- [agent-brief.md](agent-brief.md) — brief for agents working on the repo.
- [architecture.md](architecture.md) — rules and boundaries for each service.
- [ATTRIBUTION.md](ATTRIBUTION.md) — credits for data and assets.
- [auth-conflict-fix.md](auth-conflict-fix.md) — resolution of the Anthropic auth conflict.
- [auth-scheme.md](auth-scheme.md) — one auth scheme across both backends.
- [data-schemas.md](data-schemas.md) — schemas consumed by the services.
- [master-plan.md](master-plan.md) — overall product plan.
- [media-upload-design.md](media-upload-design.md) — design for photo/media upload.
- [mvp-scope-and-pilot.md](mvp-scope-and-pilot.md) — MVP scope and pilot city.
- [provenance.md](provenance.md) — data sources and licensing status.
- [quick-start.md](quick-start.md) — local setup, ports and environment variables.
- [roadmap.md](roadmap.md) — delivery roadmap.
- [rust_routing_port_plan.md](rust_routing_port_plan.md) — Python-to-Rust routing port plan.

## Data and audits

- [data-gaps-and-next-steps.md](data-gaps-and-next-steps.md) — transport modes summary and gaps.
- [data-model-v02-stops.md](data-model-v02-stops.md) — stops and midway station model.
- [free-tools-and-apis.md](free-tools-and-apis.md) — external tools and APIs considered.
- [station-audit.md](station-audit.md) — station placement and connectivity audit.

## Decisions

- [0001-baseline.md](decisions/0001-baseline.md) — baseline checks T0.1/T0.2.
- [0002-owner-decisions.md](decisions/0002-owner-decisions.md) — recorded owner decisions.
- [0003-official-timetables.md](decisions/0003-official-timetables.md) — official Transtu timetables.
- [0004-rust-migration.md](decisions/0004-rust-migration.md) — migration and launch readiness.
- [0005-lfs-ci.md](decisions/0005-lfs-ci.md) — Git LFS in CI: implemented trimming and open proposals.
- [0006-parity-method.md](decisions/0006-parity-method.md) — parity method: comparison levels, accepted-diff ledger (JSONL canonical + generated markdown view), regeneration policy, and the non-blocking CI job.

## Reports

- [design-issues.md](reports/design-issues.md) — design review status.
- [fix_report.md](reports/fix_report.md) — tunables/fares, shared IDs and re-verification.
- [frontend-long-distance-qa.md](reports/frontend-long-distance-qa.md) — browser QA for long-distance trips.
- [geofabrik-vs-overpass-source.md](reports/geofabrik-vs-overpass-source.md) — read-only PBF vs Overpass area/bbox comparison.
- [golden-no-itinerary.md](reports/golden-no-itinerary.md) — evidence-only investigation of golden pairs with no itinerary.
- [mobile-contract-audit.md](reports/mobile-contract-audit.md) — mobile app routing-contract audit.
- [open-data-coverage.md](reports/open-data-coverage.md) — coverage of open data sources.
- [open-stations-assessment.md](reports/open-stations-assessment.md) — read-only lead-file, licence and matcher assessment.
- [open-data-coverage.json](reports/open-data-coverage.json) — machine-readable coverage data.
- [osm-bbox-route-diff.md](reports/osm-bbox-route-diff.md) — OSM bbox vs export route relations.
- [osm-bbox-route-diff.json](reports/osm-bbox-route-diff.json) — machine-readable relation diff.
- [perf-baseline-python.md](reports/perf-baseline-python.md) — Python transit API performance baseline.
- [phase1_report.md](reports/phase1_report.md) — resource gathering and station geolocation.
- [phase2_report.md](reports/phase2_report.md) — ordered stop tables per line.
- [phase3a_report.md](reports/phase3a_report.md) — geometry tracing and snapping.
- [phase3c_report.md](reports/phase3c_report.md) — Docker/K8s, Python oracle and E2E route test.
- [transtu-timetable-legibility.md](reports/transtu-timetable-legibility.md) — timetable image legibility.
- [data/](reports/data/) — JSON artefacts behind the phase 3C report.

## Reviews

- [road-routing-review-request.md](reviews/road-routing-review-request.md) — request for a road-routing review.

Numbers in reports are historical unless the report says they were re-measured.
