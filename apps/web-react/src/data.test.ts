import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  byId,
  canonicalStations,
  clearStationCache,
  loadStations,
  PLACES,
} from "./data";

const point = (id: string, name: string) => ({
  geometry: { type: "Point", coordinates: [10.18, 36.80] },
  properties: { id, name },
});

beforeEach(() => {
  clearStationCache();
  vi.restoreAllMocks();
});

describe("data honesty", () => {
  it("returns undefined for an unknown id, never a place at [0, 0]", () => {
    expect(byId("no-such-place")).toBeUndefined();
    const marine = byId("tunis-marine");
    expect(marine).toBeDefined();
    expect(marine?.pos).not.toEqual([0, 0]);
  });

  it("fails on duplicate place ids", () => {
    const ids = PLACES.map((p) => p.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("fails on duplicate station ids after TGM canonicalisation", () => {
    const stations = canonicalStations([
      point("tunis_marine", "Tunis Marine"),
      point("tunis_marine_nord", "Tunis Marine Nord"),
      point("carthage_hannibal", "Carthage Hannibal"),
      point("carthage_amilcar", "Carthage Amilcar"),
      point("la_corniche", "La Corniche"),
      point("marsa_plage", "Marsa Plage"),
    ]);
    expect(stations.map((s) => s.id)).toEqual([
      "tunis-marine", "hannibal", "marsa-plage",
    ]);
    expect(new Set(stations.map((s) => s.id)).size).toBe(stations.length);
  });

  it("surfaces loadStations errors and can retry", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValueOnce({ ok: false, status: 500 } as Response);
    await expect(loadStations()).rejects.toThrow("API 500");

    vi.spyOn(globalThis, "fetch").mockResolvedValueOnce({
      ok: true,
      json: async () => ({ features: [point("tunis-marine", "Tunis Marine")] }),
    } as Response);
    expect(await loadStations()).toHaveLength(1);
  });
});
