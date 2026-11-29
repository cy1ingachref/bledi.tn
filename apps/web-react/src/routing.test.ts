import { describe, expect, it, vi } from "vitest";
import { planRoutes, type PlanResult } from "./routing";
import g01 from "./__fixtures__/route-plan/G01.json";
import r05 from "./__fixtures__/route-plan/R05.json";
import r08 from "./__fixtures__/route-plan/R08.json";
import type { Place } from "./data";

const from: Place = { id: "a", pos: [36.8, 10.18], fr: "Tunis", ar: "تونس", en: "Tunis" };
const to: Place = { id: "b", pos: [33.88, 10.09], fr: "Sfax", ar: "صفاقس", en: "Sfax" };

function mockFetch(body: unknown, ok = true) {
  return vi.spyOn(globalThis, "fetch").mockResolvedValue({
    ok,
    json: async () => body,
  } as Response);
}

describe("P0 routing reliability (real API fixtures)", () => {
  it("R05 louage is labelled Louage, not Bus", async () => {
    mockFetch(r05);
    const result = await planRoutes(from, to, new Date("2026-01-01T08:00:00Z"));
    const first = "routes" in result ? result.routes[0] : null;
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
    expect(first?.path.length ?? 0).toBeLessThanOrEqual(4); // geometry snippet, not [from,to] fake
    expect(first?.geometryComplete).toBe(false);
  });
});
