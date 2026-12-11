import { afterEach, describe, expect, it, vi } from "vitest";
import { planRoutes, modeInfo, statusMessage, waitText, type PlanResult } from "./routing";
import g01 from "./__fixtures__/route-plan/G01.json";
import r05 from "./__fixtures__/route-plan/R05.json";
import r08 from "./__fixtures__/route-plan/R08.json";
import { cardLabel, modeWord } from "./labels";
import type { Place } from "./data";
import type { Lang } from "./i18n";

const from: Place = { id: "a", pos: [36.8, 10.18], fr: "Tunis", ar: "تونس", en: "Tunis" };
const to: Place = { id: "b", pos: [33.88, 10.09], fr: "Sfax", ar: "صفاقس", en: "Sfax" };

function mockFetch(body: unknown, ok = true) {
  return vi.spyOn(globalThis, "fetch").mockResolvedValue({ ok, json: async () => body } as Response);
}

afterEach(() => vi.restoreAllMocks());

function plan(now?: Date) {
  return planRoutes(from, to, now).then((r) => {
    if (!("routes" in r)) throw new Error("expected ok");
    return r.routes[0];
  });
}

describe("P0 routing reliability (real API fixtures)", () => {
  it("R05 louage is labelled Louage, not Bus", async () => {
    mockFetch(r05);
    const result = await planRoutes(from, to, new Date("2026-01-01T08:00:00Z"));
    const first = "routes" in result ? result.routes[0] : null;
    expect(first?.primaryMode).toBe("louaj");
    expect(first?.label?.startsWith("Louage")).toBe(true);
  });

  it("requests metro among the modes so G01 TGM is plannable", async () => {
    const spy = mockFetch(g01);
    await planRoutes(from, to, new Date("2026-01-01T08:00:00Z"));
    const url = String(spy.mock.calls[0][0]);
    expect(url).not.toContain("modes_include=");
  });

  it("long-distance trip with no cached geometry does not draw a straight line", async () => {
    mockFetch(r08);
    const result = await planRoutes(from, to, new Date("2026-01-01T08:00:00Z"));
    const first = "routes" in result ? result.routes[0] : null;
    expect(first?.legGeometries.length).toBeGreaterThanOrEqual(0);
    expect(first?.geometryComplete).toBe(false);
  });
});

describe("P0b modes and identity", () => {
  it("distinguishes Métro from TGM and from SNCFT train", () => {
    expect(modeInfo("metro", "metro_51_2").key).toBe("metro");
    expect(modeInfo("metro", "metro_56_tgm").key).toBe("tgm");
    expect(modeInfo("train", "train_1_sncft").key).toBe("train");
    // Labels are localised through T, never parsed from the stable id.
    expect(modeInfo("metro", "metro_56_tgm").labelKey).toBe("modeTgm");
    expect(modeInfo("metro", "metro_51_2").labelKey).toBe("modeMetro");
  });

  it("modeWord/cardLabel use stored mode, not the route id", () => {
    const id = "weird-stable-key";
    expect(modeWord(id, "fr", "tgm")).toBe("TGM");
    expect(modeWord(id, "fr", "metro")).toBe("Métro");
    expect(cardLabel({ id, line: "TGM · 1 h · direct", primaryMode: "train" }, "fr")).toContain("Train");
  });

  it("stores TGM when the first ride line is the TGM", async () => {
    mockFetch(g01);
    const result = await planRoutes(from, to, new Date("2026-01-01T08:00:00Z"));
    if (!("routes" in result)) throw new Error("expected ok");
    const route = result.routes[0];
    // modes_used is just ["metro"]; only the leg line id distinguishes TGM.
    expect(route.primaryMode).toBe("tgm");
    expect(route.legKinds[0]).toBe("tgm");
    expect(cardLabel(route, "fr")).toMatch(/^TGM · /);
    expect(cardLabel(route, "fr")).not.toContain("Metro");
  });

  it("selection independence: two bus itineraries get distinct ids", async () => {
    const body = {
      itineraries: [
        { id: "opt_1", label: "Bus · 10 min · direct", duration_min: 10, modes_used: ["bus"], geometry_complete: true, legs: [
          { type: "ride", mode: "bus", line: "bus_1", to_name: "A", duration_min: 10, distance_m: 100, from_id: "s1", to_id: "s2" },
        ] },
        { id: "opt_2", label: "Bus · 20 min · direct", duration_min: 20, modes_used: ["bus"], geometry_complete: true, legs: [
          { type: "ride", mode: "bus", line: "bus_2", to_name: "B", duration_min: 20, distance_m: 200, from_id: "s1", to_id: "s3" },
        ] },
      ],
    };
    mockFetch(body);
    const result = await planRoutes(from, to);
    if (!("routes" in result)) throw new Error("expected ok");
    expect(result.routes).toHaveLength(2);
    expect(result.routes[0].id).not.toBe(result.routes[1].id);
  });
});

