# Frontend long-distance QA (Q1)

Real browser results against the local compose stack, not a fixture-only test.

| | |
|---|---|
| Code commit | `3029d1b225bd1df064cf8a62f3fddf4b7bdc817d` |
| Local run | 2026-11-30T21:31:27Z |
| Base | `http://127.0.0.1:8080` (gateway -> `bleditn-web-1`) |
| Node | v22.17.0 |
| Command | `cd apps/web-react && npm run e2e:stack` |
| Script | `e2e/route-qa.mjs` (Playwright, Chromium, headless) |
| Local result | **13/13 passed** |
| CI result | **13/13 passed** (`csp-browser` job, [run 46517676473](https://github.com/cy1ingachref/bledi.tn/actions/runs/46517676473)) |

The stack was already running (`docker compose` services `web`, `transit`,
`transit-routing`, `accounts`, `db` all healthy). The script never reads the
recorded JSON fixtures: the happy-path assertions come from live
`/api/v1/search` and `/api/v1/route/plan` responses. Request interception is
used only for the failure cases.

Artefacts (screenshots, `results.json`, `summary.md`) are written to
`artifacts/qa/`, which is gitignored. The full run summary is reproduced below.

## Cases

| Case | Result | What was actually observed |
|---|---|---|
| G01 Tunis Marine -> Marsa Plage (recorded G01; queue calls it La Marsa) | PASS | Selected option `TGM · 1 h 01 · direct`; first step `Prenez le TGM ...`; no `Métro` label; no geometry notice; **17 real route segments drawn**. See the destination note below. |
| R08 Tunis Ville -> Sfax | PASS | Selected option `Louage · 2 h 55 · direct`; first step `Prenez le louage ...`; step names `Sfax - Gare Routière`; geometry notice visible; **0 route and 0 walk segments** (no straight line); no raw line id anywhere in the page text. |
| Viewport 1280x900 | PASS | No horizontal overflow before or after planning; departure input inside the viewport; route cards and steps rendered. |
| Viewport 375x812 | PASS | Same checks at mobile width; bottom sheet layout, no overflow. |
| Viewport 320x568 | PASS | Same checks at the narrowest supported width; no overflow. |
| Arabic RTL at 1280 | PASS | `html[dir=rtl]`, `html[lang=ar]`, panel `dir=rtl`, sidebar mirrored to the right edge, Arabic welcome text and Arabic route/steps. |
| Keyboard navigation | PASS | Tab reached both place inputs and a popular-trip button; Enter planned a real route. Six labelled controls were traversed in the sampled order (inputs + chip). |
| Failure: HTTP 500 | PASS | Server-error state shown; error text `Le service de routage a échoué`; one retry button; after removing the interception, retry rendered the live route. |
| Failure: empty itinerary | PASS | `Aucun itinéraire trouvé` shown; zero route cards. No invented taxi/walk fallback. |
| Failure: malformed JSON | PASS | `Réponse de routage invalide` shown; zero route cards. |
| Failure: offline | PASS | Network-error state shown; after going back online, retry rendered the live route. |
| Failure: slow network | PASS | After a 4.5 s held response, the 3 s progress message `Recherche du trajet…` was visible, then the real route rendered. |
| Failure: request timeout | PASS | Request held open; after the client's 30 s deadline, `Le routage a mis trop de temps à répondre` was shown and no route was rendered. |

## La Marsa vs Marsa Plage (recorded G01)

The queue names the case "Tunis Marine to La Marsa". The recorded G01 fixture
(`apps/web-react/src/__fixtures__/route-plan/G01.json`) ends at
`36.8830424, 10.333452`, which is the stop `Marsa Plage` (`marsa_plage`) in
the commune of La Marsa. The script selects that stop, so the assertion is
against the recorded response; it does not silently substitute the `La Marsa`
place.

For completeness, the literal popular chip (`tunis-marine` -> `la-marsa`,
`36.7997,10.1882` -> `36.8822,10.3240`) was queried during this work and does
**not** meet the "geometry complete" expectation:

- first itinerary `Metro · 1 h 18 · direct`, `geometry_complete: false`,
  2 gaps (`Marcher 416 m ... TUNIS MARINE`, `Marcher 846 m ... destination`);
- the `La Marsa` place (`36.8782,10.3247`) gives `Metro · 1 h 13 · direct`,
  `geometry_complete: false`, 1 gap.

The recorded G01 is the passing, recorded case. The un-curated `La Marsa`
place variant is a known geometry gap for Q2, is **not** asserted as passing,
and is not counted in the 13/13. If the owner intends the chip itself to be
the Q1 acceptance case, G01 should be treated as failing on that variant.

## Console errors

The harness collects every `console.error` and `pageerror` per case and fails
the case on anything not explicitly expected.

- Happy-path cases (G01, R08, viewports, RTL, keyboard): **zero** console
  errors and **zero** `pageerror`.
- Failure cases: only the injected network/HTTP errors are allowed. No
  `pageerror` occurred in any case.

## Evidence before the fixes

The script is the failing test. Its first runs exposed real defects, which are
fixed in the same commit only after being reproduced:

```
FAIL  G01 Tunis Marine to Marsa Plage (TGM, complete geometry) — autocomplete has no stop named "Tunis Marine" for "Tunis"
FAIL  R08 Tunis Ville to Sfax (Louage, geometry gap, no straight line) — autocomplete has no stop named "Tunis Ville" for "Tunis"
FAIL  Arabic RTL at 1280 — sidebar is not mirrored to the right edge (x=16)
FAIL  Failure: HTTP 500, retry recovers — locator.innerText: Timeout 30000ms exceeded.
FAIL  Failure: empty itinerary — locator.innerText: Timeout 30000ms exceeded.
FAIL  Failure: malformed JSON — locator.innerText: Timeout 30000ms exceeded.
FAIL  Failure: offline, retry recovers — locator.innerText: Timeout 30000ms exceeded.
```

Two were product defects, not test problems:

1. The selected G01 card said `Métro`; only the steps said `TGM`. The primary
   mode was taken from `modes_used` (`["metro"]`) instead of the ride leg's
   line id (`metro_56_tgm`). Fixed in `routing.ts`, with tests in
   `routing.test.ts` and `labels.test.ts`.
2. Every error/empty/progress state was hidden by a `routes.length === 0`
   branch intended for the "pick two different places" hint. Fixed in
   `App.tsx` by testing the same-place condition directly.

The RTL failure was also a product defect: the panel used `end-4` in RTL,
which is the left edge. It now uses `start-4`, which is left in LTR and right
in RTL.

The remaining failure was the QA harness itself: the autocomplete rows carry a
city suffix (`Tunis Marine · Tunis`), and the map style/sources load
asynchronously, so the first G01 run read the route source too early. The
matcher now accepts the suffix and the geometry assertions wait for the source.

## CI follow-up

The first CI run (at `dc7247d`) reached 12/13. The only failure was the
slow-network case:

```
FAIL  Failure: slow network shows progress then succeeds — locator.innerText: Timeout 30000ms exceeded.
  - waiting for locator('[data-testid="plan-progress"]')
```

The 4.5 s held response left too small a window to read the 3 s progress
message before the real response replaced it; the local machine won the race,
CI did not. The hold is now 9 s (`3029d1b`), and CI at that commit passed
13/13. This is why the final CI result above is cited separately from the
initial local run.

## Artefacts from the passing run

Gitignored, on the machine that ran the check:

- `artifacts/qa/g01-...--tgm.png`
- `artifacts/qa/r08-...--louage-gap.png`
- `artifacts/qa/viewport-{1280x900,375x812,320x568}--route.png`
- `artifacts/qa/arabic-rtl-at-1280--rtl-route.png`
- `artifacts/qa/keyboard-navigation-plans-a-trip--keyboard-route.png`
- `artifacts/qa/failure-{http-500,empty-itinerary,malformed-json,offline,slow-network,request-timeout}-...png`
- `artifacts/qa/results.json`, `artifacts/qa/summary.md`

## Scope and limits

- **CI.** The same script runs in the opt-in `End to end` workflow
  (`csp-browser` job) after the stack is healthy. The run at `3029d1b` passed
  13/13; the earlier `dc7247d` failure and its fix are recorded above.
- **Map hosts.** G01 reports `17 drawn segments` only after MapLibre loads the
  style and tile hosts the app already uses. On this machine the style took
  about 20 s per fresh browser context; the geometry wait is 90 s. Other cases
  do not wait for the map and do not depend on it.
- **Not run:** no case from the queue was skipped. No credentials, private
  hosts, or non-map third-party hosts were contacted.
