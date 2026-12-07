import type { Lang } from "./i18n";
import { T, fmt } from "./i18n";
import type { RouteOption, Step } from "./routing";

/** Latin mode words the API prefixes to `route.line`; stripped before re-labeling. */
const LATIN_MODE = /^(Bus|Train|Louage|Taxi|Marche|TGM|Métro|Metro|Tram|Rural)\s*·\s*/i;
const LATIN_DIRECT = /\s*·\s*direct\s*$/i;
const TAIL = /\s*·\s*(?:\d+\s*)?(?:direct|correspondances?|transferts?|مباشر|تبديل(?:ات)?)\s*$/i;

const LANGUAGES: Lang[] = ["fr", "ar", "en"];
const MODE_KEYS = [
  "modeBus", "modeTrain", "modeLouage", "modeTaxi", "modeWalk",
  "modeRural", "modeTgm", "modeMetro",
] as const;

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function isModeWord(value: string): boolean {
  const needle = value.trim().toLowerCase();
  return LANGUAGES.some((lang) =>
    MODE_KEYS.some((key) => T[lang][key].toLowerCase() === needle));
}

/**
 * Drop a leading mode word already present in `line`, in Latin or in the active
 * language, so an already-localized label is not prefixed twice. Also drops
 * trailing "direct"/transfer words, which we re-add from the structured data.
 */
function stripModeWord(line: string, primaryWord: string): string {
  let out = line.replace(LATIN_MODE, "").replace(LATIN_DIRECT, "").replace(TAIL, "");
  for (const w of LANGUAGES.flatMap((l) => MODE_KEYS.map((k) => T[l][k]))) {
    if (!w) continue;
    out = out.replace(new RegExp(`^${escapeRe(w)}\\s*·\\s*`), "");
  }
  // Keep each segment once and remove only the primary mode inside it, so
  // "Louage · Louage + Taxi" keeps "Taxi" but does not repeat "Louage".
  const primaryRe = new RegExp(escapeRe(primaryWord), "gi");
  const seen = new Set<string>();
  return out.split("·").map((part) =>
    part.replace(primaryRe, "").replace(/^\s*\+\s*|\s*\+\s*$/g, "").trim()
  ).filter((part) => {
    const key = part.toLowerCase();
    if (!part || TAIL.test(part) || seen.has(key)) return false;
    seen.add(key);
    return true;
  }).join(" · ");
}

function modeWordForMode(mode: string, lang: Lang): string {
  const t = T[lang];
  switch (mode) {
    case "tgm": return t.modeTgm;
    case "metro": return t.modeMetro;
    case "train": return t.modeTrain;
    case "louaj": return t.modeLouage;
    case "walk": return t.modeWalk;
    case "taxi": return t.modeTaxi;
    case "rural": return t.modeRural;
    default: return t.modeBus;
  }
}

function pluralKey(prefix: string, n: number, lang: Lang): string {
  const rule = new Intl.PluralRules(lang).select(n);
  return `${prefix}${rule.charAt(0).toUpperCase()}${rule.slice(1)}`;
}

/** Locale-aware stop count: 1 arrêt / 13 arrêts, including Arabic plural rules. */
export function formatStops(n: number, lang: Lang): string {
  return fmt(T[lang][pluralKey("stops", n, lang)] || T[lang].stops, { n });
}

/** Locale-aware transfer count. Zero is handled by the caller via `direct`. */
export function formatTransfers(n: number, lang: Lang): string {
  return fmt(T[lang][pluralKey("transfer", n, lang)] || T[lang].transferOther, { n });
}

/** One fare format everywhere: three decimals, local currency, local "(est.)". */
export function formatFare(dinars: number | null, lang: Lang): string {
  const t = T[lang];
  if (dinars == null || !Number.isFinite(dinars)) return t.fareUnavailable;
  return `${dinars.toFixed(3)} ${t.dt} ${t.estimateSuffix}`;
}