describe("P0b error states and timeout", () => {
  it("distinguishes network, server, invalid, empty and timeout", async () => {
    vi.spyOn(globalThis, "fetch").mockRejectedValueOnce(new Error("offline"));
    expect(await planRoutes(from, to)).toMatchObject({ kind: "error", error: "network" });

    mockFetch({}, false);
    expect(await planRoutes(from, to)).toMatchObject({ kind: "error", error: "server" });

    mockFetch({ nonsense: true });
    expect(await planRoutes(from, to)).toMatchObject({ kind: "error", error: "invalid" });

    mockFetch({ itineraries: [], message: "no route" });
    expect(await planRoutes(from, to)).toMatchObject({ kind: "empty" });

    vi.spyOn(globalThis, "fetch").mockImplementationOnce((_u, init) =>
      new Promise((_resolve, reject) => {
        const signal = init?.signal as AbortSignal | undefined;
        signal?.addEventListener("abort", () => reject(new DOMException("aborted", "AbortError")));
      }) as Promise<Response>);
    const t0 = Date.now();
    const timed = await planRoutes(from, to, undefined, { timeoutMs: 30 });
    expect(timed).toMatchObject({ kind: "error", error: "timeout" });
    expect(Date.now() - t0).toBeLessThan(2000);
  });

  it("passes an AbortSignal to fetch so stale requests can be cancelled", async () => {
    const spy = mockFetch(g01);
    await planRoutes(from, to);
    const init = spy.mock.calls[0][1] as RequestInit | undefined;
    expect(init?.signal).toBeInstanceOf(AbortSignal);
  });
});

describe("P0b geometry per leg", () => {
  it("keeps each ride leg's geometry separate", async () => {
    const body = {
      itineraries: [{ id: "opt_1", label: "Bus · 20 min · direct", duration_min: 20,
        modes_used: ["bus"], geometry_complete: false, legs: [
          { type: "ride", mode: "bus", line: "bus_1", to_name: "A", duration_min: 10, distance_m: 100,
            geometry: [[10, 36], [10.1, 36.1]] },
          { type: "ride", mode: "bus", line: "bus_2", to_name: "B", duration_min: 10, distance_m: 100,
            geometry: [[10.1, 36.1], [10.2, 36.2]] },
        ] }],
    };
    mockFetch(body);
    const result = await planRoutes(from, to);
    if (!("routes" in result)) throw new Error("expected ok");
    expect(result.routes[0].legGeometries).toHaveLength(2);
    expect(result.routes[0].legGeometries[0]).not.toBe(result.routes[0].legGeometries[1]);
  });
});

describe("P0b localisation", () => {
  it("exposes FR/AR/EN for every routing status string", () => {
    for (const lang of ["fr", "ar", "en"] as Lang[]) {
      expect(statusMessage("network", lang).length).toBeGreaterThan(0);
      expect(statusMessage("timeout", lang).length).toBeGreaterThan(0);
      expect(statusMessage("server", lang).length).toBeGreaterThan(0);
      expect(statusMessage("invalid", lang).length).toBeGreaterThan(0);
      expect(statusMessage("empty", lang).length).toBeGreaterThan(0);
      expect(statusMessage("progress", lang).length).toBeGreaterThan(0);
    }
  });
});

