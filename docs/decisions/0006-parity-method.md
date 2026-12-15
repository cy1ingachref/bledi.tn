# 0006 — Parity method (implemented: phase 1 + phase 2a)

Status: **Partially implemented.** Phase 1 (ledger + validator + stale-golden check) and
phase 2a (ledger pointer split, descriptor classification, four-count stale summary, and
the non-blocking `parity` CI job) are implemented; **phase 2b (strict pointer coverage:
a diff is covered only if every changed path is under an accepted pointer and the replayed
value at each pointer matches its accepted sha256; PENDING covers nothing; descriptors
compared by shape+sha256; ledger rewritten with accepted sha256; CI paths filter; +8 unit
tests)** is implemented in this PR; phase 2 (manifest/commit stale detection,
regeneration execution, C3 blocking promotion) is pending. See §5 (CI) and §9 (log). Owner
approval for the ledger entries: Ashe, 2026-12-09 (G14 and G15-degraded); the G15-live
entry is **PENDING (owner to confirm)** and covers nothing until approved.

Context: branched from `origin/main` at `d92fe34` (#187). Chain since #178:
#182–#185 docs, #186 code (louage ids namespaced `louage_<id>`), #187 tests.
Scope: agent 1, docs only. Mobile work, W1b, D2 and any routing change are out of
scope. This ADR does **not** edit any corpus.

Conventions: numbers are tagged **[measured]** (verified by a command run for this
ADR) or **[doc]** (quoted from an existing doc/script). Any replay names the build
(`road_graph` loaded or missing). `scripts/check_doc_links.py` and
`scripts/check_no_local_paths.py` are run on the changed docs (see §8).

---

## 1. Purpose — what "parity" means, and what "93 identical" actually proves

**Parity** means the Rust backend and the Python baseline produce *semantically
equivalent* responses for the same requests, within declared tolerances, on the
same corpora. The corpora under `tests/parity/` are recorded HTTP request/response
pairs from a running transit service (`scripts/record_parity_corpus.py`), tagged
with `geometry.mode`, `data_profile`, `commit_sha`, `float_tolerance` and
`request_count`. A parity result is only meaningful together with its build
(geometry) and data profile.

**What the "93 identical" figures prove — and do not prove.** The headline figure
is a **self-replay / determinism check of the same implementation (Python against
Python)**, not cross-implementation (Python vs Rust) parity.

Evidence:
- The corpus is recorded from the **Python baseline**: `tests/parity/degraded/manifest.json`
  has `base_url: http://127.0.0.1:8000`, `user_agent: bledi-parity-recorder`,
  `request_count: 93`, `geometry: {mode: degraded, road_graph: missing, rail_graph: loaded}`,
  `commit_sha: b7e864c…`, `recorded_at: 2026-12-01T16:04:17Z`
  **[measured — read the manifest]**. The live manifest is the same 93 requests with
  `geometry: {mode: live, road_graph: loaded, rail_graph: loaded}`,
  `recorded_at: 2026-12-01T16:08:30Z` **[measured]**.
- `docs/decisions/0004-rust-migration.md:68` states it plainly:
  "**Python against itself: 93 identical, 0 accepted-diff, 0 regression**" **[doc]**.
  And `:90–92`: degraded 93 identical / 0 accepted / 0 regressions; live
  91 identical / 2 accepted / 0 regressions (two resampled polylines with identical
  endpoints and length inside 1%, one 0.1 s derived-timing rounding drift) **[doc]**.
- `scripts/compare_parity.py` replays the recorded corpus against a "second base
  URL" and compares structurally (`compare`, `compare_corpora`) **[doc]**. In the
  published figures that second URL is the *same Python service*, so the result is
  determinism/self-consistency, not Rust==Python **[doc — compare_parity.py:2–9,
  202–213; manifest base_url is Python]**.
- Cross-implementation parity is measured **separately** and is *not* the "93
  identical" figure: **R3b** (core Dijkstra vs the 54-pair × 9-strategy fixture in
  `tests/parity/router` via `scripts/gen_router_fixtures.py` — e.g. fastest
  9 identical / 45 diff of 54) and **R3c** (planner presentation, 54 golden pairs
  fastest strategy: 16 matched / 38 differ, **not accepted** — needs an
  `expand_path` port or per-diff owner approval before cutover)
  **[doc — 0004:124–149]**.

