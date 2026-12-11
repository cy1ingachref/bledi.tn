import { useEffect, useRef, useState } from "react";
import * as ml from "maplibre-gl";
import "maplibre-gl/dist/maplibre-gl.css";
import { LogoControl } from "@maptoolkit/maplibre-logo-control";
import "@maptoolkit/maplibre-logo-control/style.css";
import { setupMapLibreWorker } from "../maplibre/setup";
import { TGM, type Place } from "../data";
import { linePathRuns, type LineDetail } from "../catalog";
import type { RouteOption, RouteSegment } from "../routing";

interface Props {
  from: Place | null;
  to: Place | null;
  route?: RouteOption;
  isMobile: boolean;
  sidebarWidth: number;
  sheetHeight: number;
  dark: boolean;
  /** Line catalog selection: its stops and track, drawn instead of a planned route. */
  line?: LineDetail | null;
}

// Maptoolkit Dark is free and needs no API key; their terms require the
// LogoControl below plus the attribution its `mtk` source already carries.
const STYLE = "https://styles.maptoolkit.org/dark.json";
const SOURCES = ["ctx", "track", "stops", "route", "walks", "route-stops", "pivots"];
const EMPTY = { type: "FeatureCollection" as const, features: [] };

// Station dots are hidden below zoom 13: at city-wide zoom they overlap the
// route line and obscure it; from zoom 13 (neighbourhood scale) they appear.
const STATION_DOT_MIN_ZOOM = 13;
// Route/track widths grow with zoom so a line stays legible at both scales.
const widthByZoom = (at10: number, at16: number) =>
  ["interpolate", ["linear"], ["zoom"], 10, at10, 16, at16] as unknown as number;

type LL = [number, number];
const xy = ([lat, lon]: LL): [number, number] => [lon, lat];
const ok = ([lat, lon]: LL) => Number.isFinite(lat) && Number.isFinite(lon);

// Chaikin corner-cutting: rounds sharp joints into a smooth "snake" body while
// keeping endpoints pinned (so the line still meets stations exactly).
const smoothPath = (pts: LL[], iterations = 2): LL[] => {
  if (pts.length < 3) return pts;
  let out = pts;
  for (let k = 0; k < iterations; k++) {
    const next: LL[] = [out[0]];
    for (let i = 0; i < out.length - 1; i++) {
      const a = out[i];
      const b = out[i + 1];
      next.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
      next.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
    }
    next.push(out[out.length - 1]);
    out = next;
  }
  return out;
};

const lineFC = (paths: LL[][], props: Record<string, unknown> = {}, smooth = true) => ({
  type: "FeatureCollection" as const,
  features: paths
    .map((p) => p.filter(ok))
    .filter((p) => p.length > 1)
    .map((path) => {
      const pts = smooth ? smoothPath(path) : path;
      return {
        type: "Feature" as const,
        properties: props,
        geometry: { type: "LineString" as const, coordinates: pts.map(xy) },
      };
    }),
});

const pointFC = (pts: { pos: LL; label?: string; main?: boolean; color?: string }[]) => ({
  type: "FeatureCollection" as const,
  features: pts.filter((pt) => ok(pt.pos)).map((pt) => ({
    type: "Feature" as const,
    properties: { label: pt.label ?? "", main: pt.main ?? false, color: pt.color ?? "#1f6f8b" },
    geometry: { type: "Point" as const, coordinates: xy(pt.pos) },
  })),
});

const MODE_LABEL: Record<string, string> = {
  bus: "Bus",
  rural: "Rural",
  tram: "Tram",
  metro: "Métro",
  tgm: "TGM",
  train: "Train",
  louaj: "Louage",
  taxi: "Taxi",
  walk: "Marche",
};

const modeLabel = (mode: string) => MODE_LABEL[mode] ?? mode;

