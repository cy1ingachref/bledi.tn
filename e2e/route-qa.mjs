#!/usr/bin/env node
/* Frontend route QA against a running compose stack (Playwright).
 *
 * Covers the recorded cases from the P0/P0b review, not invented fixtures:
 *   - G01 Tunis Marine -> Marsa Plage: TGM option, complete geometry;
 *   - R08 Tunis Ville -> Sfax: Louage option, complete geometry when the road
 *     graph is loaded, otherwise the honest gap notice and no straight line;
 *   - the La Marsa popular chip: same geometry-mode-dependent assertion;
 *   - viewports 1280 / 375 / 320, Arabic RTL, keyboard-only planning;
 *   - failure states through request interception: 500, timeout, offline,
 *     empty, malformed JSON, and a slow network with the progress message.
 *
 * The stack has to be running (docker compose up -d, gateway on :8080). The
 * script only talks to BASE and the map hosts the app already loads. It never
 * plans against the fixtures: the assertions come from the live response.
 * It reads /api/v1/health first: with geometry_mode "live" (road graph loaded)
 * R08 and the La Marsa chip must be geometry-complete. In "degraded" mode both
 * keep the honest gap notice for ride legs that need the full road graph, but
 * when foot_overlay is "loaded" the chip must have no WALK gaps and must draw
 * walk segments from the shipped main-road overlay. A wrong claim is never
 * asserted.
 *
 * Usage: node e2e/route-qa.mjs [base url] [--out DIR] [--skip-timeout]
 *   npm run e2e:stack -- [base url]     (from apps/web-react)
 *
 * Windows (PowerShell): run `npm ci` in apps/web-react, then once
 * `npx playwright install chromium` (npm ci does not install browsers). The
 * font wait affects the page.screenshot calls, not the slow-network case:
 * `--skip-timeout` only drops the "slow network shows progress" case, it does
 * NOT avoid the font wait. The real workaround is to allow fonts.googleapis.com
 * (and fonts.gstatic.com). Optionally, openApp can stub the Google Fonts
 * stylesheet with a route that fulfills it as an empty `text/css` body. Every
 * case is still recorded as a FAIL row and results.json / summary.md are
 * written even when a browser call times out.
 *
 * Screenshots and results.json are artefacts, never committed.
 */
import { execFileSync } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..");

// ESM ignores NODE_PATH, so try explicit paths first (useful for local runs
// against the web app's devDependency) before the normal resolution.
const candidates = [
  process.env.PLAYWRIGHT_PATH,
  "playwright",
  join(ROOT, "apps", "web-react", "node_modules", "playwright"),
].filter(Boolean);
let chromium;
for (const spec of candidates) {
  try {
    ({ chromium } = require(spec));
    break;
  } catch {
    /* try next */
  }
}
if (!chromium) {
  console.error(
    "route-qa: cannot resolve `playwright`. Run `npm ci` in apps/web-react " +
      "or set PLAYWRIGHT_PATH to a playwright install.",
  );
  process.exit(2);
}

const args = process.argv.slice(2);
let BASE = "http://127.0.0.1:8080";
let OUT = join(ROOT, "artifacts", "qa");
let SKIP_TIMEOUT = false;
for (let i = 0; i < args.length; i++) {
  if (args[i] === "--out") OUT = resolve(args[++i]);
  else if (args[i] === "--skip-timeout") SKIP_TIMEOUT = true;
  else if (!args[i].startsWith("--")) BASE = args[i];
}

const ROUTE_RE = "**/api/v1/route/plan**";
// The MapLibre style host serves glyphs without CORS headers for localhost.
// That is an external asset failure, not an application/CSP regression; the
// route QA assertions cover the app's own requests and rendering.
const EXTERNAL_FONT_NOISE = [
  /fonts\.maptoolkit\.org/i,
  /Failed to load resource: net::ERR_FAILED/i,
];
const RAW_LINE_ID = /\b(?:metro|bus|train|louage|rail)_\d+_[a-z0-9_]+\b/i;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const slug = (s) =>
  s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 64);

const results = [];
const check = (cond, message) => {
  if (!cond) throw new Error(message);
};
// Playwright errors carry a multi-line "Call log"; keep the real text so a
// timeout is diagnosable in summary.md instead of being flattened away.
const errorMessage = (e) => (e instanceof Error ? e.message : String(e));

function gitSha() {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], { cwd: ROOT, encoding: "utf8" }).trim();
  } catch {
    return "unknown";
  }
}

