# Investigation and data tools

Run from the repository root. Use ../scripts/README.md for the small set of
maintained verification entry points. This directory also contains one-off
investigations; the presence of a file does not promise production support.

Start by reading a tool's imports, configuration, inputs and write operations.
Do not execute every file or assume --help is safe. In particular, coordinate
correction and artifact-promotion tools can change runtime inputs.

For the inspected station audit interface:

    python tool/audit_station_placement.py --json out/station-audit.json

This writes a report under ignored out/. Missing optional water/rail inputs
are reported as skipped checks, not evidence that placement is correct.
Review the report rather than silently applying coordinate corrections.
Do not run data-generating or correcting tools as part of a code-only review.
