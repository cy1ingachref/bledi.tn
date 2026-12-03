import { useEffect, useState } from "react";
import type { RouteOption } from "../routing";
import { hhmm, waitText } from "../routing";
import type { Lang } from "../i18n";
import { modeWord, formatDuration } from "../labels";

export default function LedBoard({ route, lang, now }: { route?: RouteOption; lang: Lang; now: Date }) {
  const [showAr, setShowAr] = useState(false);
  useEffect(() => {
    const id = setInterval(() => setShowAr((v) => !v), 3500);
    return () => clearInterval(id);
  }, []);

  if (!route) return null;
  const wait = waitText(route.waitMin, lang);
  const badgeBg =
    route.primaryMode === "tgm" || route.primaryMode === "metro" ? "bg-brand"
    : route.primaryMode === "train" ? "bg-blue-600"
    : route.primaryMode === "louaj" ? "bg-violet-600"
    : route.primaryMode === "walk" ? "bg-slate-400"
    : route.primaryMode === "taxi" ? "bg-amber-500"
    : "bg-emerald-600";

  return (
    <div className="led-board led-scan relative overflow-hidden rounded-2xl px-4 py-3.5" dir="ltr">
      <div className="flex items-center gap-4">
        <div className={`${badgeBg} grid h-11 min-w-16 place-items-center rounded-lg px-3 text-lg font-bold tracking-wide text-white shadow-inner`}>
          {modeWord(route.id, lang, route.primaryMode)}
        </div>
        <div className="min-w-0 flex-1">
          <div key={route.headsign.id + (showAr ? "ar" : "fr")} className="led-in">
            {showAr ? (
              <div className="led-ar truncate text-right text-2xl leading-tight" dir="rtl">{route.headsign.ar}</div>
            ) : (
              <div className="led truncate text-2xl leading-tight">{lang === "en" ? route.headsign.en : route.headsign.fr}</div>
            )}
          </div>
          <div className="led mt-1 text-xs opacity-70">
            {route.depart ? hhmm(route.depart) : "—"} → {route.arrive ? hhmm(route.arrive) : "—"} <span className="blink">·</span> {hhmm(now)}
          </div>
        </div>
        <div className="text-right">
          {/* The big number is the journey duration; wait time is secondary. */}
          <div className="led text-2xl leading-none tabular-nums">{formatDuration(route.minutes, lang)}</div>
          {wait && (
            <div className="led mt-1 text-xs opacity-80" data-testid="wait">{wait}</div>
          )}
        </div>
      </div>
    </div>
  );
}