/** Live health, not a fixture: the road graph decides which assertion is honest. */
async function readHealth() {
  const res = await fetch(`${BASE}/api/v1/health`, { signal: AbortSignal.timeout(15000) });
  check(res.ok, `health endpoint returned HTTP ${res.status}`);
  const d = await res.json();
  check(
    typeof d.geometry_mode === "string" && typeof d.road_graph === "string",
    `health response has no geometry fields: ${JSON.stringify(d)}`,
  );
  return {
    road_graph: d.road_graph,
    rail_graph: d.rail_graph,
    geometry_mode: d.geometry_mode,
    foot_overlay: d.foot_overlay === "loaded",
    foot_overlay_status: d.foot_overlay,
    live: d.geometry_mode === "live" && d.road_graph === "loaded",
  };
}

/** Capture the real plan response that the UI is about to render. */
async function capturePlan(page, trigger) {
  const pending = page.waitForResponse(
    (r) => r.url().includes("/api/v1/route/plan") && r.request().method() === "GET",
    { timeout: 120000 },
  );
  await trigger();
  const response = await pending;
  check(response.status() === 200, `plan returned HTTP ${response.status()}`);
  return response.json();
}

function firstItinerary(plan) {
  check(Array.isArray(plan.itineraries) && plan.itineraries.length > 0, "plan has no itineraries");
  return plan.itineraries[0];
}

/**
 * R08 needs the road graph; the chip also succeeds with the street overlay.
 * `complete` is decided by the caller from real health fields, never guessed.
 */
async function assertGeometryMode(page, plan, { complete, label, itinerary } = {}) {
  const it = itinerary || firstItinerary(plan);
  const notice = await page.locator('[data-testid="geometry-notice"]').count();
  if (complete) {
    check(
      it.geometry_complete === true,
      `${label}: geometry_complete false despite the expected complete mode; gaps: ${JSON.stringify(it.gaps)}`,
    );
    check(notice === 0, `${label}: gap notice shown although geometry is complete`);
    const routeFeats = await sourceFeatures(page, "route", 1);
    const walkFeats = await sourceFeatures(page, "walks", 0);
    check(routeFeats + walkFeats > 0, `${label}: no route or walk segments drawn`);
    return `geometry complete; ${routeFeats} route + ${walkFeats} walk segments`;
  }
  check(it.geometry_complete === false, `${label}: geometry_complete true in degraded mode`);
  check(notice === 1, `${label}: gap notice missing in degraded mode`);
  const legs = Array.isArray(it.legs) ? it.legs : [];
  const geomLegs = legs.filter(
    (l) => Array.isArray(l.geometry) && l.geometry.length >= 2,
  ).length;
  const walkGeom = legs.filter(
    (l) => l.type === "walk" && Array.isArray(l.geometry) && l.geometry.length >= 2,
  ).length;
  // Wait for the expected counts instead of sampling an empty source right
  // after a slow backend response: setData happens after the plan renders.
  const routeFeats = await sourceFeatures(page, "route", geomLegs);
  const walkFeats = await sourceFeatures(page, "walks", walkGeom);
  // Cached geometry is still real for the legs that have it. A gap leg never
  // gets a drawn segment.
  check(
    routeFeats === geomLegs && walkFeats === walkGeom,
    `${label}: drew ${routeFeats}+${walkFeats} segments but the plan has ${geomLegs} geometry legs (${walkGeom} walks); gaps: ${JSON.stringify(it.gaps)}`,
  );
  return `degraded notice; ${it.gaps.length} gap(s); ${routeFeats} cached route + ${walkFeats} cached walk segments, none for gaps`;
}

async function openApp(browser, viewport) {
  const ctx = await browser.newContext({ viewport, locale: "fr-FR" });
  const page = await ctx.newPage();
  const errors = [];
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
  try {
    await page.goto(BASE, { waitUntil: "domcontentloaded", timeout: 30000 });
    // The map object exists immediately; its style (and the route sources) can
    // take much longer. Only the geometry assertions wait for those.
    await page.waitForFunction(() => !!window.__map, null, { timeout: 30000 });
    await page.waitForSelector('[data-testid="plan-state"]', { state: "attached", timeout: 15000 });
  } catch (openError) {
    // Do not throw before returning: runCase needs the live page for a failure
    // screenshot and the ctx for its finally-block close.
    return { ctx, page, errors, openError };
  }
  return { ctx, page, errors, openError: null };
}