describe("3a itinerary step content", () => {
  it("walks target the next boarding stop, and the last walk the destination", async () => {
    mockFetch({ itineraries: [{
      id: "opt_1", label: "Bus · 20 min", duration_min: 20, estimated: true,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "walk", from_name: "Point A", to_name: "Arrêt A", duration_min: 5, distance_m: 100 },
        { type: "ride", mode: "bus", line: "bus_1", from_name: "Arrêt A", to_name: "Arrêt B", wait_min: 7, duration_min: 10, distance_m: 1000 },
        { type: "walk", from_name: "Arrêt B", to_name: "Sfax", duration_min: 5, distance_m: 100 },
      ],
    }] });
    const route = await plan();
    expect(route.steps.map((s) => s.kind)).toEqual(["walk", "bus", "walk"]);
    expect(route.steps[0].target.fr).toBe("Arrêt A");
    expect(route.steps[1].target.fr).toBe("Arrêt B");
    expect(route.steps[2].target).toBe(to);
  });

  it("merges consecutive rides on one line into a single from/to step with a stop count", async () => {
    mockFetch({ itineraries: [{
      id: "opt_1", label: "Bus · 20 min", duration_min: 20, estimated: true,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", wait_min: 7, duration_min: 10, distance_m: 100 },
        { type: "ride", mode: "bus", line: "bus_1", from_name: "B", to_name: "C", wait_min: 0, duration_min: 5, distance_m: 100 },
        { type: "ride", mode: "bus", line: "bus_1", from_name: "C", to_name: "D", wait_min: 0, duration_min: 5, distance_m: 100 },
      ],
    }] });
    const route = await plan();
    expect(route.steps).toHaveLength(1);
    expect(route.steps[0]).toMatchObject({
      kind: "bus", from: "A", target: { fr: "D" }, stops: 3, minutes: 20,
    });
  });

  it("does not merge rides across a line change or a walk", async () => {
    mockFetch({ itineraries: [{
      id: "opt_1", label: "Bus · 20 min", duration_min: 20,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", duration_min: 5, distance_m: 100 },
        { type: "ride", mode: "bus", line: "bus_2", from_name: "B", to_name: "C", duration_min: 5, distance_m: 100 },
        { type: "walk", from_name: "C", to_name: "D", duration_min: 5, distance_m: 100 },
        { type: "ride", mode: "bus", line: "bus_2", from_name: "D", to_name: "E", duration_min: 5, distance_m: 100 },
      ],
    }] });
    const route = await plan();
    expect(route.steps.map((s) => s.kind)).toEqual(["bus", "bus", "walk", "bus"]);
    expect(route.steps.filter((s) => s.kind === "bus")).toHaveLength(3);
  });

  it("shows the first boarding wait, and hides an unknown one", async () => {
    mockFetch({ itineraries: [{
      id: "opt_1", label: "Bus · 20 min", duration_min: 20,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", wait_min: 7, duration_min: 10, distance_m: 100 },
        { type: "ride", mode: "bus", line: "bus_2", from_name: "B", to_name: "C", wait_min: 3, duration_min: 10, distance_m: 100 },
      ],
    }] });
    expect((await plan()).waitMin).toBe(7);
    mockFetch({ itineraries: [{
      id: "opt_2", label: "Bus · 10 min", duration_min: 10,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", duration_min: 10, distance_m: 100 },
      ],
    }] });
    expect((await plan()).waitMin).toBeNull();
    expect(waitText(null, "fr")).toBe("");
    expect(waitText(null, "ar")).toBe("");
    expect(waitText(7, "fr")).toContain("7");
    expect(waitText(7, "ar")).toContain("7");
  });

  it("takes estimated from the API response, never a hardcoded true", async () => {
    mockFetch({ itineraries: [{
      id: "opt_1", label: "Bus · 10 min", duration_min: 10, estimated: true,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", duration_min: 10, distance_m: 100 },
      ],
    }] });
    expect((await plan()).estimated).toBe(true);
    mockFetch({ itineraries: [{
      id: "opt_2", label: "Bus · 10 min", duration_min: 10, estimated: false,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", duration_min: 10, distance_m: 100 },
      ],
    }] });
    expect((await plan()).estimated).toBe(false);
    mockFetch({ itineraries: [{
      id: "opt_3", label: "Bus · 10 min", duration_min: 10,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", duration_min: 10, distance_m: 100 },
      ],
    }] });
    expect((await plan()).estimated).toBe(false);
  });

  it("estimates arrival from the plan time plus the API duration", async () => {
    const base = new Date("2026-01-01T08:00:00Z");
    mockFetch({ itineraries: [{
      id: "opt_1", label: "Bus · 1 h 30", duration_min: 90, estimated: true,
      modes_used: ["bus"], geometry_complete: true, legs: [
        { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", duration_min: 90, distance_m: 100 },
      ],
    }] });
    const route = await plan(base);
    expect(route.depart?.getTime()).toBe(base.getTime());
    expect(route.arrive?.getTime()).toBe(base.getTime() + 90 * 60_000);
  });
});

