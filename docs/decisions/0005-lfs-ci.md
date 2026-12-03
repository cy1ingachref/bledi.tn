# 0005 — Git LFS in CI (Q1d proposal)

Status: **LFS checkout trimming implemented (PR #116); the caching proposals,
release asset and scheduled live-geometry job below are still proposals, owner
choice pending.**

## Audit (2026-12-01)

`actions/checkout@v7` had `lfs: true` in 13 places across 10 workflows. Only the
transit pytest job needs `data/road_graph.npz`; the other 12 checkouts paid for
a 153 MB download they never used.

| Workflow / job | LFS before | LFS after | Why |
|---|---|---|---|
| `transit.yml` / `check` | yes | **yes** | pytest includes `test_lfs_check.py::test_real_files_are_not_pointers` and loads the real graphs through `Config.from_env()` |
| `ci.yml` / `check` (backend, web, mobile matrix) | yes | no | Rust accounts, npm web and Flutter checks; no graph reads |
| `accounts.yml` / `check` | yes | no | Rust accounts tests with Postgres; no graph reads |
| `web.yml` / `check`, `image` | yes (2) | no | npm checks and a web-only Docker build |
| `mobile.yml` / `analyze` | yes | no | Flutter analyze/test/build |
| `rust.yml` / `accounts-image` | yes | no | accounts image build; transit Dockerfile does not COPY the graph either |
| `data-pipeline.yml` / `check` | yes | no | ruff, mypy, seed/provenance/link scripts; none open the graph |
| `security.yml` / `scan` | yes | no | gitleaks/Semgrep/Trivy file scan; the LFS pointer is sufficient. `fetch-depth: 0` retained |
| `docker-release.yml` / `build` matrix | yes | no | image builds; `services/transit/Dockerfile` copies `rail_graph.npz` but not `road_graph.npz` |
| `e2e.yml` / `e2e`, `stack`, `csp-browser` | yes (3) | no | base compose runs in degraded mode and does not mount the graph |

**Jobs that need the graph today: only `transit.yml` / `check`.** A future
live-geometry browser job would also need it (see below). Per-PR CI stays
degraded by design; no live geometry was enabled in this change.

## Implemented (PR #116, commit `71073d1`)

- `actions/checkout` with `lfs: true` is now present in **only** `transit.yml`;
  the other 12 checkouts listed above were changed to `lfs: false` (default).
- `transit.yml` still pulls the 153 MB object because pytest checks the real
  file and loads both graphs. No workflow was switched to live geometry.

Everything below this point is **proposed, not implemented**.

## Proposal A (recommended) — actions/cache keyed on the LFS pointer oid

The pointer file in git is small and stable; its `oid sha256:` line identifies
the exact 153 MB content. Sketch:

```yaml
- uses: actions/checkout@v7                  # no lfs
- name: LFS graph cache
  id: graph
  uses: actions/cache@v4
  with:
    path: data/road_graph.npz
    key: road-graph-${{ hashFiles('data/road_graph.npz') }}
- name: Fetch LFS graph on a miss
  if: steps.graph.outputs.cache-hit != 'true'
  run: git lfs pull --include=data/road_graph.npz --exclude=''
- name: Verify the graph against its pointer oid
  run: |
    oid=$(git show HEAD:data/road_graph.npz | sed -n 's/^oid sha256://p')
    echo "$oid  data/road_graph.npz" | sha256sum -c -
```

`hashFiles` hashes the pointer text, so a changed oid changes the key; the
`sha256sum -c` step refuses a corrupt or stale cache entry. Pros: no new
published artifact, no change to repository data, bounded LFS traffic to first
use per oid. Cons: cache hit/miss logic in every job that needs the graph, and
the first run on a new oid still downloads from LFS.

## Proposal B — checksummed release asset

Publish the graph once per oid as an immutable GitHub Release asset with a
`.sha256` sidecar; CI downloads it and verifies with `sha256sum -c`. Pros:
predictable bytes and no reliance on LFS availability in CI. Cons: a 153 MB
binary must be published and versioned, the dataset licence is still unsettled
(`LICENSE.TODO`), and the owner has not approved publishing derived data as a
release asset. This needs an explicit owner decision before implementation.

## Scheduled / label-triggered live-geometry job (proposal only)

Do **not** make per-PR CI live. Add a separate job to `e2e.yml` gated by
`workflow_dispatch`, a weekly `schedule`, or an explicit `geometry` label:

- checkout **with** `lfs: true` (or restore the Proposal A cache),
- `docker compose -f docker-compose.yml -f docker-compose.geometry.yml up -d --build`,
- assert `/api/v1/health` reports `geometry_mode: "live"`,
- run `node e2e/route-qa.mjs http://127.0.0.1:8080` (the script already reads
  health and switches its R08 / La Marsa chip assertions accordingly).

This keeps PR feedback degraded and fast while giving the owner a recurring,
real live-geometry signal. Not implemented in Q1d.