async function runCase(name, viewport, fn, { allowConsole = [] } = {}) {
  // openApp used to sit outside the try: a navigation timeout aborted the whole
  // run and no report was written. Keep it inside so every case gets a row.
  let ctx;
  let page;
  let errors = [];
  let openError = null;
  const shots = [];
  const snap = async (tag) => {
    if (!page) return null;
    const file = join(OUT, `${slug(name)}--${tag}.png`);
    await page.screenshot({ path: file, fullPage: false, timeout: 15000 });
    shots.push(file);
    return file;
  };
  const started = Date.now();
  try {
    ({ ctx, page, errors, openError } = await openApp(browser, viewport));
    if (openError) throw openError; // recorded as a FAIL row; finally closes ctx
    const detail = await fn({ page, ctx, snap });
    const ignore = [...EXTERNAL_FONT_NOISE, ...allowConsole];
    const unexpected = errors.filter((e) => !ignore.some((re) => re.test(e)));
    check(unexpected.length === 0, `console errors: ${unexpected.join(" | ")}`);
    results.push({ name, ok: true, detail: detail || "", shots, ms: Date.now() - started });
    console.log(`PASS  ${name}${detail ? ` — ${detail}` : ""}`);
  } catch (e) {
    await snap("failure").catch(() => {});
    const detail = errorMessage(e);
    results.push({ name, ok: false, detail, shots, ms: Date.now() - started });
    console.log(`FAIL  ${name} — ${detail}`);
  } finally {
    if (ctx) await ctx.close().catch(() => {});
  }
}

async function bodyText(page) {
  return page.locator("body").innerText();
}

async function waitState(page, state, timeout = 120000) {
  await page.waitForSelector(`[data-testid="plan-state"][data-state="${state}"]`, {
    state: "attached",
    timeout,
  });
}

/**
 * Pick an autocomplete row by its visible name and kind. A backend city and a
 * stop can share a name ("Sfax"), so a stop is identified by its mode badge
 * (M/T/B/L/R) and a place by the dot badge.
 */
async function pickPlace(page, label, query, { name, station }) {
  const input = page.locator(`input[aria-label="${label}"]`);
  await input.click();
  await input.fill(query);
  const dropdown = page.locator("div.absolute.inset-x-0.top-full").first();
  await dropdown.waitFor({ state: "visible", timeout: 10000 });

  let idx = -1;
  const deadline = Date.now() + 15000;
  while (Date.now() < deadline) {
    idx = await dropdown.evaluate(
      (el, { name, station }) => {
        const buttons = [...el.querySelectorAll("button")];
        return buttons.findIndex((b) => {
          const badge = (b.children[0]?.textContent || "").trim();
          const nameEl = b.querySelector("span.min-w-0 span.block");
          // Stop rows carry the city suffix: "Tunis Marine · Tunis".
          const shown = (nameEl?.textContent || "").trim();
          if (!nameEl || !(shown === name || shown.startsWith(`${name} · `))) return false;
          return station ? /^[A-Z]$/.test(badge) : badge === "●";
        });
      },
      { name, station },
    );
    if (idx >= 0) break;
    await sleep(250);
  }
  check(idx >= 0, `autocomplete has no ${station ? "stop" : "place"} named "${name}" for "${query}"`);
  await dropdown.locator("button").nth(idx).click();
  await input.evaluate((el) => el.blur());
  await page.waitForFunction(
    ({ label, name }) => {
      const el = document.querySelector(`input[aria-label="${label}"]`);
      return !!el && el.value.trim().startsWith(name);
    },
    { label, name },
    { timeout: 5000 },
  );
}

async function clickPopular(page, index = 0) {
  await page.locator('[data-testid="popular-trip"]').nth(index).click();
}

async function selectedRoute(page) {
  const el = page.locator('[data-testid="route-option"][data-selected="true"]');
  const count = await el.count();
  if (count !== 1) return { count, mode: null, text: "" };
  return {
    count,
    mode: await el.getAttribute("data-mode"),
    text: (await el.innerText()).replace(/\s+/g, " ").trim(),
  };
}

async function selectMode(page, mode) {
  const options = page.locator('[data-testid="route-option"]');
  const modes = await options.evaluateAll((els) =>
    els.map((el) => el.getAttribute("data-mode")),
  );
  const idx = modes.indexOf(mode);
  check(idx >= 0, `no route option with mode "${mode}"`);
  await options.nth(idx).click();
  await sleep(300);
  return idx;
}

