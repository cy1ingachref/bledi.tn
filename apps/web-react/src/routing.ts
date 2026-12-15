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
  from?: string;          // boarding stop of a (grouped) ride leg
  line?: string;
  label?: string;
  minutes: number;
  stops?: number;
}

export interface RouteSegment {
  geometry: LatLng[];          // one raw leg, never merged across a mode change
  mode: ModeKey;               // transport type that owns this geometry
  color: string;               // resolved from modeInfo, not from the line id
  kind: "ride" | "walk";
  line: string;
  label: string;
}

export interface RouteStop {
  pos: LatLng;
  name: string;
  color: string;
  kind: "ride" | "walk";
}

export interface RouteOption {
  id: string;               // stable structural key; never parsed for a mode
  label: string;
  line: string;
  color: string;
  primaryMode: ModeKey;     // stored explicitly, not derived from id
  legKinds: ModeKey[];      // one per ride leg
  legGeometries: LatLng[][];// one array per leg with real geometry
  segments: RouteSegment[]; // same geometry, tagged with its transport type/color
  minutes: number;
  transfers: number;
  depart: Date | null;
  arrive: Date | null;
  waitMin: number | null;
  price: number | null;
  steps: Step[];
  walkPaths: LatLng[][];
  stopsOnPath: RouteStop[];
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

/** Empty when the API gave no boarding wait; never renders "wait null min". */
export function waitText(wait: number | null, lang: Lang): string {
  return wait == null || !Number.isFinite(wait) ? "" : fmt(T[lang].wait, { n: wait });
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

/** First boarding wait only: later legs' waits are not additional boarding waits. */
function firstBoardingWait(legs: any[]): number | null {
  for (const leg of legs) {
    if (leg?.wait_min != null && Number.isFinite(Number(leg.wait_min))) {
      return Math.max(0, Math.round(Number(leg.wait_min)));
    }
  }
  return null;
}

/** Only a real continuation of the same ride becomes one displayed step. */
function continuesRide(current: any, leg: any, line: string): boolean {
  if (!line || line !== current._line) return false;
  if (String(leg.mode || "bus") !== current._mode) return false;
  if (leg.from_id != null && current.to_id != null) {
    return String(leg.from_id) === String(current.to_id);
  }
  if (leg.from_name != null && current.to_name != null) {
    return String(leg.from_name) === String(current.to_name);
  }
  return false; // no way to prove contiguity: keep the legs separate
}

/**
 * The API emits one ride leg per stop pair. Merge only consecutive rides on
 * the same line AND mode that actually continue at the previous stop: keep the
 * first wait, sum driving time and distance, and count the hops. Geometry and
 * legKinds stay per-leg downstream.
 */
function groupedRideLegs(legs: any[]): any[] {
  const out: any[] = [];
  let current: any = null;
  for (const leg of legs) {
    if (!leg || leg.type !== "ride") {
      out.push(leg);
      current = null;
      continue;
    }
    const line = String(leg.line || "");
    const driving = Math.max(0, Number(leg.duration_min || 0) - Number(leg.wait_min || 0));
    if (!current || !continuesRide(current, leg, line)) {
      const seg = {
        ...leg,
        _line: line,
        _mode: String(leg.mode || "bus"),
        _driving_min: driving,
        from_name: leg.from_name,
        stops: 1,
        duration_min: driving + Number(leg.wait_min || 0),
      };
      out.push(seg);
      current = seg;
      continue;
    }
    current.to_name = leg.to_name ?? current.to_name;
    current.to_id = leg.to_id ?? current.to_id;
    current.to = leg.to ?? current.to;
    current.stops = Number(current.stops || 1) + 1;
    current.distance_m = Number(current.distance_m || 0) + Number(leg.distance_m || 0);
    current._driving_min += driving;
    current.duration_min = current._driving_min + Number(current.wait_min || 0);
  }
  return out;
}

export async function planRoutes(
  from: Place,
  to: Place,
  now?: Date,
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
      routes: its.map((it: any, idx: number) => toRouteOption(to, it, idx, now)),
      message: data.message ?? null,
    };
  } finally {
    clearTimeout(timer);
    options.signal?.removeEventListener("abort", relayAbort);
  }
}