const routeSegments = (route: RouteOption): RouteSegment[] =>
  route.segments?.length
    ? route.segments
    : route.legGeometries.map((geometry) => ({
        geometry,
        mode: route.primaryMode,
        color: route.color,
        kind: "ride" as const,
        line: "",
        label: "",
      }));

// Real station stops for a planned route (boarding/alighting names), not road joints.
const routeStopFeatures = (route: RouteOption) => {
  const pts = (route.stopsOnPath || []) as any[];
  const out: { pos: LL; color: string; label: string }[] = [];
  for (const s of pts) {
    if (s?.kind === "walk") continue; // show transit stations, not walk endpoints
    const pos = (Array.isArray(s) ? s : s?.pos) as LL | undefined;
    if (!pos || !ok(pos)) continue;
    const name = String(s?.name || s?.label || "").trim();
    if (!name) continue;
    out.push({
      pos,
      color: (s?.color as string) || route.color,
      label: name,
    });
  }
  const seen = new Set<string>();
  return out.filter((p) => {
    const k = `${p.pos[0].toFixed(6)},${p.pos[1].toFixed(6)}`;
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
};

/** One marker per boundary where the transport type changes. */
const routePivots = (segments: RouteSegment[]) => {
  const out: { pos: LL; label: string; color: string; main: boolean }[] = [];
  for (let i = 1; i < segments.length; i++) {
    const prev = segments[i - 1];
    const cur = segments[i];
    if (prev.mode === cur.mode) continue; // same transport type: no point
    const pos = prev.geometry[prev.geometry.length - 1];
    if (!ok(pos)) continue;
    out.push({
      pos,
      label: `${modeLabel(prev.mode)} → ${modeLabel(cur.mode)}`,
      color: cur.color,
      main: true,
    });
  }
  return out;
};

const routeFC = (segments: RouteSegment[]) => ({
  type: "FeatureCollection" as const,
  features: segments
    .map((s) => ({ ...s, geometry: s.geometry.filter(ok) }))
    .filter((s) => s.geometry.length > 1)
    .map((s) => ({
      type: "Feature" as const,
      properties: { color: s.color, mode: s.mode },
      geometry: { type: "LineString" as const, coordinates: smoothPath(s.geometry).map(xy) },
    })),
});

const addLine = (m: ml.Map, id: string, source: string, paint: Record<string, unknown>) =>
  m.addLayer({
    id, type: "line", source,
    layout: { "line-cap": "round", "line-join": "round" },
    paint,
  } as never);

let liveMap: ml.Map | null = null; // App.tsx's zoom buttons drive this handle

export default function MapView({ from, to, route, isMobile, sidebarWidth, sheetHeight, line }: Props) {
  const el = useRef<HTMLDivElement>(null);
  const mapRef = useRef<ml.Map | null>(null);
  const readyRef = useRef(false);
  const markers = useRef<ml.Marker[]>([]);
  const [ready, setReady] = useState(false);

  // Held in a ref so the mount effect never re-subscribes when props change.
  const draw = useRef<() => void>(() => {});
  draw.current = () => {
    const m = mapRef.current;
    if (!m || !readyRef.current) return;
    const set = (id: string, data: unknown) =>
      (m.getSource(id) as ml.GeoJSONSource | undefined)?.setData(data as never);

    // Compute the line geometry once and use it for both the source and the fit.
    const runs = line ? linePathRuns(line) : [];
    const stops = line
      ? line.stops
          .filter((s) => s.lat !== null && s.lon !== null)
          .map((s, i) => ({
            pos: [s.lat as number, s.lon as number] as LL,
            label: `${i + 1}. ${s.name || s.stop_id}`,
            main: i === 0 || i === line.stops.length - 1,
          }))
      : [];

    // A selected line and a planned route are mutually exclusive: drawing both
    // would put route dots on stations that are not on the shown line.
    set("ctx", line ? EMPTY : lineFC([TGM.map((s) => s.pos)]));
    set("track", line ? lineFC(runs) : EMPTY);
    set("stops", line ? pointFC(stops) : EMPTY);
    if (line || !route) {
          set("route", EMPTY);
          set("walks", EMPTY);
          set("route-stops", EMPTY);
          set("pivots", EMPTY);
        } else {
          // One feature per raw leg, tagged with the transport type that owns it.
          // The line layer reads each feature's colour, so every mode keeps its own
          // colour and the boundary where it ends is marked by a pivot dot.
          const segs = routeSegments(route);
          set("route", routeFC(segs));
          set("walks", lineFC(route.walkPaths));
          set("route-stops", pointFC(routeStopFeatures(route)));
          set("pivots", pointFC(routePivots(segs)));
        }

    // Reuse the app's existing .pin styling for the two endpoints.
    markers.current.forEach((mk) => mk.remove());
    markers.current = [];
    for (const [place, label, color] of [
      [from, "A", "#1f6f8b"],
      [to, "B", "#e03131"],
    ] as const) {
      if (!place) continue;
      const node = document.createElement("div");
      node.innerHTML = `<div class="pin" style="--c:${color}"><span></span><b>${label}</b></div>`;
      node.title = place.fr;
      markers.current.push(
        new ml.Marker({ element: node, anchor: "center" }).setLngLat(xy(place.pos)).addTo(m)
      );
    }

    const pts = [
      ...(from ? [from.pos] : []),
      ...(to ? [to.pos] : []),
      ...(route?.legGeometries.flat() ?? []),
      ...runs.flat(),
      ...stops.map((s) => s.pos),
    ].filter(ok);
    if (!pts.length) return;
    // A single point (or two identical points) gives a degenerate bounds box;
    // fitBounds can throw and blank the whole app. Fall back to a safe zoom.
    const distinct = new Set(pts.map(([la, lo]) => `${la},${lo}`)).size;
    if (distinct < 2) {
      m.setCenter(xy(pts[0]));
      m.setZoom(13);
      return;
    }
    const b = pts.reduce<[number, number, number, number]>(
      (a, [lat, lon]) => [Math.min(a[0], lon), Math.min(a[1], lat), Math.max(a[2], lon), Math.max(a[3], lat)],
      [Infinity, Infinity, -Infinity, -Infinity]
    );
    m.fitBounds([[b[0], b[1]], [b[2], b[3]]], {
      padding: isMobile
        ? { top: 80, bottom: sheetHeight + 30, left: 30, right: 30 }
        : { top: 60, bottom: 60, left: sidebarWidth + 60, right: 60 },
      duration: 800,
      maxZoom: 15,
    });
  };

  useEffect(() => {
    if (!el.current || mapRef.current) return;
    setupMapLibreWorker();
    const m = new ml.Map({
      container: el.current, style: STYLE,
      center: [10.25, 36.83], zoom: 12, attributionControl: { compact: true },
    });
    m.addControl(new LogoControl({ variant: "com" }), "bottom-left");
    mapRef.current = m;
    liveMap = m;
    (window as unknown as { __map: ml.Map }).__map = m;

    const install = () => {
      if (readyRef.current) return;
      SOURCES.forEach((id) => m.addSource(id, { type: "geojson", data: EMPTY as never }));

      addLine(m, "ctx-line", "ctx", {
        "line-color": "#8fc4d8", "line-width": widthByZoom(1, 3), "line-opacity": 0.35, "line-dasharray": [2, 3],
      });
      addLine(m, "track-casing", "track", { "line-color": "#fff", "line-width": widthByZoom(6, 14), "line-opacity": 0.85 });
      addLine(m, "track-core", "track", { "line-color": "#38bdf8", "line-width": widthByZoom(3, 9) });
      addLine(m, "route-casing", "route", { "line-color": "#fff", "line-width": widthByZoom(6, 16), "line-opacity": 0.9 });
      addLine(m, "route-core", "route", {
        "line-color": ["coalesce", ["get", "color"], "#1f6f8b"], "line-width": widthByZoom(3, 11),
      });
      addLine(m, "walk-line", "walks", {
        "line-color": "#cbd5e1", "line-width": widthByZoom(2, 7), "line-dasharray": [1, 2],
      });

      m.addLayer({
        id: "stops-dots", type: "circle", source: "stops",
        layout: {
          visibility: ["case", [">=", ["zoom"], STATION_DOT_MIN_ZOOM], "visible", "none"],
        },
        paint: {
          "circle-radius": ["case", ["get", "main"], 7, 5],
          "circle-color": "#38bdf8", "circle-stroke-color": "#0b1220", "circle-stroke-width": 2.5,
        },
      } as never);
      m.addLayer({
        id: "stops-labels", type: "symbol", source: "stops",
        minzoom: STATION_DOT_MIN_ZOOM,
        layout: {
          "text-field": ["get", "label"],
          "text-size": 11,
          "text-offset": [0, 1.2],
          "text-anchor": "top",
          "text-optional": true,
          "text-max-width": 10,
        },
        paint: {
          "text-color": "#e2e8f0",
          "text-halo-color": "#0b1220",
          "text-halo-width": 1.2,
        },
      } as never);

      m.addLayer({
        id: "route-stops-dots", type: "circle", source: "route-stops",
        paint: {
          "circle-radius": 5, "circle-color": "#fff",
          "circle-stroke-color": ["coalesce", ["get", "color"], "#1f6f8b"], "circle-stroke-width": 2.5,
        },
      } as never);
      m.addLayer({
        id: "route-stops-labels", type: "symbol", source: "route-stops",
        layout: {
          "text-field": ["get", "label"],
          "text-size": 11,
          "text-offset": [0, 1.1],
          "text-anchor": "top",
          "text-optional": true,
          "text-max-width": 10,
        },
        paint: {
          "text-color": "#e2e8f0",
          "text-halo-color": "#0b1220",
          "text-halo-width": 1.2,
        },
      } as never);

            // A white halo + coloured dot at every change of transport type.
            m.addLayer({
              id: "pivot-halo", type: "circle", source: "pivots",
              paint: { "circle-radius": 11, "circle-color": "#fff", "circle-opacity": 0.35 },
            } as never);
            m.addLayer({
              id: "pivot-dots", type: "circle", source: "pivots",
              paint: {
                "circle-radius": 6,
                "circle-color": ["get", "color"],
                "circle-stroke-color": "#fff",
                "circle-stroke-width": 2.5,
              },
            } as never);

            m.on("click", "stops-dots", (e) => {
        const f = e.features?.[0];
        if (!f) return;
        const [lon, lat] = (f.geometry as { coordinates: number[] }).coordinates;
        new ml.Popup({ closeButton: false }).setLngLat([lon, lat])
          .setText(String(f.properties?.label ?? "")).addTo(m);
      });
      m.on("mouseenter", "stops-dots", () => (m.getCanvas().style.cursor = "pointer"));
      m.on("mouseleave", "stops-dots", () => (m.getCanvas().style.cursor = ""));

      readyRef.current = true;
      setReady(true);
    };

    m.on("load", install);
    m.on("error", (e) => console.warn("MapLibre map error:", e.error?.message ?? e));
    return () => {
      m.off("load", install);
      markers.current.forEach((mk) => mk.remove());
      markers.current = [];
      m.remove();
      mapRef.current = null;
      liveMap = null;
      readyRef.current = false;
      setReady(false);
    };
  }, []);

  useEffect(() => { if (ready) draw.current(); },
    [from, to, route, line, isMobile, sidebarWidth, sheetHeight, ready]);

  return <div ref={el} className="map-root absolute inset-0 z-0" />;
}

export function zoom(d: 1 | -1) {
  if (liveMap) liveMap.easeTo({ zoom: liveMap.getZoom() + d, duration: 250 });
}