async function sourceFeatures(page, id, min = 0) {
  await page.waitForFunction(
    ({ id, min }) => {
      const src = window.__map?.getSource(id);
      if (!src) return false;
      const ser = typeof src.serialize === "function" ? src.serialize() : null;
      const data = ser?.data || ser || src._data?.geojson || src._data;
      const n = data && data.features ? data.features.length : 0;
      return n >= min;
    },
    { id, min },
    // The MapLibre style can take ~20 s on a fresh context; wait for the
    // source itself as well as for its features.
    { timeout: 90000 },
  );
  return page.evaluate((id) => {
    const src = window.__map?.getSource(id);
    if (!src) return -1;
    const ser = typeof src.serialize === "function" ? src.serialize() : null;
    const data = ser?.data || ser || src._data?.geojson || src._data;
    return data && data.features ? data.features.length : 0;
  }, id);
}

/** Always write results.json and summary.md, even after a timeout or runner error. */
async function writeReport() {
  const stamp = new Date().toISOString();
  const failed = results.filter((r) => !r.ok);
  const report = {
    base: BASE,
    commit: gitSha(),
    startedAt: stamp,
    node: process.version,
    geometry: HEALTH,
    cases: results,
  };
  await writeFile(join(OUT, "results.json"), JSON.stringify(report, null, 2) + "\n");
  await writeFile(
    join(OUT, "summary.md"),
    [
      `# Route QA run ${stamp}`,
      "",
      `- Base: ${BASE}`,
      `- Commit: ${report.commit}`,
      `- Node: ${report.node}`,
      `- Geometry: ${HEALTH.geometry_mode} (road_graph=${HEALTH.road_graph}, rail_graph=${HEALTH.rail_graph}, foot_overlay=${HEALTH.foot_overlay_status})`,
      `- Result: ${results.length - failed.length}/${results.length} passed`,
      "",
      "| Case | Result | Detail | Screenshot |",
      "|---|---|---|---|",
      ...results.map(
        (r) =>
          `| ${r.name} | ${r.ok ? "PASS" : "FAIL"} | ${String(r.detail).replace(/\|/g, "\\|").replace(/\r?\n/g, " ")} | ${
            r.shots.map((s) => `\`${s}\``).join(", ") || "—"
          } |`,
      ),
      "",
    ].join("\n"),
  );
  console.log(
    `\n${results.length - failed.length}/${results.length} cases passed; artifacts in ${OUT}`,
  );
  return failed.length;
}

await mkdir(OUT, { recursive: true });

let HEALTH;
try {
  HEALTH = await readHealth();
} catch (e) {
  const detail = `health unavailable: ${errorMessage(e)}`;
  HEALTH = {
    geometry_mode: "unknown", road_graph: "unknown", rail_graph: "unknown",
    foot_overlay: false, foot_overlay_status: "unknown", live: false,
  };
  results.push({ name: "health", ok: false, detail, shots: [], ms: 0 });
  console.error(`route-qa: ${detail}`);
  await writeReport();
  process.exit(2);
}
console.log(
  `Geometry mode: ${HEALTH.geometry_mode} (road_graph=${HEALTH.road_graph}, rail_graph=${HEALTH.rail_graph})`,
);

let browser;
try {
  browser = await chromium.launch({ headless: true });
  // --- Recorded cases -------------------------------------------------------
  for (const [name, from, to, expected] of [
    [
      "G01 Tunis Marine to Marsa Plage (TGM, complete geometry)",
      { query: "Tunis", name: "Tunis Marine" },
      { query: "Marsa Plage", name: "Marsa Plage" },
      "tgm",
    ],
    [
      "R08 Tunis Ville to Sfax (Louage, geometry per health mode)",
      { query: "Tunis", name: "Tunis Ville" },
      { query: "Sfax", name: "Sfax" },
      "louaj",
    ],
  ]) {
    await runCase(name, { width: 1280, height: 900 }, async ({ page, snap }) => {
      const plan = await capturePlan(page, async () => {
        await pickPlace(page, "Départ", from.query, { name: from.name, station: true });
        await pickPlace(page, "Arrivée", to.query, { name: to.name, station: true });
      });
      await waitState(page, "ok");
      let selectedItinerary;
      if (expected === "louaj") {
        // Ranking is data-dependent: select the louage option explicitly so
        // this case always checks louage presentation/geometry, not which
        // mode the planner happened to rank first.
        const idx = await selectMode(page, "louaj");
        selectedItinerary = plan.itineraries[idx] || firstItinerary(plan);
      }

      const route = await selectedRoute(page);
      check(route.count === 1, `expected one selected route option, got ${route.count}`);
      check(
        route.mode === expected,
        `selected option primary mode is "${route.mode}", expected "${expected}"`,
      );

      const steps = await page.locator('[data-testid="steps"]').innerText();
      const text = await bodyText(page);
      check(!RAW_LINE_ID.test(text), `raw line id visible: ${text.match(RAW_LINE_ID)?.[0]}`);

      if (expected === "tgm") {
        check(/^TGM\b/.test(route.text), `card label "${route.text}" does not start with TGM`);
        check(!/Métro/i.test(route.text), `TGM option is labelled Métro: "${route.text}"`);
        check(/Prenez le TGM/.test(steps), "steps do not say 'Prenez le TGM'");
        const tgmSteps = steps.match(/Prenez le TGM/g) || [];
        check(tgmSteps.length === 1, `expected one grouped TGM step, got ${tgmSteps.length}`);
        check(!/Heure non fournie/.test(text), "card still says 'Heure non fournie' instead of an arrival estimate");
        check(/≈/.test(text), `no estimated-arrival marker on card/LED/footer: ${text.slice(0, 200)}`);
        check(!/CO₂ économisé/.test(text), "unsupported CO2 badge is still shown");
        if (firstItinerary(plan).estimated === true) {
          check(/Horaires et tarifs estimés/.test(text), "API estimated=true but no estimated badge is shown");
        }
        check(
          firstItinerary(plan).geometry_complete === true,
          `G01 geometry_complete false; gaps: ${JSON.stringify(firstItinerary(plan).gaps)}`,
        );
        check(
          (await page.locator('[data-testid="geometry-notice"]').count()) === 0,
          "geometry notice shown for a complete route",
        );
        const feats = await sourceFeatures(page, "route", 1);
        check(feats > 0, `route source has ${feats} segments, expected at least one`);
        await snap("tgm");
        return `${route.text}; ${feats} drawn segments`;
      }

      check(/^Louage\b/.test(route.text), `card label "${route.text}" does not start with Louage`);
      check(/Prenez le louage/.test(steps), "steps do not say 'Prenez le louage'");
      check(/Sfax - Gare Routière/.test(steps), "steps do not name Sfax - Gare Routière");
      const geometry = await assertGeometryMode(page, plan, {
        complete: HEALTH.live,
        label: "R08",
        itinerary: selectedItinerary,
      });
      await snap(HEALTH.live ? "louage-live" : "louage-gap");
      return `${route.text}; ${geometry}`;
    });
  }

  // --- The literal popular chip: the Q1 case the owner accepted --------------
  await runCase(
    "La Marsa chip (Tunis Marine to La Marsa, geometry per health mode)",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      const plan = await capturePlan(page, () => clickPopular(page, 0));
      await waitState(page, "ok");
      const route = await selectedRoute(page);
      check(route.count === 1, `expected one selected route option, got ${route.count}`);
      const it = firstItinerary(plan);
      const geometry = await assertGeometryMode(page, plan, {
        complete: HEALTH.live, label: "La Marsa chip",
      });
      let walkDetail = "";
      if (!HEALTH.live && HEALTH.foot_overlay) {
        // Q2: the chip's access/egress walks must follow the main-road overlay
        // even in degraded mode. A remaining long RIDE gap is reported by the
        // notice; it is not a walk defect.
        const walkGaps = it.gaps.filter((g) => g.type === "walk");
        check(walkGaps.length === 0,
          `La Marsa chip still has ${walkGaps.length} walk gap(s): ${JSON.stringify(walkGaps)}`);
        const walkFeats = await sourceFeatures(page, "walks", 1);
        check(walkFeats > 0, "La Marsa chip drew no real walk segment from the overlay");
        walkDetail = `; ${walkFeats} real walk segments, 0 walk gaps`;
      }
      await snap(HEALTH.live ? "la-marsa-live" : "la-marsa-gap");
      return `${route.text}; ${geometry}; ${it.gaps.length} gap(s)${walkDetail}`;
    },
  );

  // --- Viewports ------------------------------------------------------------
  for (const viewport of [
    { width: 1280, height: 900 },
    { width: 375, height: 812 },
    { width: 320, height: 568 },
  ]) {
    await runCase(`Viewport ${viewport.width}x${viewport.height}`, viewport, async ({ page, snap }) => {
      const before = await page.evaluate(() => ({
        doc: document.documentElement.scrollWidth,
        body: document.body.scrollWidth,
        win: window.innerWidth,
      }));
      check(
        before.doc <= before.win + 1 && before.body <= before.win + 1,
        `horizontal overflow before planning: ${JSON.stringify(before)}`,
      );

      const input = page.locator('input[aria-label="Départ"]');
      await input.scrollIntoViewIfNeeded();
      const box = await input.boundingBox();
      check(
        !!box && box.x >= -1 && box.x + box.width <= viewport.width + 1,
        `departure input outside the viewport: ${JSON.stringify(box)}`,
      );

      await clickPopular(page);
      await waitState(page, "ok");
      check((await page.locator('[data-testid="route-option"]').count()) > 0, "no route card rendered");
      check((await page.locator('[data-testid="steps"]').innerText()).length > 0, "no steps rendered");
      const ledText = await bodyText(page);
      check(
        !/wait\s+(?:null|undefined)\s+min|انتظار\s+(?:null|undefined)/i.test(ledText),
        `unresolved wait shown: ${ledText.match(/wait[^|\n]*min|انتظار[^\n]*/i)?.[0]}`,
      );
      check(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= window.innerWidth + 1,
        ),
        "horizontal overflow after planning",
      );
      await snap("route");
      return `${viewport.width}px: no overflow, route and steps rendered`;
    });
  }

  // --- Arabic RTL -----------------------------------------------------------
  await runCase("Arabic RTL at 1280", { width: 1280, height: 900 }, async ({ page, snap }) => {
    await page.getByRole("button", { name: "ع", exact: true }).click();
    check(
      (await page.evaluate(() => document.documentElement.dir)) === "rtl",
      "document direction is not rtl",
    );
    check(
      (await page.evaluate(() => document.documentElement.lang)) === "ar",
      "document language is not ar",
    );
    const panelDir = await page
      .locator('[data-testid="plan-state"]')
      .evaluate((el) => el.parentElement?.getAttribute("dir"));
    check(panelDir === "rtl", `panel dir is "${panelDir}", expected rtl`);
    const aside = page.locator("aside");
    check((await aside.count()) === 1, "desktop sidebar missing");
    const box = await aside.boundingBox();
    check(!!box && box.x > 1280 / 2, `sidebar is not mirrored to the right edge (x=${box?.x})`);
    check((await bodyText(page)).includes("مرحبا بيك"), "Arabic welcome text missing");

    await clickPopular(page);
    await waitState(page, "ok");
    check((await page.locator('[data-testid="route-option"]').count()) > 0, "no route card in Arabic");
    check((await page.locator('[data-testid="steps"]').innerText()).length > 0, "no steps in Arabic");
    await snap("rtl-route");
    return "html dir=rtl, panel mirrored, Arabic route rendered";
  });

  // --- Keyboard only --------------------------------------------------------
  await runCase("Keyboard navigation plans a trip", { width: 1280, height: 900 }, async ({ page, snap }) => {
    const seen = new Set();
    let reachedChip = false;
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press("Tab");
      const info = await page.evaluate(() => {
        const a = document.activeElement;
        if (!a) return null;
        return {
          aria: a.getAttribute("aria-label") || "",
          testid: a.getAttribute("data-testid") || "",
        };
      });
      if (!info) continue;
      if (info.aria) seen.add(info.aria);
      if (info.testid === "popular-trip") {
        reachedChip = true;
        await page.keyboard.press("Enter");
        break;
      }
    }
    check(seen.has("Départ") && seen.has("Arrivée"), `Tab missed a place input (reached: ${[...seen].join(", ")})`);
    check(reachedChip, "Tab never reached a popular-trip button");
    await waitState(page, "ok");
    check((await page.locator('[data-testid="route-option"]').count()) > 0, "Enter did not plan a route");
    await snap("keyboard-route");
    return `Tab reached both place inputs and a chip; Enter planned (${seen.size} labelled controls)`;
  });

  // --- Race coverage for rapid input changes --------------------------------
  async function delayFirstPlan(page, ms) {
    let calls = 0;
    await page.route(ROUTE_RE, async (route) => {
      calls += 1;
      if (calls === 1) await sleep(ms);
      try {
        await route.continue();
      } catch {
        // The client aborts this request when a newer plan starts.
      }
    });
    return () => calls;
  }

  await runCase(
    "Rapid destination change while planning",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      const calls = await delayFirstPlan(page, 6000);
      await clickPopular(page, 0);
      await waitState(page, "loading", 5000);
      // Change the destination before the first response arrives. The effect
      // must abort it and start a second request rather than getting stuck.
      await pickPlace(page, "Arrivée", "Sfax", { name: "Sfax", station: true });
      await waitState(page, "ok", 60000);
      const labels = await page.locator('[data-testid="route-option"]').allInnerTexts();
      check(labels.length > 0, "no route after changing the destination mid-flight");
      // The deliberately delayed first response must not overwrite the latest
      // result when it eventually resolves.
      await sleep(6500);
      check(calls() >= 2, "the second plan request was never started");
      await waitState(page, "ok", 5000);
      const after = await page.locator('[data-testid="route-option"]').allInnerTexts();
      check(after.join("|") === labels.join("|"), "stale first response replaced the latest route");
      await snap("rapid-destination-change");
      return `${calls()} plan requests; latest route retained after the stale response`;
    },
  );

  await runCase(
    "Language change while planning",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      const calls = await delayFirstPlan(page, 6000);
      await clickPopular(page, 0);
      await waitState(page, "loading", 5000);
      for (const label of ["ع", "EN"]) {
        await page.getByRole("button", { name: label, exact: true }).click();
        await sleep(250);
      }
      await waitState(page, "ok", 60000);
      check((await page.locator('[data-testid="route-option"]').count()) > 0, "language change left no route");
      await sleep(6500);
      check(calls() >= 2, "language change did not start a new plan request");
      await waitState(page, "ok", 5000);
      await snap("language-change-while-planning");
      return `${calls()} plan requests; latest language and route retained`;
    },
  );

  await runCase(
    "Swap locations while planning",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      const calls = await delayFirstPlan(page, 6000);
      await clickPopular(page, 0);
      await waitState(page, "loading", 5000);
      await page.getByRole("button", { name: "Inverser" }).click();
      await waitState(page, "ok", 60000);
      check((await page.locator('[data-testid="route-option"]').count()) > 0, "swap left no route");
      await sleep(6500);
      check(calls() >= 2, "swap did not start a new plan request");
      await waitState(page, "ok", 5000);
      await snap("swap-while-planning");
      return `${calls()} plan requests; swapped route retained`;
    },
  );

  await runCase(
    "Clear a place while planning",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      const calls = await delayFirstPlan(page, 6000);
      await clickPopular(page, 0);
      await waitState(page, "loading", 5000);
      await page.getByRole("button", { name: "Effacer Arrivée" }).click();
      await waitState(page, "idle", 5000);
      check((await page.locator('[data-testid="route-option"]').count()) === 0, "cleared plan still shows routes");
      await sleep(6500);
      await waitState(page, "idle", 5000);
      check((await page.locator('[data-testid="route-option"]').count()) === 0, "stale response drew a route after clear");
      await snap("clear-while-planning");
      return `${calls()} plan requests; idle state retained after the stale response`;
    },
  );

  // --- Intercepted failures -------------------------------------------------
  await runCase(
    "Failure: HTTP 500, retry recovers",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      await page.route(ROUTE_RE, (r) =>
        r.fulfill({ status: 500, contentType: "application/json", body: '{"error":"injected"}' }),
      );
      await clickPopular(page);
      await waitState(page, "server");
      const error = await page.locator('[data-testid="plan-error"]').innerText();
      check(/échoué/.test(error), `unexpected server error text: ${error}`);
      const retry = page.getByRole("button", { name: "Réessayer" });
      check((await retry.count()) === 1, "retry button missing");
      await page.unroute(ROUTE_RE);
      await retry.click();
      await waitState(page, "ok");
      check((await page.locator('[data-testid="route-option"]').count()) > 0, "retry did not render a route");
      await snap("recovered");
      return "server error shown, retry rendered the real route";
    },
    { allowConsole: [/Failed to load resource.*500/i, /status of 500/i] },
  );

  await runCase(
    "Failure: empty itinerary",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      await page.route(ROUTE_RE, (r) =>
        r.fulfill({ status: 200, contentType: "application/json", body: '{"itineraries":[],"message":"no route"}' }),
      );
      await clickPopular(page);
      await waitState(page, "empty");
      const text = await page.locator('[data-testid="plan-empty"]').innerText();
      check(/Aucun itinéraire trouvé/.test(text), `unexpected empty text: ${text}`);
      check((await page.locator('[data-testid="route-option"]').count()) === 0, "empty response rendered a route");
      await snap("empty");
      return "empty state shown, no invented route";
    },
  );

  await runCase(
    "Failure: malformed JSON",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      await page.route(ROUTE_RE, (r) =>
        r.fulfill({ status: 200, contentType: "application/json", body: "{not-json" }),
      );
      await clickPopular(page);
      await waitState(page, "invalid");
      const text = await page.locator('[data-testid="plan-error"]').innerText();
      check(/invalide/.test(text), `unexpected invalid text: ${text}`);
      check((await page.locator('[data-testid="route-option"]').count()) === 0, "malformed response rendered a route");
      await snap("invalid");
      return "invalid response state shown";
    },
  );

  await runCase(
    "Failure: offline, retry recovers",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      await page.context().setOffline(true);
      await clickPopular(page);
      await waitState(page, "network");
      const text = await page.locator('[data-testid="plan-error"]').innerText();
      check(/réseau/.test(text), `unexpected network text: ${text}`);
      await page.context().setOffline(false);
      const retry = page.getByRole("button", { name: "Réessayer" });
      check((await retry.count()) === 1, "retry button missing while offline");
      await retry.click();
      await waitState(page, "ok");
      await snap("recovered");
      return "offline state shown, back online retry rendered the route";
    },
    { allowConsole: [/Failed to load resource/i, /ERR_INTERNET_DISCONNECTED/i, /net::ERR_/i] },
  );

  await runCase(
    "Failure: slow network shows progress then succeeds",
    { width: 1280, height: 900 },
    async ({ page, snap }) => {
      // Hold the response well past the 3 s progress threshold: CI showed
      // that 4.5 s left too small a window to read the message before the
      // response replaced it.
      await page.route(ROUTE_RE, async (r) => {
        await sleep(9000);
        await r.continue();
      });
      await clickPopular(page);
      await waitState(page, "progress", 15000);
      // The state attribute already proves the progress message was shown.
      // With a fast backend the element can disappear before innerText reads
      // it, so treat a missing element as acceptable rather than flaky.
      let progressText = "";
      try {
        progressText = await page
          .locator('[data-testid="plan-progress"]')
          .innerText({ timeout: 2000 });
      } catch {
        // state was observed above; the element has already been replaced.
      }
      check(
        !progressText || /Recherche/.test(progressText),
        `unexpected progress text: ${progressText}`,
      );
      // The delayed response is followed by the real backend plan, which can
      // itself take tens of seconds in the degraded Python stack.
      await waitState(page, "ok", 180000);
      check((await page.locator('[data-testid="route-option"]').count()) > 0, "slow response rendered no route");
      await page.unroute(ROUTE_RE);
      await snap("progress-recovered");
      return "progress message at 3 s, real route after the delayed response";
    },
  );

  if (!SKIP_TIMEOUT) {
    await runCase(
      "Failure: request timeout after 30 s",
      { width: 1280, height: 900 },
      async ({ page, snap }) => {
        const pending = [];
        await page.route(ROUTE_RE, (r) => {
          pending.push(r); // hold the request open forever
        });
        await clickPopular(page);
        await waitState(page, "timeout", 45000);
        const text = await page.locator('[data-testid="plan-error"]').innerText();
        check(/trop de temps/.test(text), `unexpected timeout text: ${text}`);
        check((await page.locator('[data-testid="route-option"]').count()) === 0, "timeout rendered a route");
        await snap("timeout");
        for (const r of pending) await r.abort().catch(() => {});
        return "timeout message shown after the 30 s client deadline";
      },
      { allowConsole: [/Failed to load resource/i, /net::ERR_/i, /ERR_ABORTED/i] },
    );
  }
} catch (e) {
  // A runner-level error (e.g. browser launch) must not lose the case results.
  const detail = `runner error: ${errorMessage(e)}`;
  results.push({ name: "route-qa runner", ok: false, detail, shots: [], ms: 0 });
  console.log(`FAIL  route-qa runner — ${detail}`);
} finally {
  if (browser) await browser.close().catch(() => {});
  await writeReport();
}

process.exit(results.some((r) => !r.ok) ? 1 : 0);
