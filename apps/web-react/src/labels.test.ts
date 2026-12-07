import { describe, expect, it } from "vitest";
import {
  cardLabel,
  displayName,
  formatDuration,
  formatDurationShort,
  formatFare,
  formatStops,
  modeWord,
  stepText,
} from "./labels";
import { T } from "./i18n";
import type { Lang } from "./i18n";
import type { Mode, Step } from "./routing";

const LANGS: Lang[] = ["fr", "ar", "en"];

describe("i18n dictionaries", () => {
  it("have identical keys in every language", () => {
    // A missing key renders as `undefined` in the UI, so parity is the guard.
    const keySets = LANGS.map((l) => new Set(Object.keys(T[l])));
    for (const [i, keys] of keySets.entries()) {
      expect([...keys].sort(), `keys for ${LANGS[i]}`).toEqual([...keySets[0]].sort());
    }
  });

  it("have no empty translations", () => {
    for (const lang of LANGS) {
      for (const [k, v] of Object.entries(T[lang])) {
        expect(v.trim(), `${lang}.${k}`).not.toBe("");
      }
    }
  });
});

describe("cardLabel", () => {
  it("localizes the mode word the API sends in Latin", () => {
    expect(cardLabel({ primaryMode: "bus", line: "Bus · 1 h 38 · direct" }, "ar")).toBe("حافلة · 1 h 38 · مباشر");
    expect(cardLabel({ primaryMode: "train", line: "Train · 10 h 51 · direct" }, "ar")).toBe("قطار · 10 h 51 · مباشر");
    expect(cardLabel({ primaryMode: "bus", line: "Bus · 1 h 38 · direct" }, "en")).toBe("Bus · 1 h 38 · direct");
    expect(cardLabel({ primaryMode: "bus", line: "Bus · 1 h 38 · direct" }, "fr")).toBe("Bus · 1 h 38 · direct");
  });

  it("labels walking without inventing a line", () => {
    expect(cardLabel({ primaryMode: "walk", line: "Marche · 14 h 02 · direct" }, "ar")).toBe("مشي · مباشر");
    expect(cardLabel({ primaryMode: "walk", line: "Marche · 14 h 02 · direct" }, "en")).toBe("Walk · direct");
    expect(cardLabel({ primaryMode: "walk", line: "Marche · 14 h 02 · direct" }, "fr")).toBe("Marche · direct");
  });

  it("survives a missing or already-localized line", () => {
    expect(cardLabel({ primaryMode: "bus", line: "" }, "ar")).toBe("حافلة · مباشر");
    // An Arabic line must not be double-prefixed with a Latin mode word.
    expect(cardLabel({ primaryMode: "bus", line: "حافلة · 1 h 38" }, "ar")).toBe("حافلة · 1 h 38 · مباشر");
  });

  it("replaces the API's Metro word with TGM, never repeating it", () => {
    expect(cardLabel({ primaryMode: "tgm", line: "Metro · 1 h 01 · direct" }, "fr")).toBe("TGM · 1 h 01 · direct");
    expect(cardLabel({ primaryMode: "tgm", line: "Métro · 1 h 01 · direct" }, "en")).toBe("TGM · 1 h 01 · direct");
  });

  it("never shows direct together with a transfer count", () => {
    const line = "Louage · 2 h 30 · 1 correspondance";
    expect(cardLabel({ primaryMode: "louaj", line, transfers: 1 }, "fr"))
      .toBe("Louage · 2 h 30 · 1 correspondance");
    expect(cardLabel({ primaryMode: "louaj", line, transfers: 0 }, "fr"))
      .toBe("Louage · 2 h 30 · direct");
  });

  it("shows each mode once in a mixed-mode label", () => {
    expect(cardLabel(
      { primaryMode: "louaj", line: "Louage · Louage + Taxi · direct" }, "fr",
    )).toBe("Louage · Taxi · direct");
  });
});

describe("stepText", () => {
  const target = { fr: "Gare", ar: "محطة", en: "Station" };
  const step = (kind: Step["kind"], line: string): Step =>
    ({ kind, target, line, minutes: 5 });

  it("omits a line label that repeats the mode", () => {
    expect(stepText(step("bus", "Bus"), "fr")).toBe("Prenez le bus direction Gare");
    expect(stepText(step("train", "Train"), "fr")).toBe("Prenez le train direction Gare");
    expect(stepText(step("bus", ""), "en")).toBe("Take the bus towards Station");
  });

  it("keeps a real line label when it is not a mode word", () => {
    expect(stepText(step("bus", "12"), "fr")).toBe("Prenez le bus 12 direction Gare");
  });

  it("keeps the TGM wording for the TGM line and labels other metro as Métro", () => {
    expect(stepText(step("metro", "TGM"), "fr")).toBe("Prenez le TGM direction Gare");
    expect(stepText(step("metro", "Métro"), "fr")).toBe("Prenez le Métro direction Gare");
  });

  it("handles rural and empty labels", () => {
    expect(stepText(step("rural", "Transport rural"), "fr"))
      .toBe("Prenez le transport rural direction Gare");
    expect(stepText(step("walk", ""), "fr")).toBe("Marchez jusqu'à Gare");
  });
});

