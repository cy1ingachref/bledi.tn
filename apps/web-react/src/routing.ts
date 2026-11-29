//! P0: routing client. No fabricated itineraries, times, fares or geometry.
//! The /api/v1/route/plan response is the contract; everything here is derived
//! from a real response or explicitly unavailable.

import type { LatLng, Place } from "./data";

export type Mode = "bus" | "rural" | "tram" | "metro" | "train" | "louaj" | "taxi" | "walk";

export interface Step {
  kind: Mode | "exit";
  target: Place | { fr: string; ar: string; en: string };
  line?: string;
  label?: string;
  minutes: number;
  stops?: number;
}

export interface RouteOption {
  id: string;
  label: string;
  line: string;
  color: string;
  minutes: number;
  depart: Date | null;      // null: the API has no departure timestamps
  arrive: Date | null;
  waitMin: number | null;   // null: no leg published a wait
  price: number | null;     // null: no fare estimate provided
  steps: Step[];
  path: LatLng[];
  walkPaths: LatLng[][];
  stopsOnPath: LatLng[];
  headsign: Place;
  estimated: boolean;
  geometryComplete: boolean;
  geometryNotice: string | null;
}

export type PlanResult =
  | { kind: "ok"; routes: RouteOption[]; message: string | null }
  | { kind: "empty"; message: string }
  | { kind: "error"; error: "network" | "server" | "invalid" };

function validLeg(l: any): boolean {
  return !!l && typeof l === "object" && Number.isFinite(Number(l.distance_m));
}

export async function planRoutes(from: Place, to: Place, _now?: Date): Promise<PlanResult> {
  if (from.id === to.id) return { kind: "empty", message: "Same origin and destination" };
  // No hardcoded mode subset: omit modes_include so all real modes (including
  // metro/TGM and louage) are requested.
  const url = `/api/v1/route/plan?start_lat=${from.pos[0]}&start_lon=${from.pos[1]}` +
    `&end_lat=${to.pos[0]}&end_lon=${to.pos[1]}&max_itineraries=6`;
  let res: Response;
  try {
    res = await fetch(url);
  } catch {
    return { kind: "error", error: "network" };
  }
  if (!res.ok) return { kind: "error", error: "server" };
  let data: any;
  try {
    data = await res.json();
  } catch {
    return { kind: "error", error: "invalid" };
  }
  if (!data || !Array.isArray(data.itineraries)) return { kind: "error", error: "invalid" };
  const its = data.itineraries.filter((it: any) =>
    it && Array.isArray(it.legs) && it.legs.every(validLeg) && Number.isFinite(Number(it.duration_min)));
  if (!its.length) {
    return { kind: "empty", message: String(data.message || "No route found") };
  }
  return {
    kind: "ok",
    routes: its.map((it: any, idx: number) => toRouteOption(from, to, it, idx)),
    message: data.message ?? null,
  };
}

function modeInfo(raw: string, lineId = ""): { label: string; color: string } {
  switch (raw) {
    case "louaj": return { label: "Louage", color: "#7c3aed" };
    case "metro": return { label: lineId.toLowerCase().includes("tgm") ? "TGM" : "Métro", color: "#1f6f8b" };
    case "tram": return { label: "Tramway", color: "#1f6f8b" };
    case "train": return { label: "Train", color: "#7b2d8e" };
    case "taxi": return { label: "Taxi", color: "#e0a800" };
    case "walk": return { label: "Marche", color: "#94a3b8" };
    case "rural": return { label: "Transport rural", color: "#2e9e5b" };
    default: return { label: "Bus", color: "#2e9e5b" };
  }
}

function toRouteOption(_from: Place, to: Place, it: any, idx: number): RouteOption {
  const modes: string[] = Array.isArray(it.modes_used) ? it.modes_used : ["walk"];
  const primary = modes[0] || "walk";
  const info = modeInfo(primary);
  const legs = it.legs as any[];
  const steps: Step[] = [];
  let waitMin: number | null = null;
  for (const leg of legs) {
    if (leg.wait_min != null && Number.isFinite(Number(leg.wait_min))) {
      const w = Math.max(0, Math.round(Number(leg.wait_min)));
      waitMin = waitMin == null ? w : Math.min(waitMin, w);
    }
    if (leg.type === "walk") {
      steps.push({
        kind: "walk", target: to,
        minutes: Math.round(Number(leg.duration_min) || 0),
        label: leg.label,
      });
    } else if (leg.type === "ride") {
      const raw = String(leg.mode || "bus");
      const mi = modeInfo(raw, String(leg.line || ""));
      steps.push({
        kind: (["bus", "rural", "tram", "metro", "train", "louaj", "taxi"].includes(raw) ? raw : "bus") as Mode,
        target: { fr: leg.to_name || to.fr, ar: leg.to_name || to.ar, en: leg.to_name || to.en },
        line: mi.label, // human label, never the raw id
        label: leg.label,
        minutes: Math.round(Number(leg.duration_min) || 0),
        stops: leg.stops ? Math.round(Number(leg.stops)) : undefined,
      });
    }
  }
  // Geometry: only real points from real geometry arrays. No origin-only path,
  // no fabricated [from, to] straight line.
  const path: LatLng[] = [];
  const walkPaths: LatLng[][] = [];
  for (const leg of legs) {
    if (!Array.isArray(leg.geometry) || leg.geometry.length < 2) continue;
    const pts: LatLng[] = leg.geometry
      .filter((p: any) => Array.isArray(p) && p.length >= 2 && Number.isFinite(Number(p[0])))
      .map((p: any) => [Number(p[0]), Number(p[1])] as LatLng);
    if (pts.length < 2) continue;
    if (leg.type === "walk") walkPaths.push(pts);
    else path.push(...pts);
  }
  const complete = it.geometry_complete === true;
  const stable = `${it.id || `opt_${idx + 1}`}|${modes.join(",")}|${legs.map((l: any) => `${l.mode}:${l.line}:${l.from_id || l.from_name}:${l.to_id || l.to_name}`).join(",")}`;
  return {
    id: stable,
    label: String(it.label || info.label),
    line: String(it.label || info.label),
    color: info.color,
    minutes: Math.round(Number(it.duration_min) || 0),
    depart: null,
    arrive: null,
    waitMin,
    price: Number.isFinite(Number(it.fare_estimate_dinars)) ? Number(it.fare_estimate_dinars) : null,
    steps,
    path,
    walkPaths,
    stopsOnPath: path.slice(1, -1),
    headsign: to,
    estimated: true, // fares are estimates; no official timetable applied yet
    geometryComplete: complete,
    geometryNotice: complete ? null : "Route line unavailable for part of this trip",
  };
}

export const hhmm = (d: Date) =>
  `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