So "93 identical" = the Python backend reproduces its own recorded responses
deterministically (and live geometry resampling yields 2 classified accepted diffs).
It does **not** establish Rust==Python; the Rust parity is incomplete (R3b/R3c
diffs not accepted).

| Figure | Build (road / rail) | Result | What it proves |
|---|---|---|---|
| degraded 93 identical | missing / loaded | 93 / 0 / 0 | Python self-replay determinism (degraded geometry) **[doc 0004:90; manifest [measured]]** |
| live 91 identical / 2 accepted | loaded / loaded | 91 / 2 / 0 | Python self-replay determinism (live geometry; 2 resampling/rounding diffs accepted+classified) **[doc 0004:91]** |
| R3b fixture (per strategy) | — | e.g. fastest 9 / 45 | Rust vs Python on fixtures — DIFFS, not accepted **[doc 0004:138–148]** |
| R3c planner presentation | — | 16 matched / 38 differ | Rust vs Python presentation — DIFFS, not accepted **[doc 0004:126–131]** |

---

## 2. Four comparison levels

Each level: exact definition, inputs, comparator, pass rule. Then which exist today.

- **Level A — Structural shape.** Definition: the parsed JSON *shape* matches —
  keys, types, nesting, list lengths; dict key order ignored, list order preserved.
  Inputs: recorded vs replayed corpus entries. Comparator: recursive shape walk
  (`compare_parity.py::compare`). Pass rule: same shape; a missing/extra key or a
  list-length change is a regression unless ledger-accepted. **Exists today: YES**
  (compare_parity.py is structural).
- **Level B — Field equality with tolerances.** Definition: shared scalar values
  equal within tolerance — floats rel+abs `1e-6` by default; geometry-derived
  scalars (`time_seconds`, `duration_s`, `distance_m`, `straight_m`) inherit the
  live 1 % path-length tolerance; volatile fields (`elapsed_s`, `body_sha256`)
  excluded before comparison. Inputs: same entries. Comparator: `compare_parity.py`
  tolerance + `GEOMETRY_DERIVED_FIELDS` + `VOLATILE_FIELDS`. Pass rule: every
  shared scalar within tolerance; a float outside tolerance in a non-accepted path
  is a regression. **Exists today: YES** (`compare_parity.py:43–58, 179–198`).
