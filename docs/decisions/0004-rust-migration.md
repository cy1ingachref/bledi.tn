# Decision 0004 — Rust migration and launch readiness

Status: accepted plan, execution pending. Date: 2026-11-29.

Based on `docs/rust_routing_port_plan.md` and the handoff
`bledi-rust-migration-and-quality-handoff.md` (basis `origin/main` 4cd3140).

## Plan decisions

1. **Parity before speed.** The Python transit service stays behind the gateway
   until the Rust service reproduces its responses on a recorded corpus
   (R0). Python is frozen to bug fixes only during the migration.
2. **No big-bang rewrite.** Build `services/transit-rs` (five crates mirroring
   `services/accounts`), replay the corpus, canary with a configurable split,
   then cut over. Rollback is one config line.
3. **io_uring is optional, off by default** (`tokio-uring` as a feature).
   Routing is CPU-bound; startup reads are one-off; graph files load with
   `memmap2`.
4. **Shared `bledi-common`** crate: CORS (no `*`), fixed-window rate limiter,
   trust-proxy client-IP logic, error type, env helpers. Accounts and transit
   use it; no duplicated code.
5. **Contract-first.** OpenAPI generated from Rust (`utoipa`) diffed against
   FastAPI's `openapi.json` in CI; `/api/v1` paths and JSON shapes unchanged.
6. **Data profiles and overlay from day one:** `DATA_PROFILE=legacy|open`,
   `TIMETABLE_SEASON` overlay, `estimated` flag, `mode_defaults`. Tunis light
   rail and TGM use mode **metro** (owner decision, Nov 2026).
7. **Retire the `services/routing` prototype** once `transit-rs` covers it,
   including the nginx `/routing/` route and its Dockerfile.
8. **PR order:** Track C README + D9 doc drift (this decision's first PR),
   then R0 baseline/corpus, R1 scaffold + common, R2-R5 ports with parity
   evidence, R6 replay/canary, R7 cutover, R8 performance. Track B/D items
   interleaved so each PR stays small.

## Owner gates (still open — do not guess)

- Performance targets in the handoff section 2 (confirm or change).
- Canary length and cutover approval.
- Production hosting target (single VM or Kubernetes).
- Legal drafts: who reviews privacy policy and terms.
- Data-license stance and cutover thresholds.
- Tracking-service privacy parameters.

## Non-goals for this PR

No Rust code is added here; this PR only lands the README/licensing rewrite,
the D9 doc-drift fixes, the documentation link check and this decision record.

## Accepted diffs

None yet. Any itinerary difference found during R3 replay must be recorded here
with the owner's approval before cutover.