function toRouteOption(to: Place, it: any, idx: number, now?: Date): RouteOption {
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
    const segments: RouteSegment[] = [];
    const waitMin = firstBoardingWait(legs);
    const displayLegs = groupedRideLegs(legs);

    // Geometry stays per raw leg: grouping is display-only, never a polyline merge.
    // Each segment keeps the transport type and resolved colour that owns it, so
    // the map can draw one colour per type and mark the boundary where it ends.
    for (const leg of legs) {
      const pts: LatLng[] = Array.isArray(leg.geometry)
        ? leg.geometry.filter((p: any) => Array.isArray(p) && p.length >= 2 && Number.isFinite(Number(p[0])))
            .map((p: any) => [Number(p[0]), Number(p[1])] as LatLng)
        : [];
      if (pts.length >= 2) {
        legGeometries.push(pts);
        if (leg.type === "walk") walkPaths.push(pts);
        const mi = modeInfo(String(leg.mode || "bus"), String(leg.line || ""));
        segments.push({
          geometry: pts,
          mode: mi.key,
          color: mi.color,
          kind: leg.type === "walk" ? "walk" : "ride",
          line: String(leg.line || ""),
          label: String(leg.label || ""),
        });
      }
      if (leg?.type === "ride") legKinds.push(modeInfo(String(leg.mode || "bus"), String(leg.line || "")).key);
    }

  for (let i = 0; i < displayLegs.length; i++) {
    const leg = displayLegs[i];
    if (leg.type === "walk") {
      // A walk leads to the next leg's boarding stop, or to the final
      // destination when it is the last leg. Never to the trip destination by
      // default: that is wrong for access walks.
      const next = displayLegs[i + 1];
      const boarding = next?.type === "ride" && next.from_name ? String(next.from_name) : null;
      const target = boarding
        ? { fr: boarding, ar: boarding, en: boarding }
        : to;
      steps.push({ kind: "walk", target, minutes: Math.round(Number(leg.duration_min) || 0), label: leg.label });
    } else if (leg.type === "ride") {
      const raw = String(leg.mode || "bus");
      const mi = modeInfo(raw, String(leg.line || ""));
      const destination = leg.to_name ? String(leg.to_name) : null;
      steps.push({
        kind: (["bus", "rural", "tram", "metro", "train", "louaj", "taxi"].includes(raw) ? raw : "bus") as Mode,
        target: {
          fr: destination || to.fr,
          ar: destination || to.ar,
          en: destination || to.en,
        },
        from: leg.from_name ? String(leg.from_name) : undefined,
        line: T.fr[mi.labelKey] || mi.key, // human label in a stable locale, never the raw id
        label: leg.label,
        minutes: Math.round(Number(leg.duration_min) || 0),
        stops: leg.stops ? Math.round(Number(leg.stops)) : undefined,
      });
    }
  }
  const complete = it.geometry_complete === true;
  const minutes = Math.round(Number(it.duration_min) || 0);
  // Arrival is an estimate: plan time + the API's total duration. The clock in
  // App.tsx ticks every 20 s; this base is captured once per plan so times do
  // not drift while the option card is on screen.
  const depart = now instanceof Date && Number.isFinite(now.getTime()) ? now : new Date();
  const arrive = new Date(depart.getTime() + minutes * 60_000);
  // Real stop markers: ride boarding/alighting points with names (no road joints).
  const stopsOnPath: RouteStop[] = [];
  for (const leg of legs) {
    const kind = leg?.type === "walk" ? "walk" : "ride";
    const mi = modeInfo(String(leg?.mode || "bus"), String(leg?.line || ""));
    const fromPos = Array.isArray(leg?.from) && Number.isFinite(Number(leg.from[0])) && Number.isFinite(Number(leg.from[1]))
      ? [Number(leg.from[0]), Number(leg.from[1])] as LatLng
      : (Array.isArray(leg?.geometry) && leg.geometry.length ? [Number(leg.geometry[0][0]), Number(leg.geometry[0][1])] as LatLng : null);
    const toPos = Array.isArray(leg?.to) && Number.isFinite(Number(leg.to[0])) && Number.isFinite(Number(leg.to[1]))
      ? [Number(leg.to[0]), Number(leg.to[1])] as LatLng
      : (Array.isArray(leg?.geometry) && leg.geometry.length ? [Number(leg.geometry[leg.geometry.length - 1][0]), Number(leg.geometry[leg.geometry.length - 1][1])] as LatLng : null);
    const fromName = String(leg?.from_name || "").trim();
    const toName = String(leg?.to_name || "").trim();
    if (fromPos) stopsOnPath.push({ pos: fromPos, name: fromName, color: mi.color, kind });
    if (toPos) stopsOnPath.push({ pos: toPos, name: toName, color: mi.color, kind });
  }

  const stable = `${it.id || `opt_${idx + 1}`}|${modes.join(",")}|${legs.map((l: any) => `${l.mode}:${l.line}:${l.from_id || l.from_name}:${l.to_id || l.to_name}`).join(",")}`;
  return {
    id: stable,
    label: String(it.label || T.fr[primary.labelKey]),
    line: String(it.label || T.fr[primary.labelKey]),
    color: primary.color,
    primaryMode: primary.key,
    legKinds,
        legGeometries,
        segments,
        minutes,
    transfers: Number.isFinite(Number(it.transfers)) ? Math.max(0, Math.round(Number(it.transfers))) : 0,
    depart,
    arrive,
    waitMin,
    price: Number.isFinite(Number(it.fare_estimate_dinars)) ? Number(it.fare_estimate_dinars) : null,
    steps,
    walkPaths,
    stopsOnPath,
    headsign: to,
    estimated: it.estimated === true,
    geometryComplete: complete,
    geometryNotice: complete ? null : T.fr.geometryNotice,
  };
}

export const hhmm = (d: Date) =>
  `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
