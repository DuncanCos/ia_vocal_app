// Fil des phrases : ma voix traduite et sous-titres de l'écoute.
import { useEffect, useRef } from "react";
import type { Entry, Settings } from "./api";

const COLORS = ["#7cc4ff", "#ffb86b", "#8ee59b", "#ff8fc6", "#c9a2ff", "#ffe27a", "#6fe3d6", "#ff9b85"];
export const voiceColor = (voice: number | null) => (voice === null ? "#e6e6eb" : COLORS[voice % COLORS.length]);

function LineItem({ entry: { scope, line }, settings }: { entry: Entry; settings: Settings }) {
  const times = [`reconnaissance ${line.stt_ms} ms`, `traduction ${line.trad_ms} ms`];
  if (scope === "mic") times.push(`voix ${line.tts_ms} ms`);
  const who = scope === "mic" ? "Moi" : line.voice === null ? "Quelqu'un" : `Voix ${line.voice + 1}`;
  const color = scope === "mic" ? undefined : settings.voices ? voiceColor(line.voice) : "var(--listen-text)";
  return (
    <li className={scope}>
      <p className="who">
        <span style={{ color }}>{who}</span>
        <span className="delay" title={times.join(", ")}>{line.latency_ms} ms</span>
      </p>
      {line.src !== line.dst && <p className="src">{line.src}</p>}
      <p className="dst" style={{ color }}>{line.dst}</p>
    </li>
  );
}

export function Feed({ entries, settings }: { entries: Entry[]; settings: Settings }) {
  const list = useRef<HTMLOListElement>(null);
  const stuck = useRef(true); // reste en bas, sauf si on remonte lire
  useEffect(() => {
    if (stuck.current && list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [entries]);
  return (
    <ol className="feed" ref={list} aria-live="polite"
      onScroll={(e) => {
        const el = e.currentTarget;
        stuck.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}>
      {entries.length === 0 && <li className="empty">Ce que tu dis et ce que tu écoutes s'affichera ici, avec la traduction.</li>}
      {entries.map((e, i) => <LineItem key={i} entry={e} settings={settings} />)}
    </ol>
  );
}
