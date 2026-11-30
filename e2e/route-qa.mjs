#!/usr/bin/env node
/* Frontend route QA against a running compose stack (Playwright).
 *
 * Covers the recorded cases from the P0/P0b review, not invented fixtures:
 *   - G01 Tunis Marine -> Marsa Plage: TGM option, complete geometry;
 *   - R08 Tunis Ville -> Sfax: Louage option, geometry notice, no straight
 *     line and no raw line ids;
 *   - viewports 1280 / 375 / 320, Arabic RTL, keyboard-only planning;
 *   - failure states through request interception: 500, timeout, offline,
 *     empty, malformed JSON, and a slow network with the progress message.
 *
 * The stack has to be running (docker compose up -d, gateway on :8080). The
 * script only talks to BASE and the map hosts the app already loads. It never
 * plans against the fixtures: the assertions come from the live response.
 *
 * Usage: node e2e/route-qa.mjs [base url] [--out DIR] [--skip-timeout]
 *   npm run e2e:stack -- [base url]     (from apps/web-react)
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
const RAW_LINE_ID = /\b(?:metro|bus|train|louage|rail)_\d+_[a-z0-9_]+\b/i;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const slug = (s) =>
  s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 64);

const results = [];
const check = (cond, message) => {
  if (!cond) throw new Error(message);
};

function gitSha() {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], { cwd: ROOT, encoding: "utf8" }).trim();
  } catch {
    return "unknown";
  }
}

async function openApp(browser, viewport) {
  const ctx = await browser.newContext({ viewport, locale: "fr-FR" });
  const page = await ctx.newPage();
  const errors = [];
  page.on("console", (m) => {
    if (m.type() === "error") errors.push(m.text());
  });
  page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
  await page.goto(BASE, { waitUntil: "domcontentloaded", timeout: 30000 });
  // The map object exists immediately; its style (and the route sources) can
  // take much longer. Only the geometry assertions wait for those.
  await page.waitForFunction(() => !!window.__map, null, { timeout: 30000 });
  await page.waitForSelector('[data-testid="plan-state"]', { state: "attached", timeout: 15000 });
  return { ctx, page, errors };
}

async function runCase(name, viewport, fn, { allowConsole = [] } = {}) {
  const { ctx, page, errors } = await openApp(browser, viewport);
  const shots = [];
  const snap = async (tag) => {
    const file = join(OUT, `${slug(name)}--${tag}.png`);
    await page.screenshot({ path: file, fullPage: false });
    shots.push(file);
    return file;
  };
  const started = Date.now();
  try {
    const detail = await fn({ page, ctx, snap });
    const unexpected = errors.filter((e) => !allowConsole.some((re) => re.test(e)));
    check(unexpected.length === 0, `console errors: ${unexpected.join(" | ")}`);
    results.push({ name, ok: true, detail: detail || "", shots, ms: Date.now() - started });
    console.log(`PASS  ${name}${detail ? ` — ${detail}` : ""}`);
  } catch (e) {
    await snap("failure").catch(() => {});
    results.push({ name, ok: false, detail: e.message, shots, ms: Date.now() - started });
    console.log(`FAIL  ${name} — ${e.message}`);
  } finally {
    await ctx.close();
  }
}

async function bodyText(page) {
  return page.locator("body").innerText();
}

async function waitState(page, state, timeout = 60000) {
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
    { timeout: min > 0 ? 90000 : 15000 },
  );
  return page.evaluate((id) => {
    const src = window.__map?.getSource(id);
    if (!src) return -1;
    const ser = typeof src.serialize === "function" ? src.serialize() : null;
    const data = ser?.data || ser || src._data?.geojson || src._data;
    return data && data.features ? data.features.length : 0;
  }, id);
}

const browser = await chromium.launch({ headless: true });
await mkdir(OUT, { recursive: true });

try {
  // --- Recorded cases -------------------------------------------------------
  for (const [name, from, to, expected] of [
    [
      "G01 Tunis Marine to Marsa Plage (TGM, complete geometry)",
      { query: "Tunis", name: "Tunis Marine" },
      { query: "Marsa Plage", name: "Marsa Plage" },
      "tgm",
    ],
    [
      "R08 Tunis Ville to Sfax (Louage, geometry gap, no straight line)",
      { query: "Tunis", name: "Tunis Ville" },
      { query: "Sfax", name: "Sfax" },
      "louaj",
    ],
  ]) {
    await runCase(name, { width: 1280, height: 900 }, async ({ page, snap }) => {
      await pickPlace(page, "Départ", from.query, { name: from.name, station: true });
      await pickPlace(page, "Arrivée", to.query, { name: to.name, station: true });
      await waitState(page, "ok");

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
      check(
        (await page.locator('[data-testid="geometry-notice"]').count()) === 1,
        "geometry notice missing for a route with gaps",
      );
      const routeFeats = await sourceFeatures(page, "route");
      const walkFeats = await sourceFeatures(page, "walks");
      check(routeFeats === 0, `route source has ${routeFeats} segments, expected none (no straight line)`);
      check(walkFeats === 0, `walk source has ${walkFeats} segments, expected none`);
      await snap("louage-gap");
      return `${route.text}; notice shown; 0 route and 0 walk segments`;
    });
  }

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
      const text = await page.locator('[data-testid="plan-progress"]').innerText();
      check(/Recherche/.test(text), `unexpected progress text: ${text}`);
      await waitState(page, "ok");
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
} finally {
  await browser.close();
}

const stamp = new Date().toISOString();
const failed = results.filter((r) => !r.ok);
const report = {
  base: BASE,
  commit: gitSha(),
  startedAt: stamp,
  node: process.version,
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
    `- Result: ${results.length - failed.length}/${results.length} passed`,
    "",
    "| Case | Result | Detail | Screenshot |",
    "|---|---|---|---|",
    ...results.map(
      (r) =>
        `| ${r.name} | ${r.ok ? "PASS" : "FAIL"} | ${String(r.detail).replace(/\|/g, "\\|")} | ${
          r.shots.map((s) => `\`${s}\``).join(", ") || "—"
        } |`,
    ),
    "",
  ].join("\n"),
);

console.log(
  `\n${results.length - failed.length}/${results.length} cases passed; ` +
    `artifacts in ${OUT}`,
);
process.exit(failed.length ? 1 : 0);
