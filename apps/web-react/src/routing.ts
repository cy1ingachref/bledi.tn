//! P0b routing client. No fabricated itineraries, times, fares or geometry.
//! The /api/v1/route/plan response is the contract; everything here is derived
//! from a real response or explicitly unavailable.

import type { LatLng, Place } from "./data";
import { T, fmt, type Lang } from "./i18n";

export type Mode = "bus" | "rural" | "tram" | "metro" | "train" | "louaj" | "taxi" | "walk";
export type ModeKey = Mode | "tgm";

export interface Step {
  kind: Mode | "exit";
  target: Place | { fr: string; ar: string; en: string };
  line?: string;
  label?: string;
  minutes: number;
  stops?: number;
}

export interface RouteOption {
  id: string;               // stable structural key; never parsed for a mode
  label: string;
  line: string;
  color: string;
  primaryMode: ModeKey;     // stored explicitly, not derived from id
  legKinds: ModeKey[];      // one per ride leg
  legGeometries: LatLng[][];// one array per leg with real geometry
  minutes: number;
  depart: Date | null;
  arrive: Date | null;
  waitMin: number | null;
  price: number | null;
  steps: Step[];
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
  | { kind: "error"; error: "network" | "timeout" | "server" | "invalid" };

export interface PlanOptions {
  timeoutMs?: number;    // default 30 s (handoff P0.2, owner-approved proposal)
  signal?: AbortSignal;  // caller cancellation of stale requests
}

/** Localised status strings used by the UI; kept next to the client that owns them. */
export function statusMessage(kind: "network" | "timeout" | "server" | "invalid" | "empty" | "progress" | "retry", lang: Lang): string {
  const key: Record<typeof kind, string> = {
    network: "statusNetwork", timeout: "statusTimeout", server: "statusServer",
    invalid: "statusInvalid", empty: "statusEmpty", progress: "statusProgress",
    retry: "statusRetry",
  };
  return T[lang][key[kind]] || kind;
}

export function leaveIn(minutes: number, lang: Lang): string {
  return fmt(T[lang].leaveIn, { n: minutes });
}

export function fareEstimate(dinars: number, lang: Lang): string {
  return fmt(T[lang].fareEstimate, { n: dinars });
}

/** One mode table: API vocabulary in, localisation key + colour + key out. */
export function modeInfo(raw: string, lineId = ""): { key: ModeKey; labelKey: string; color: string } {
  switch (raw) {
    case "louaj": return { key: "louaj", labelKey: "modeLouage", color: "#7c3aed" };
    case "train": return { key: "train", labelKey: "modeTrain", color: "#7b2d8e" };
    case "taxi": return { key: "taxi", labelKey: "modeTaxi", color: "#e0a800" };
    case "walk": return { key: "walk", labelKey: "modeWalk", color: "#94a3b8" };
    case "rural": return { key: "rural", labelKey: "modeRural", color: "#2e9e5b" };
    case "tram": return { key: "tram", labelKey: "modeBus", color: "#1f6f8b" };
    case "metro":
      // TGM only when the line is the TGM; all other metro is Métro.
      return lineId.toLowerCase().includes("tgm")
        ? { key: "tgm", labelKey: "modeTgm", color: "#1f6f8b" }
        : { key: "metro", labelKey: "modeMetro", color: "#1f6f8b" };
    default: return { key: "bus", labelKey: "modeBus", color: "#2e9e5b" };
  }
}

function validLeg(l: any): boolean {
  return !!l && typeof l === "object" && Number.isFinite(Number(l.distance_m));
}

export async function planRoutes(
  from: Place,
  to: Place,
  _now?: Date,
  options: PlanOptions = {},
): Promise<PlanResult> {
  if (from.id === to.id) return { kind: "empty", message: "same place" };
  const url = `/api/v1/route/plan?start_lat=${from.pos[0]}&start_lon=${from.pos[1]}` +
    `&end_lat=${to.pos[0]}&end_lon=${to.pos[1]}&max_itineraries=6`;
  const controller = new AbortController();
  const timeoutMs = options.timeoutMs ?? 30_000;
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  const relayAbort = () => controller.abort();
  options.signal?.addEventListener("abort", relayAbort, { once: true });
  try {
    let res: Response;
    try {
      res = await fetch(url, { signal: controller.signal });
    } catch (e) {
      if (controller.signal.aborted) return { kind: "error", error: "timeout" };
      return { kind: "error", error: "network" };
    }
    if (!res.ok) return { kind: "error", error: "server" };
    let data: any;
    try { data = await res.json(); } catch { return { kind: "error", error: "invalid" }; }
    if (!data || !Array.isArray(data.itineraries)) return { kind: "error", error: "invalid" };
    if (controller.signal.aborted) return { kind: "error", error: "timeout" };
    const its = data.itineraries.filter((it: any) =>
      it && Array.isArray(it.legs) && it.legs.every(validLeg) && Number.isFinite(Number(it.duration_min)));
    if (!its.length) return { kind: "empty", message: String(data.message || "no route") };
    return {
      kind: "ok",
      routes: its.map((it: any, idx: number) => toRouteOption(to, it, idx)),
      message: data.message ?? null,
    };
  } finally {
    clearTimeout(timer);
    options.signal?.removeEventListener("abort", relayAbort);
  }
}

function toRouteOption(to: Place, it: any, idx: number): RouteOption {
  const modes: string[] = Array.isArray(it.modes_used) ? it.modes_used : ["walk"];
  const legs = it.legs as any[];
  // The primary mode comes from the first ride leg, not from modes_used: only
  // the leg carries the line id, and `metro_56_tgm` must be shown as TGM.
  const firstRide = legs.find((l: any) => l && l.type === "ride" && l.mode);
  const primary = modeInfo(
    String(firstRide?.mode || modes[0] || "walk"),
    String(firstRide?.line || ""),
  );
  const steps: Step[] = [];
  const legKinds: ModeKey[] = [];
  const legGeometries: LatLng[][] = [];
  const walkPaths: LatLng[][] = [];
  let waitMin: number | null = null;

  for (const leg of legs) {
    if (leg.wait_min != null && Number.isFinite(Number(leg.wait_min))) {
      const w = Math.max(0, Math.round(Number(leg.wait_min)));
      waitMin = waitMin == null ? w : Math.min(waitMin, w);
    }
    // Per-leg geometry: never concatenate ride legs into one polyline.
    const pts: LatLng[] = Array.isArray(leg.geometry)
      ? leg.geometry.filter((p: any) => Array.isArray(p) && p.length >= 2 && Number.isFinite(Number(p[0])))
          .map((p: any) => [Number(p[0]), Number(p[1])] as LatLng)
      : [];
    if (pts.length >= 2) {
      legGeometries.push(pts);
      if (leg.type === "walk") walkPaths.push(pts);
    }
    if (leg.type === "walk") {
      steps.push({ kind: "walk", target: to, minutes: Math.round(Number(leg.duration_min) || 0), label: leg.label });
    } else if (leg.type === "ride") {
      const raw = String(leg.mode || "bus");
      const mi = modeInfo(raw, String(leg.line || ""));
      legKinds.push(mi.key);
      steps.push({
        kind: (["bus", "rural", "tram", "metro", "train", "louaj", "taxi"].includes(raw) ? raw : "bus") as Mode,
        target: { fr: leg.to_name || to.fr, ar: leg.to_name || to.ar, en: leg.to_name || to.en },
        line: T.fr[mi.labelKey] || mi.key, // human label in a stable locale, never the raw id
        label: leg.label,
        minutes: Math.round(Number(leg.duration_min) || 0),
        stops: leg.stops ? Math.round(Number(leg.stops)) : undefined,
      });
    }
  }
  const complete = it.geometry_complete === true;
  const stable = `${it.id || `opt_${idx + 1}`}|${modes.join(",")}|${legs.map((l: any) => `${l.mode}:${l.line}:${l.from_id || l.from_name}:${l.to_id || l.to_name}`).join(",")}`;
  return {
    id: stable,
    label: String(it.label || T.fr[primary.labelKey]),
    line: String(it.label || T.fr[primary.labelKey]),
    color: primary.color,
    primaryMode: primary.key,
    legKinds,
    legGeometries,
    minutes: Math.round(Number(it.duration_min) || 0),
    depart: null,
    arrive: null,
    waitMin,
    price: Number.isFinite(Number(it.fare_estimate_dinars)) ? Number(it.fare_estimate_dinars) : null,
    steps,
    walkPaths,
    stopsOnPath: legGeometries.flat().slice(1, -1),
    headsign: to,
    estimated: true,
    geometryComplete: complete,
    geometryNotice: complete ? null : T.fr.geometryNotice,
  };
}

export const hhmm = (d: Date) =>
  `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