describe("3b grouped ride contiguity", () => {
  const itinerary = (legs: any[]) => ({ itineraries: [{
    id: "opt_1", label: "Trip", duration_min: 20, estimated: true,
    modes_used: ["bus"], geometry_complete: true, legs,
  }] });

  it("keeps empty-line louage legs with a real transfer separate", async () => {
    mockFetch(itinerary([
      { type: "ride", mode: "louaj", line: "", from_name: "Tunis", to_name: "Sfax", from_id: "a", to_id: "b", duration_min: 10, distance_m: 100 },
      { type: "ride", mode: "louaj", line: "", from_name: "Sfax Gare Routière", to_name: "Djerba", from_id: "c", to_id: "d", duration_min: 10, distance_m: 100 },
    ]));
    const route = await plan();
    expect(route.steps).toHaveLength(2);
    expect(route.steps[0].target.fr).toBe("Sfax");
    expect(route.steps[1].from).toBe("Sfax Gare Routière");
  });

  it("merges only contiguous legs with the same line and mode", async () => {
    mockFetch(itinerary([
      { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", from_id: "a", to_id: "b", duration_min: 10, wait_min: 5, distance_m: 100 },
      { type: "ride", mode: "bus", line: "bus_1", from_name: "B", to_name: "C", from_id: "b", to_id: "c", duration_min: 10, wait_min: 0, distance_m: 100 },
    ]));
    expect((await plan()).steps).toMatchObject([{ from: "A", target: { fr: "C" }, stops: 2, minutes: 20 }]);

    mockFetch(itinerary([
      { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", from_id: "a", to_id: "b", duration_min: 10, distance_m: 100 },
      { type: "ride", mode: "bus", line: "bus_1", from_name: "C", to_name: "D", from_id: "c", to_id: "d", duration_min: 10, distance_m: 100 },
    ]));
    expect((await plan()).steps).toHaveLength(2);

    mockFetch(itinerary([
      { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", from_id: "a", to_id: "b", duration_min: 10, distance_m: 100 },
      { type: "ride", mode: "train", line: "bus_1", from_name: "B", to_name: "C", from_id: "b", to_id: "c", duration_min: 10, distance_m: 100 },
    ]));
    expect((await plan()).steps).toHaveLength(2);
      });
    });

    describe("3c per-type route segments", () => {
      it("tags every leg with its transport type and colour", async () => {
        mockFetch({ itineraries: [{
          id: "opt_1", label: "Bus + Train", duration_min: 30, estimated: false,
          modes_used: ["bus", "train"], geometry_complete: true, legs: [
            { type: "ride", mode: "bus", line: "bus_1", from_name: "A", to_name: "B", from_id: "a", to_id: "b", duration_min: 10, distance_m: 1000, geometry: [[36.8, 10.1], [36.81, 10.11]] },
            { type: "ride", mode: "train", line: "train_1", from_name: "B", to_name: "C", from_id: "b", to_id: "c", duration_min: 20, distance_m: 2000, geometry: [[36.81, 10.11], [36.82, 10.12]] },
          ],
        }] });
        const result = await planRoutes(from, to, new Date("2026-01-01T08:00:00Z"));
        if (!("routes" in result)) throw new Error("expected ok");
        const route = result.routes[0];
        expect(route.segments).toHaveLength(2);
        expect(route.segments[0]).toMatchObject({ mode: "bus", color: "#2e9e5b", kind: "ride" });
        expect(route.segments[1]).toMatchObject({ mode: "train", color: "#7b2d8e", kind: "ride" });
      });
    });
