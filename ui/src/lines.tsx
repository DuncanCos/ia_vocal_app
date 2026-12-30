// Phrases d'un côté : les miennes traduites, ou celles des autres en français.
import { useEffect, useRef } from "react";
import type { Entry, Scope, Settings } from "./api";

/** Une couleur par voix : sur l'encre claire, puis sur fond sombre (sous-titres flottants). */
const COLORS = [
  ["#1f3fa8", "#a9c1ff"], ["#4a0e1f", "#ffb9a8"], ["#0b5a4c", "#8fe3cb"], ["#74288a", "#e0b3f2"],
  ["#7f3600", "#ffc48a"], ["#9b1238", "#ffa3bc"], ["#23536f", "#a9d8ee"], ["#4d4800", "#e3dc8a"],
];
export const voiceColor = (voice: number | null, dark = false) =>
  voice === null ? undefined : COLORS[voice % COLORS.length][dark ? 1 : 0];

export function Said({ entries, scope, settings, empty }: { entries: Entry[]; scope: Scope; settings: Settings; empty: string }) {
  const list = useRef<HTMLOListElement>(null);
  const stuck = useRef(true); // reste en bas, sauf si on remonte lire
  const lines = entries.filter((e) => e.scope === scope).map((e) => e.line);
  useEffect(() => {
    if (stuck.current && list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [lines.length]);
  return (
    <ol className="said" ref={list} aria-live="polite"
      onScroll={(e) => {
        const el = e.currentTarget;
        stuck.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}>
      {lines.length === 0 && <li className="empty">{empty}</li>}
      {lines.map((line, i) => {
        const color = scope === "listen" && settings.voices ? voiceColor(line.voice) : undefined;
        const times = [`reconnaissance ${line.stt_ms} ms`, `traduction ${line.trad_ms} ms`];
        if (scope === "mic") times.push(`voix ${line.tts_ms} ms`);
        return (
          <li key={i} style={{ color }} title={`${line.latency_ms} ms : ${times.join(", ")}`}>
            {scope === "listen" && settings.voices && <p className="who">{line.voice === null ? "Quelqu'un" : `Voix ${line.voice + 1}`}</p>}
            {line.src !== line.dst && <p className="src">{line.src}</p>}
            <p className="dst">{line.dst}</p>
          </li>
        );
      })}
    </ol>
  );
}
