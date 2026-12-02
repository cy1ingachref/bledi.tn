# Scripts

Run commands from the repository root, using the environment documented in
../docs/quick-start.md. Inspect a script before executing it: this directory
mixes verification, network access, corpus recording, and data mutation.
Do not assume every script supports --help or is read-only.

## Starting points

- python scripts/check_lfs.py — detect road/rail LFS pointers; no data writes.
- python scripts/check_doc_links.py — validate README/docs relative links.
- python scripts/check_no_local_paths.py — inspect tracked files for local paths.
- python scripts/compare_parity.py --base-url http://localhost:8001
  replays the recorded corpus against a running candidate; does not rerecord it.

scripts/record_parity_corpus.py writes corpus files. Do not run it to make a
Rust comparison pass. tests/parity/manifest.json records degraded geometry
with the road graph absent and the rail graph loaded.

scripts/open_pipeline.py reads an open seed and writes a generated profile;
it is not a verification command. Review arguments and outputs first.

Do not mutate or move runtime files under data/ during source maintenance.
Tunis light rail and TGM remain metro. Never invent replacement route data.
The older routing prototype still has runtime data consumers; do not infer
that a historical-looking input is disposable.