- **Level C — Itinerary identity.** Definition: the *semantic itinerary* is the
  same journey — same ordered leg modes/lines, same from/to stops (by id or
  resolved name), same order/transfer count, under the geometry rules (live:
  endpoints exact + path length ≤ 1 %, intermediate vertices not compared). Inputs:
  route/plan itineraries (not raw envelopes). Comparator: a semantic itinerary
  normalizer + differ (**not implemented today**; compare_parity.py compares raw
  JSON, not a normalized itinerary identity). Pass rule: identical normalized
  itinerary, or a classified accepted leg-level diff. **Exists today: NO — new.**
  (Structural replay catches many itinerary diffs as regressions but conflates
  presentation with identity — see R3c's 38 diffs [doc 0004:126–131].)
- **Level D — Behavioural / golden pairs.** Definition: behaviour under a scenario
  (allowed modes, objectives, transfer penalty, caps, edge cases) produces the
  expected *outcome* (e.g. fastest strategy chosen, ride count, mode) compared as
  semantic results, not response equality. Inputs: behavioural fixtures (the
  54-pair × 9-strategy `tests/parity/router` fixture, `gen_router_fixtures.py`)
  and scenario expectations. Comparator: a behavioural assertion harness (expected
  vs actual), not the HTTP corpus comparator. Pass rule: expected behaviour
  matches, or ledger-accepted. **Exists today: PARTIAL** — the R3b router fixtures
  exist and are compared per strategy [doc 0004:133–149], but there is no single
  codified "behavioural level" runner/ladder; the HTTP corpus (A/B) is the main
  automated comparator. So A/B exist; C and D are new (D partially exists as R3b
  fixtures, not codified).

**Summary:** A and B exist today (compare_parity.py). C (itinerary identity) and D
(behavioural/golden pairs) are new. The accepted-diff ledger (§3) is also new
(`ACCEPTED_DIFF_PATHS` is empty today [doc — compare_parity.py:60], so any diff
currently fails as a regression).

---

## 3. Accepted-diff ledger

**Rule:** a diff is accepted **only** by an explicit ledger entry. No diff is
silently accepted. Today the code allowlist is empty, so every diff is a regression
[doc — compare_parity.py:60 `ACCEPTED_DIFF_PATHS = frozenset()`]. The ledger is the
human-approved record of *expected* diffs (cause, PR, expiry), separate from — and
feeder to — the code allowlist.

**Format** (one entry per diff; ledger file is an option in §6a): `id`, `file` (a list of
corpus-file items, each with a `pointers` list of `{pointer, sha256}` — the accepted
canonical-JSON sha256 of the replayed value at that pointer), `pairs affected`,
`before`/`after` (concrete values), `cause`, `PR`, `owner approval` (who/when), `expiry or
review date`. **Strict coverage (step 1):** a diff is covered only if (a) every changed
path is under one of the entry's pointers for that corpus file, and (b) the replayed value
at each pointer matches the accepted sha256 (canonical JSON). An entry whose
`owner_approval` starts with **PENDING covers nothing** (step 2). Descriptors (no stored
body) are compared by shape and sha256 (step 6): a sha256 match is content-verified
identical; a sha256 mismatch with the same shape is not comparable (old content not
stored, so sha256-only regression detection is unreliable); a shape mismatch is a
structural regression.

**Seed entry for the #186 case.** The #186 commit message states:
"Corpus re-run (degraded+live): G14/G15 itineraries corrected — the bogus
~1019/1106 m walk to 'Hopital Militaire' (near the louage hub) is replaced by the
correct ~149/235 m walk to Place Barcelone Sud and the duplicate gap is removed"
**[doc — quoted from commit `787b952` message]**. But: `git show --stat 787b952
-- tests/parity/` shows **no** file under `tests/parity/` changed
**[measured]**, and `git log d92fe34 -- tests/parity/` shows only #115/#114/#97
after #97 — i.e. **no corpus file has changed since the dual-corpora PR #115
[measured]**. So the code changed the G14/G15 itineraries, but the corpus still
holds the old values (stale for G14/G15). This is exactly a ledger case: if replayed
against post-#186 code, G14/G15 would be diffs (walk distance + station changed,
duplicate gap removed) — accepted, not regressions.

What the entry would look like (illustrative; **no ledger file is created and no
corpus is edited**):

```yaml
- id: [G14, G15]
  file: tests/parity/degraded/corpus_golden.jsonl.gz
        tests/parity/live/corpus_golden.jsonl.gz   # both, per the #186 message
  pairs_affected: 2
  before: walk to "Hopital Militaire" (near the louage hub) ~1019 m (degraded) / ~1106 m (live)
  after:  walk to "Place Barcelone Sud" ~149 m (degraded) / ~235 m (live); duplicate gap removed
  cause: #186 namespaced louage candidate ids (louage_<id>), changing end-station/
        destination resolution near the moncef_bey louage hub
  pr: #186
  owner_approval: PENDING (owner to sign)
  expiry_or_review: re-review at next corpus regeneration or 2027-03-09, whichever first
```

**Open discrepancy (flag, not resolved here):** the #186 message claims a "corpus
re-run" but `git` shows no `tests/parity` change in #186 or since #115
**[measured]**. Either a re-run was intended but not committed, or the message is
stale. The ledger entry plus a reconcile question for the owner (§7). No corpus is
edited.

---

## 4. Corpus regeneration policy

- **Who may regenerate:** the owner, or a named delegate, after review — not
  arbitrary agents/PRs.
