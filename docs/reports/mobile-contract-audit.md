# Mobile contract audit — apps/mobile vs the web routing contract

Read-only audit of the Flutter app (`apps/mobile`) against the honest routing
contract the web app follows. **Docs-only PR: no app code changes.** Each item
gives `file:line`, how it was verified, and a severity.

Verification legend: **[read]** = read the source; **[test]** = a repo test covers
it (M0 suite); **[ran]** = executed against a running backend (no backend was
started for this audit — nothing here was live-verified beyond the baseline).

Baseline for this audit: commit `ed93b4b` (origin/main), the M0 worktree
(worktree path omitted by the repo's local-path gate).

## M0 baseline (this commit, before the audit)

| Command | Result |
| --- | --- |
| `flutter pub get` | ok (134 packages) |
| `flutter analyze` | No issues found! (exit 0) |
| `dart format --set-exit-if-changed .` | Formatted 43 files (0 changed) (exit 0) |
| `flutter test --exclude-tags integration` | **67/67 passed** (exit 0) |

The "67 tests" figure is correct. One suite prints 5 `Easy Localization` warnings
(`bus`, `metro`, `tram`, `rail`, `louage` not found) from the label test that
does not initialise the locale; the tests still pass because the fallback returns
a non-empty key. That warning is a symptom of item 8 (the `tram` key is genuinely
missing from the locale files; the other four are a test-isolation artefact).

## 1. Modes — include/exclude, TGM and louage labelling — **High**

- The selector claims the choice reaches the backend as `modes_include`
  (`transport_selector.dart:10-13`, doc in `providers.dart:257-258`), and
  `fetchRoutePlan` does send `modes_include`/`modes_exclude`
  (`routing_repository.dart:71,73`).
- **But the live path never calls `fetchRoutePlan`.** `RoutingNotifier`
  `.routeCurrentSelection` calls `findTransitRoute` → `GET /api/v1/route/transit`
  (`providers.dart:306-313` → `routing_repository.dart:25,95-105`) and passes no
  modes. So the user's chip selection is **not forwarded**; the backend default
  set decides which modes can appear. To honour a selection the app must either
  send `modes_include` (via `/route/plan` or an extended `/route/transit`) or
  confirm `/route/transit` defaults to the full `TransportMode.selectable` set
  (`bus, metro, tram, rail, louage`, `station.dart:159-165`).
- Labelling is correct: `TransportMode.fromName` maps `tram`→tram, `louaj`→louage,
  `subway`→metro, and line ids like `metro_56_tgm` / `louage_red` resolve
  correctly (`station.dart:180-219`); `apiValue` round-trips
  (`station.dart:146-154`). TGM is metro/tram, not bus. Covered by
  `transport_mode_test.dart` (passes).
- Caveat: the `tram` label key is missing from all locales (item 8), so the tram
  chip currently renders the raw string "tram".

## 2. `geometry_complete` / `gaps` from `/route/plan` — **High**

- The app calls `/route/transit`, not `/route/plan` (item 1), so the
  `/route/plan` contract fields are not consumed at all. `geometry_complete` and
  `gaps` appear in neither the `Itinerary` nor `RouteStep` model
  (`itinerary.dart:78-239`) nor anywhere in `lib/` (grep clean).
- When geometry is missing, `RouteStep.path` silently falls back to a straight
  `[start, end]` line (`itinerary.dart:203-216`); `followsRealPath` is simply
  `geometry.length >= 2` (`:219`). The map draws `continuousPath`, i.e. the
  straight line — a gap is drawn as a straight segment with no notice.
- `Itinerary.hasRealGeometry` exists (`:317`) but no UI reads it to warn. There is
  no user-visible notice when geometry is absent. **[read]** This is precisely the
  behaviour the contract wants to avoid: add a completeness flag and show a
  notice; never draw a straight gap silently.

## 3. `estimated` and `wait_min` — **Medium**

- `wait_min` is not in the model or code (grep clean): the app never parses or
  shows a boarding wait. **[read]**
- Per-step duration: `estimatedDurationMin` (`itinerary.dart:185-191`) returns
  `durationMin` when > 0, else straight-line distance at
  `_assumedSpeedKmh` (walk 4.5, metro 32, train/rfr 70, bus 18 km/h;
  `:167-178`). The backend populates `duration_min` on the itinerary, not per step
  (`:70-73` comment), so **every** per-step figure is a straight-line estimate,
  shown with a `~` prefix in the UI (`routing_panel.dart:181-188`).
- null/NaN: `Itinerary.durationMin` is a required non-nullable double; a null/
  missing value throws during decode and is caught as an error state
  (`providers.dart:340-343`) rather than rendered as NaN. The estimate returns 0
  for zero-length steps and never produces NaN (speeds are positive). The real
  gap is the absent `wait_min` and the straight-line basis of the per-step times,
  not NaN rendering.

## 4. Invented numbers — **Medium**

- The invented numbers are real and used: per-step `estimatedDurationMin` and
  `_assumedSpeedKmh` (`itinerary.dart:167-191`), and `AppConstants.walkSpeedKmh
  = 4.5` (`constants.dart:48`). The backend walk speed is 1.4 m/s = **5.04 km/h**;
  the app uses 4.5 (as the default arg of `estimatedDurationMin`; the UI calls
  `step.estimatedDurationMin()` with the default). **[read]**
- When the backend gives a duration it is used for the **total**
  (`routing_panel.dart:104` shows `itinerary.durationMin`, the backend
  `duration_min`). Per-step the backend gives none, so the estimate always applies —
  but it is marked `~` (not presented as a timetable fact). The honest caveat is
  that the estimate is straight-line distance, not road geometry, so it can be far
  off on winding routes; the code concedes this at `itinerary.dart:182-184`.

## 5. Steps — one ride leg per step; walk-step endpoint — **Medium / backend-check**

- Each `RouteStep` is one tile (`routing_panel.dart:68-69,168-264`); a ride tile
  shows its line (`title = step.line ?? label`, `:179`). Whether intermediate
  stations on a long ride are separate steps is a backend-payload property, not
  client-controlled; the app derives intermediate milestones from the steps
  (`itinerary.dart:269-294`). **[read]**
- Walk-step endpoint: the label prefers `toName` (station) over `stopName`
  (which for a walk is instructional text such as "Marcher 869 m…", per the
  `endLabel` comment `itinerary.dart:127-140`), and the geometry end is the step's
  `end`. So IF the backend sets a walk leg's `to_name` to the next boarding stop,
  the UI shows that stop; if it sets the trip destination, it shows the
  destination. The client cannot correct a wrong `to_name`. **[read — needs
  backend verification of the walk-leg `to_name` contract]**

## 6. Timeouts and states — **Medium**

- One 20 s timeout for connect/send/receive (`constants.dart:51`,
  `api_client.dart:30-34`) vs the web's 30 s + progress after 3 s + retry. No
  progress indicator, no retry. **[read + baseline]**
- States in `routeCurrentSelection`: backend `error` → message; empty/degenerate →
  `no_route`; any exception (timeout/connection via `ApiException`) →
  `_message(e)` (`providers.dart:315-343`). The UI `_ErrorBody` offers a **Close**
  button, not Retry (`routing_panel.dart:286-289`), even though a `retry` key
  exists and is used in the station search (`station_search_sheet.dart:221`).
  Empty-result, server-error, malformed-JSON (shape throw → error), offline and
  timeout are distinct code paths, but messages are passed through raw English
  (`_errorText` returns `raw`, `routing_panel.dart:75-80`), not i18n'd. **[read]**
- Stale requests are **not cancelled**: no request id/generation/cancel token in
  the notifier or routing widgets, so a late response can overwrite a newer one.
  **[read]**

## 7. Base URL — owner decision

- Default `apiBaseUrl = http://localhost:8000` — the **transit routing backend**,
  not the web gateway `:8080` (`constants.dart:16-19`); the settings hint is the
  hardcoded `http://localhost:8000` (`settings_screen.dart:64`). **[read]**
- Android emulator needs `http://10.0.2.2:8000`; a physical device needs the LAN
  IP on `:8000`. Neither is surfaced in the hint. **[read]**
- Recommendation (owner to confirm): keep the default on `:8000` (the routing
  service the app actually consumes) rather than the `:8080` web gateway — the
  gateway is the web proxy and mobile should hit the routing API directly. At the
  same time the hint should mention the emulator `10.0.2.2` and LAN-IP cases.
  Trade-off: `:8000` = direct routing, fewer hops, but bypasses any gateway auth
  or rate-limiting; `:8080` = one path for web and mobile, but adds the gateway
  in the middle and may not expose what the mobile client needs.

## 8. i18n — **Medium**

- The three locales (`assets/l10n/{en,fr,ar}.json`) have identical key sets and
  non-empty values (enforced by `l10n_assets_test.dart`, which passes). **[test]**
- **The `tram` key is absent from all three files** (en.json confirmed), so
  `TransportMode.tram.tr()` renders the raw string "tram". The l10n test does not
  catch this because it checks keys present in the files, not keys referenced in
  code. **[read + the warning in the M0 run]**
- Error/notice strings: routing errors are passed through raw English
  (`routing_panel.dart:75-80`), so i18n completeness for *error states* is
  bounded by the backend's English messages; the client's own strings
  (`no_route`, `close`, etc.) are localized. The missing `tram` is the clearest
  absent string. **[read]**
- RTL: Arabic is a separate JSON; no `Directionality` override or LTR-forcing was
  found in the audited files. This was not visually verified (no device run). **[read, limited]**

## Summary for triage

| # | Item | Severity | Root location |
| --- | --- | --- | --- |
| 1 | Mode chips not sent to backend | High | `providers.dart:306-313` |
| 2 | geometry_complete/gaps ignored; silent straight line, no notice | High | `itinerary.dart:203-216,317` |
| 3 | `wait_min` absent; per-step straight-line estimates | Medium | `itinerary.dart:185-191` |
| 4 | Invented per-step numbers; walk 4.5 vs 5.04 km/h | Medium | `itinerary.dart:167-191`, `constants.dart:48` |
| 5 | Walk-step endpoint depends on backend `to_name` | Medium (backend-check) | `itinerary.dart:127-140` |
| 6 | 20 s no progress/retry; no stale cancellation; raw English errors | Medium | `constants.dart:51`, `providers.dart:340-343`, `routing_panel.dart:286-289` |
| 7 | Base URL default `:8000`, no emulator hint (owner decision) | Medium | `constants.dart:16-19`, `settings_screen.dart:64` |
| 8 | `tram` missing from all locales; error strings not i18n'd | Medium | `assets/l10n/*.json`, `transport_mode_l10n.dart:16` |

## Backend asks (no code change in this PR)

1. Confirm `/route/transit` default mode set matches the five selectable
   transports, or expose the mode filter on the endpoint the app actually calls.
2. Publish per-leg `geometry_complete`/`gaps` (or equivalent) on the itinerary
   the app consumes, and state the walk-leg `to_name` contract.
3. Decide the canonical wait field name (`wait_min`) and whether the itinerary
   carries it for the app to display.

## Not verified in this audit

- Live behaviour against a running backend (none was started). Items 2, 3, 4, 5
  and the real wording of backend errors need a live run before being fixed.
- Visual RTL/Arabic rendering (no device/emulator run).