describe("formatStops", () => {
  it("uses Intl.PluralRules in all three locales", () => {
    expect(formatStops(1, "fr")).toBe("1 arrêt");
    expect(formatStops(13, "fr")).toBe("13 arrêts");
    expect(formatStops(1, "en")).toBe("1 stop");
    expect(formatStops(13, "en")).toBe("13 stops");
    expect(formatStops(0, "ar")).toBe("لا محطات");
    expect(formatStops(1, "ar")).toBe("محطة واحدة");
    expect(formatStops(2, "ar")).toBe("محطتان");
    expect(formatStops(3, "ar")).toBe("3 محطات");
  });
});

describe("formatFare", () => {
  it("uses three decimals and a localized estimate marker everywhere", () => {
    expect(formatFare(0.6, "fr")).toBe("0.600 DT (est.)");
    expect(formatFare(20, "en")).toBe("20.000 TND (est.)");
    expect(formatFare(18.42, "ar")).toBe("18.420 د.ت (تقديري)");
    expect(formatFare(null, "fr")).toBe("Tarif non fourni");
  });
});

describe("displayName", () => {
  it("title-cases ALL-CAPS names without touching data", () => {
    expect(displayName("TUNIS MARINE NORD")).toBe("Tunis Marine Nord");
    expect(displayName("Sfax - Gare Routière")).toBe("Sfax - Gare Routière");
  });
});

describe("modeWord", () => {
  it("returns the LED badge word per language", () => {
    expect(modeWord("bus", "ar", "bus")).toBe("حافلة");
    expect(modeWord("train", "ar", "train")).toBe("قطار");
    expect(modeWord("walk", "ar", "walk")).toBe("مشي");
    expect(modeWord("louage", "ar", "louaj")).toBe("لواج");
    expect(modeWord("taxi", "ar", "taxi")).toBe("تاكسي");
    expect(modeWord("tgm", "ar", "tgm")).toBe("TGM");
  });

  it("falls back to Latin for non-Arabic", () => {
    expect(modeWord("bus", "en", "bus")).toBe("Bus");
    expect(modeWord("walk", "fr", "walk")).toBe("Marche");
  });

  it("covers every Mode the router can emit", () => {
    const modes: Mode[] = ["tgm", "bus", "train", "louage", "taxi", "walk"];
    for (const m of modes) {
      for (const lang of LANGS) {
        expect(modeWord(m, lang, m === "louage" ? "louaj" : m === "tgm" ? "tgm" : m), `${m}/${lang}`).not.toBe("");
      }
    }
  });
});


describe("duration formatting", () => {
  it("stays in minutes below one hour", () => {
    expect(formatDuration(0, "fr")).toBe("0 min");
    expect(formatDuration(59, "fr")).toBe("59 min");
    expect(formatDuration(58, "en")).toBe("58 min");
    expect(formatDuration(58, "ar")).toBe("58 دق");
    expect(formatDurationShort(59, "fr")).toBe("59 min");
  });

  it("shows hours and the remaining minutes once the duration reaches an hour", () => {
    expect(formatDuration(60, "fr")).toBe("1 h");
    expect(formatDuration(98, "fr")).toBe("1 h 38 min");
    expect(formatDuration(120, "ar")).toBe("2 س");
    expect(formatDuration(651, "ar")).toBe("10 س 51 دق");
    expect(formatDuration(651, "en")).toBe("10 h 51 min");
  });

  it("uses the compact form when the locale omits unit words", () => {
    expect(formatDurationShort(98, "fr")).toBe("1 h 38");
    expect(formatDurationShort(120, "fr")).toBe("2 h");
    expect(formatDurationShort(60, "fr")).toBe("1 h");
    expect(formatDurationShort(125, "fr")).toBe("2 h 05");
  });

  it("rounds and clamps malformed durations", () => {
    expect(formatDuration(59.6, "en")).toBe("1 h");
    expect(formatDuration(-5, "fr")).toBe("0 min");
  });
});