- **When:** when code/data *intentionally* changes itinerary semantics (like #186)
  or on a schedule. Never to "fix" a failing diff without a ledger entry: a diff is
  resolved by accepting it (ledger) or fixing the code — never by silently
  re-recording.
- **How reviewed:** diff the **decoded** corpora (parse JSONL, compare decoded
  bodies via `compare_parity.py` / a decoded diff), **not gzip bytes** (gzip mtime,
  level and compression can differ; the recorder uses `mtime=0` but the content is
  what matters). Show a decoded before/after per pair (identical/accepted/regression
  with JSON paths); owner reviews and signs.
- **Live vs degraded sync:** the two corpora are geometry-tagged
  (`manifest.geometry.mode`; degraded = road missing/rail loaded, live = road
  loaded/rail loaded, both commit `b7e864c`, 93 requests **[measured]**). Keep them
  in sync by recording **both** from the same source commit and `data_profile`
  (`legacy`) in the same change; never compare across geometry modes — 0004:108–117
  notes degraded-vs-live is not a parity gate (26 identical / 2 accepted / 65
  regressions, mostly list length) **[doc]**.
- **Stale-golden detection:** (a) manifest `commit_sha`/`data_profile`/`geometry`
  vs the current commit/geometry — **phase 2, not implemented**; (b) replay the corpus
  against the current build and flag any pair whose decoded response now differs
  **without** a ledger entry (i.e. would be a new regression = stale golden) —
  **implemented in phase 1** via `scripts/stale_golden_check.py` (both builds, decoded
  diff, ledger coverage, non-zero only for uncovered diffs, `--report-only` flag).
  Manifest/commit stale detection and the CI wiring remain phase 2.
- **Louage_ id contract change (corpus-visible):** the #186 change (bare ids →
  `louage_<id>`) changes node ids in responses (louage stand ids in itineraries),
  so any corpus containing louage stand ids is corpus-visible and must be
  **classified** (accepted via ledger, or re-recorded) — never treated as a
  regression. The #186 ledger entry above covers this.

---

## 5. CI design

A **non-blocking** job gated by `BLEDI_REQUIRE_PARITY=1` (and the existing
mobile-live style opt-in label if sensible — 0005 shows a label/geometry opt-in
pattern **[doc]**). 

- **What it runs:** on demand (`workflow_dispatch` or the label/env); checkout with
  LFS if live geometry is needed (the 153 MB `road_graph.npz` — 0005 notes only
  `transit.yml`/`check` needs it today **[doc]**); start the Rust backend and the
  Python baseline; replay the canonical corpora (degraded + live) via
  `compare_parity.py` against each; report identical/accepted/regression + diff
  classes; emit artifacts (JSON reports, decoded diffs, a ledger cross-check that
  every regression has a ledger entry else fail the job, and the build/geometry
  manifests).
- **Runtime budget:** e.g. < 10 min per corpus (build both backends + replay 93
  pairs); degraded fast, live behind the opt-in (graph download).
- **Artefacts:** comparison JSON reports, decoded diffs, ledger cross-check, build/
  geometry manifests, the replayed-vs-recorded summary per corpus.
- **Promote to blocking when:** (a) the ledger is in place and every historical diff
  is either accepted or fixed; (b) Rust parity (R3b/R3c) diffs are resolved or
  fully ledger-accepted with owner approval; (c) the job is stable/flake-free over
  N runs; (d) runtime within budget; (e) owner signs off. Until then non-blocking
  (informational), like the mobile-live opt-in pattern in 0005.

**Phase 2a — implemented (non-blocking CI job).** `.github/workflows/transit.yml` gains a
`parity` job: non-required (the repo has no required-checks config) and `continue-on-error`,
gated by the opt-in `parity` PR label (same style as the mobile-live/e2e label gates) and run
with `BLEDI_REQUIRE_PARITY=1` in its env. It runs `scripts/parity_ledger.py validate`
(always, cheap) and `scripts/stale_golden_check.py` — degraded on the label (~14 s) and live
too (~301.7 s measured ≈ 5 min, within the ADR <10 min/corpus budget) — and uploads the diff
reports as the `parity-diff-reports` artefact. It never blocks a merge (continue-on-error,
not required). Decision: live is included in the label job because the measured 301.7 s fits
the <10 min budget; if the owner prefers it off the hot path, move the live step to
`workflow_dispatch`/schedule. The stale check classifies descriptor bodies (R03/R08/R16) as
"not comparable (fingerprint only)" so they never fail it, and exits non-zero only for real
diffs not covered by the ledger.

