import { useEffect, useState } from "react";
import type { RouteOption } from "../routing";
import { hhmm, waitText } from "../routing";
import { type Lang } from "../i18n";
import { displayName, modeWord, formatDuration } from "../labels";

export default function LedBoard({ route, lang }: { route?: RouteOption; lang: Lang }) {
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
        <div className={`${badgeBg} grid h-11 min-w-16 shrink-0 place-items-center rounded-lg px-3 text-lg font-bold tracking-wide text-white shadow-inner`}>
          {modeWord(route.id, lang, route.primaryMode)}
        </div>
        <div className="min-w-0 flex-1">
          <div key={route.headsign.id + (showAr ? "ar" : "fr")} className="led-in">
            {showAr ? (
              <div className="led-ar truncate text-right text-2xl leading-tight" dir="rtl">{displayName(route.headsign.ar)}</div>
            ) : (
              <div className="led truncate text-2xl leading-tight">{displayName(lang === "en" ? route.headsign.en : route.headsign.fr)}</div>
            )}
          </div>
          <div className="led mt-1 truncate whitespace-nowrap text-xs opacity-70" data-testid="eta">
            ≈ {route.arrive ? hhmm(route.arrive) : "—"}
          </div>
        </div>
        <div className="shrink-0 text-right">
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
