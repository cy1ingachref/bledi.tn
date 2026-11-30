# Frontend long-distance QA (Q1)

Real browser results against the local compose stack, not a fixture-only test.

| | |
|---|---|
| Code commit | `dc7247d59204e095db0b35fc2714f257a21c8259` |
| Run | 2026-11-30T21:20:11Z |
| Base | `http://127.0.0.1:8080` (gateway -> `bleditn-web-1`) |
| Node | v22.17.0 |
| Command | `cd apps/web-react && npm run e2e:stack` |
| Script | `e2e/route-qa.mjs` (Playwright, Chromium, headless) |
| Result | **13/13 passed** |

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
| G01 Tunis Marine -> Marsa Plage | PASS | Selected option `TGM · 1 h 01 · direct`; first step `Prenez le TGM ...`; no `Métro` label; no geometry notice; **17 real route segments drawn**. |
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

- **Local stack check.** This run is a local compose-stack check. The same
  script is wired into the opt-in `End to end` workflow (`csp-browser` job)
  after the stack is healthy. A CI run of that job has **not** been executed
  from this environment, so no CI result is claimed here.
- **Map hosts.** G01 reports `17 drawn segments` only after MapLibre loads the
  style and tile hosts the app already uses. On this machine the style took
  about 20 s per fresh browser context; the geometry wait is 90 s. Other cases
  do not wait for the map and do not depend on it.
- **Not run:** no case from the queue was skipped. No credentials, private
  hosts, or non-map third-party hosts were contacted.