/** Title-case API names that arrive in ALL CAPS; data itself is untouched. */
export function displayName(value: string): string {
  const text = String(value || "");
  if (!text || text !== text.toUpperCase() || text === text.toLowerCase()) return text;
  return text.toLowerCase().replace(/(^|[\s-])([^\s-])/g, (_, sep: string, ch: string) =>
    `${sep}${ch.toUpperCase()}`);
}

/** Pure step-text formatter (extracted from App so it can be unit tested). */
export function stepText(s: Step, lang: Lang): string {
  const t = T[lang];
  const target = displayName(s.target[lang]);
  const label = String(s.line || "").trim();
  const mode = modeWordForMode(s.kind, lang);
  const lower = lang === "ar" ? mode : mode.toLowerCase();

  switch (s.kind) {
    case "walk":
      return fmt(t.walkTo, { x: target });
    case "metro": {
      const tgm = label.toLowerCase() === "tgm" ||
        label.toLowerCase() === t.modeTgm.toLowerCase();
      return fmt(t.take, { l: tgm ? t.modeTgm : (label && !isModeWord(label) ? label : t.modeMetro), x: target });
    }
    case "bus":
    case "train":
    case "louaj":
    case "rural": {
      const template = s.kind === "bus" ? t.takeBus
        : s.kind === "train" ? t.takeTrain
        : s.kind === "louaj" ? t.takeLouage
        : t.takeRural;
      return label && !isModeWord(label)
        ? fmt(template, { l: label, x: target })
        : fmt(t.take, { l: lower, x: target });
    }
    case "taxi":
      return fmt(t.taxi, { x: target });
    case "exit":
      return fmt(t.exit, { x: target });
    default:
      return "";
  }
}

/**
 * The card label comes from the API as "Bus · 1 h 38 · direct" — Latin in every
 * language. Rebuild the mode word in the active language and keep the rest.
 * The mode is stored on RouteOption.primaryMode; never parsed from the id.
 */
export function cardLabel(
  r: Pick<RouteOption, "primaryMode" | "line"> & { transfers?: number },
  lang: Lang,
): string {
  const t = T[lang];
  if (r.primaryMode === "walk") return `${t.modeWalk} · ${t.direct}`;
  const word = modeWordForMode(r.primaryMode, lang);
  const rest = stripModeWord(r.line || "", word);
  const transfers = Math.max(0, Math.round(Number(r.transfers) || 0));
  return [word, rest, transfers > 0 ? formatTransfers(transfers, lang) : t.direct]
    .filter(Boolean).join(" · ");
}

export function modeWord(_id: string, lang: Lang, mode?: string): string {
  return modeWordForMode(mode || "bus", lang);
}

/**
 * Format a route duration for the current locale.
 *
 * Values below one hour stay in minutes. Longer journeys use hours and the
 * remaining whole minutes, omitting a zero remainder: 58 min, 1 h 38 min, 2 h.
 * A negative input is clamped to zero rather than rendered.
 */
export function formatDuration(minutes: number, lang: Lang): string {
  const t = T[lang];
  const rounded = Math.max(0, Math.round(minutes));
  if (rounded < 60) return fmt(t.durationUnderHour, { n: rounded });
  const h = Math.floor(rounded / 60);
  const m = rounded - h * 60;
  if (m === 0) return fmt(t.durationHours, { h });
  return fmt(t.durationHoursAndMinutes, { h, m });
}

/** Compact form for one-segment labels, which omit the locale's unit words. */
export function formatDurationShort(minutes: number, lang: Lang): string {
  const t = T[lang];
  const rounded = Math.max(0, Math.round(minutes));
  if (rounded < 60) return fmt(t.durationUnderHour, { n: rounded });
  const h = Math.floor(rounded / 60);
  const m = rounded - h * 60;
  if (m === 0) return fmt(t.durationHoursShort, { h });
  return fmt(t.durationHoursAndMinutesShort, { h, m });
}