**Phase 2b — implemented (strict coverage; follow-up to #190).** `.github/workflows/transit.yml`:
the `paths` filter now includes `scripts/parity_*.py`, `scripts/stale_golden_check.py`,
`tests/parity/**` and `docs/parity-ledger.md` so ledger/code/doc changes trigger the check;
and the `check` job is skipped on `labeled` events (`if: github.event.action != 'labeled'`,
since a label can re-trigger the `parity` job without rerunning the full check). The `parity`
job runs `scripts/parity_ledger.py validate` (always, cheap — now including the strict
corpus pinning: pointer resolves, accepted sha != stored) and
`scripts/stale_golden_check.py` (degraded + live), and uploads the diff reports as the
`parity-diff-reports` artefact. It still never blocks a merge (continue-on-error, not
required), and its steps are read individually (continue-on-error can hide a failure).

---

## 6. Options and trade-offs

**(a) Ledger location and format**
- A1 markdown ledger in `docs/` — human-readable, reviewable in PR. Pros: ADR-friendly.
  Cons: not machine-parseable for CI gating.
- A2 JSONL ledger (`tests/parity/ledger.jsonl`) — machine-readable; CI can enforce
  "every regression has an entry". Pros: automatable. Cons: less readable, needs schema.
- A3 both (JSONL canonical + generated markdown view). Pros: automatable + reviewable.
  Cons: dual-source drift risk.
- **Recommendation: A2** (JSONL canonical) with a generated markdown view; risk:
  schema drift/generation complexity, mitigated by a generator + CI check.

**(b) Regeneration policy**
- B1 owner-only, on semantic change, reviewed via decoded diff, both geometries
  re-recorded together. Pros: controlled, no silent updates. Cons: slow, owner bottleneck.
- B2 maintainer/agent-initiated with owner approval per PR. Pros: faster. Cons: risk
  of casual re-records masking regressions.
- B3 automated re-record on schedule + diff review. Pros: fresh. Cons: risk of
  absorbing regressions into goldens; dangerous for parity.
- **Recommendation: B1** (owner-only, on semantic change, both geometries, decoded-diff
  review); B2 as a controlled variant with explicit per-PR owner approval; avoid B3
  (auto-absorbing). Risks: owner bottleneck (B1); masking (B3 — rejected).

**(c) Blocking vs non-blocking**
- C1 non-blocking now (`BLEDI_REQUIRE_PARITY=1` / label opt-in), promote later.
  Pros: no blocking on incomplete Rust parity; informational signal. Cons: easy to ignore.
- C2 blocking immediately. Pros: enforces parity. Cons: blocks on unfinished R3b/R3c
  diffs (not accepted) — would block merges today; inappropriate pre-ledger.
- C3 blocking for Python self-replay/determinism (A/B) only, non-blocking for Rust
  cross-implementation (C/D). Pros: gates determinism (solid) while leaving Rust
  parity gradual. Cons: two-tier complexity.
- **Recommendation: C1 now**, promote via C3 (block determinism A/B when stable +
  ledger complete; keep Rust C/D non-blocking until diffs resolved/accepted). Risks:
  C1 signal ignored; C3 tiering complexity.

---

## 7. Open questions for the owner — and what is NOT decided here

Open questions:
- The #186 discrepancy (§3): message claims a "corpus re-run" but git shows no
  `tests/parity` change in #186 or since #115 — was a re-run intended/omitted? Does
  the ledger need a "reconcile" entry, or should the corpus be re-recorded (owner approval)?
- Ledger location/format: confirm A2 (JSONL canonical + markdown view) vs A1/A3.
- Regeneration authority: confirm owner-only (B1) vs a named delegate.
- Promotion criteria sign-off (C3 tiering).
- Whether the `louage_<id>` contract change should also be back-applied to older
  corpora, or they remain historical.

**Explicitly NOT decided here** (owner calls, out of scope): walk cap/penalty values;
the pure-taxi filter rule; the identical origin/destination rule (see
`docs/reports/golden-no-itinerary.md:268–289` — 0.0 min / 1 leg for identical o/d,
and the option 1/2/3 for the identical-o/d rule); name normalisation rules. These
are separate decisions, not part of this ADR's method.

---

## 8. Commands run and evidence (this ADR)

Read-only; no script that modifies tracked files was run. `check_doc_links.py` and
`check_no_local_paths.py` are run on the changed docs at the end.

```
git show --stat 787b952 -- tests/parity/      -> (no files)      [measured]
git log d92fe34 -- tests/parity/              -> #115 #114 #97    [measured]
cat tests/parity/degraded/manifest.json       -> degraded, road missing/rail loaded,
                                               commit b7e864c, 93, 2026-12-01T16:04:17Z  [measured]
cat tests/parity/live/manifest.json           -> live, road loaded/rail loaded,
                                               commit b7e864c, 93, 2026-12-01T16:08:30Z  [measured]
git show 787b952 | grep -i "Hopital Militaire|Barcelone Sud|1019|1106|duplicate gap"
                                             -> the #186 message quote (G14/G15 correction)  [measured]
grep ACCEPTED_DIFF_PATHS scripts/compare_parity.py   -> frozenset()  [doc]
```

Not verified / could not verify: I did not run a fresh corpus replay or re-record
(design-only; would risk touching tracked data). The exact current corpus bytes for
G14/G15 were not re-parsed (an inline parse attempt failed on a heredoc/venv quirk);
the before/after is taken from the #186 commit-message quote plus the git fact that
no corpus file changed. Builds named for any replay are the two manifests above
(degraded: road missing/rail loaded; live: road loaded/rail loaded).

---

## 9. Phase 1 implementation (this change)

Implemented (docs + scripts + one ledger entry; no corpus/CI/routing edits):

- Ledger: `tests/parity/ledger.jsonl` (JSONL canonical, one entry for G14/G15 after
  #186, covering both the `degraded` and `live` golden corpora) + generated
  `docs/parity-ledger.md` (JSONL canonical; `scripts/parity_ledger.py render` writes
  the view). The entry's `after` values are MEASURED by replaying G14/G15 with the
  current Python router in both builds. Note: live G15 itin[2] is now a 2-leg walk
  (3585 m + 2840 m), not 235 m to Place Barcelone Sud — the corrected 235 m option
  is at itin[1] (deviation reported to the owner).
- Validator `scripts/parity_ledger.py validate` (and `render`): schema (required
  fields, no unknown fields), duplicate ids, expired review dates, corpus file paths
  that do not exist, and that the markdown view is up to date with the JSONL. Exit
  non-zero on failure with a clear message.
- Stale-golden check `scripts/stale_golden_check.py`: replays a corpus group (default
  golden) against the current Python router in both builds (degraded: road missing;
  live: road loaded), decodes the stored corpus (not gzip bytes), and prints per pair
  identical / differs (with changed fields) / covered by a ledger entry. Exit non-zero
  only for diffs NOT covered by the ledger; `--report-only` forces exit 0. Never writes
  to `tests/parity` or any tracked file. Measured runtime: degraded ~26 s, live ~302 s
  (loads the 152 MB road graph; within the ADR <10 min/corpus budget). Both
  `road_graph.npz` and `rail_graph.npz` are real data in this checkout (LFS-tracked but
  pulled, not pointers), so both builds replay.
- Results (golden group, 54 pairs per build): degraded 50 identical / 2 covered (G14,
  G15) / 2 not-covered (R03, R16); live 49 identical / 2 covered (G14, G15) / 3
  not-covered (R03, R08, R16). The not-covered entries are corpus descriptor
  artifacts (recorded body is `_fingerprint`/`bytes`/`sha256`/`shape`, not the
  route/plan response), not code regressions — they need re-recording (owner,
  regeneration policy B1) or a ledger entry, phase 2 (no corpus edits here). The
  plain check exits 1 solely for those; `--report-only` exits 0.
- Tests: `services/transit/tests/test_parity_ledger.py` (16 tests: decode/diff/coverage
  on small fixtures; validator schema/duplicate/expiry/missing-file/markdown-stale).
  Full suite 342 passed (326 baseline + 16). `lint-imports` KEPT; `check_doc_links.py`
  and `check_no_local_paths.py` OK.

Phase 2a (this change, follow-up to #189): ledger split into 3 precise entries (G14 both
builds `/itineraries/2`; G15-degraded `/itineraries/2`; G15-live its own entry with
`/itineraries/1` + `/itineraries/2`, owner_approval "PENDING (owner to confirm)"); validator
duplicate rule changed to (pair id + corpus file) so a pair may span builds (and corpus paths
resolve against the repo root, not cwd); stale check now classifies descriptor bodies as
"not comparable (fingerprint only)" and prints a four-count summary (identical /
differs-covered / differs-uncovered / not-comparable), exiting non-zero only for uncovered
real diffs; non-blocking `parity` CI job added to transit.yml (§5); +5 unit tests (21 in
test_parity_ledger.py). Full suite 347 passed (was 342 at #189 = 326 baseline + 16; +5 new).

Phase 2b (this change, follow-up to #190): strict coverage in `ledger_covers` (a diff is
covered only if every changed path is under an accepted pointer AND the replayed value at
each pointer matches its accepted sha256; PENDING covers nothing); the validator enforces
the strict schema (file items with `pointers` = [{pointer, sha256}], sha256 64-hex, pointer
resolves in the corpus for the entry's id, and the accepted sha differs from the stored
corpus value) and the markdown render shows pointer -> accepted sha256; the stale check
compares descriptors by shape+sha256 (sha256 match = identical; sha256 differ + shape
match = not_comparable with the evidence that sha256-only regression detection is
unreliable because the old body is not stored; shape mismatch = structural regression);
the ledger is rewritten to the strict schema (3 entries: G14 both builds `/itineraries/2`;
G15-degraded `/itineraries/2`; G15-live `/itineraries/1` + `/itineraries/2`, owner_approval
PENDING) with the G15-live before/after rewritten from the decoded corpus and a fresh live
replay (see below); `transit.yml` paths filter + skip the `check` job on `labeled`;
+8 unit tests (test_parity_ledger.py now 29: the 6 step-3 coverage cases — itineraries
deleted, error body, change outside the pointer, different value inside the pointer, pending
entry, valid accepted case — plus validator pinning/does-not-resolve/no-op-sha cases).

Results (golden group; strict coverage; PENDING covers nothing; descriptors not-comparable
with shape/sha256 evidence): degraded 50 identical / 2 differs-covered (G14, G15) / 0
differs-uncovered / 2 not-comparable (R03, R16); live 49 identical / 1 differs-covered
(G14) / 1 differs-uncovered (G15-live, PENDING) / 3 not-comparable (R03, R08, R16).
Total 99 identical / 3 differs-covered / 1 differs-uncovered / 5 not-comparable. The live
stale check FAILS on G15 (the G15-live entry is PENDING and covers nothing) — correct,
not worked around; the degraded check passes. The not-comparable descriptors are the
corpus descriptor artifacts (recorded body is `_fingerprint`/`bytes`/`sha256`/`shape`, not
the route/plan response), never regressions.

G15-live before/after (rewritten from the decoded corpus + a fresh live replay; index 1 and
2, stored vs replayed, mode+distance; the 2840 m leg: stored = taxi (type 'taxi'), replayed
= walk (type 'walk')): index 1 stored 12 legs (walk 1106 + walk 57 + nine metro
770/2105/905/1090/695/1171/661/1845/889 + walk 2678) -> replayed 12 legs (walk 235 + metro
1274 + nine metro 770..889 + walk 2678); index 2 stored 7 legs (walk 1106/57/853/1403/3810/
515 + taxi 2840, dur 107.0) -> replayed 2 legs (walk 3585 + walk 2840, dur 85.7). The old
"before" wrongly called index 1 a "3-leg bus 1106/57/853" (there is no 853 in index 1; that
853 belongs to index 2) and the "after" wrongly called index 1 a bare "235 m option" (it is
a 12-leg option). G14/G15-degraded before/after were already accurate and are unchanged;
their owner_approval text is unchanged ("Ashe, 2026-12-09").

Step 6 (descriptors never compared before): R03/R16 (both builds) and R08 (live) now compare
by shape and sha256 — shape matches (nested signature counts+keys) but sha256 differs (old
body not stored), so they are not_comparable with the evidence that sha256-only regression
detection is unreliable (cannot distinguish volatile fields such as elapsed_s from a real
regression); R08 (degraded) is a real response (identical). This is the evidence-based
answer to "compare by shape and sha256, or explain why that is unreliable": shape is
reliable (matches), sha256-only regression detection is unreliable (old content not stored).

Phase 2 remaining (not here): manifest/commit stale detection, regeneration execution (B1),
and the C3 blocking promotion. (The CI job itself is now implemented in 2a/2b.)

---

*Status: phase 1 implemented (ledger + validator + stale-golden check) and phase 2a
implemented (ledger pointer split, descriptor classification, four-count stale summary,
non-blocking `parity` CI job); phase 2b implemented in this PR (strict pointer coverage,
PENDING covers nothing, descriptors compared by shape+sha256, ledger rewritten with accepted
sha256, CI paths filter + skip check on labeled, +8 unit tests); phase 2 (manifest/commit
stale detection, regeneration, C3 promotion) pending. Owner approval: Ashe, 2026-12-09
(G14 + G15-degraded entries); G15-live entry PENDING (owner to confirm, covers nothing).*