// Sous-titres flottants (fenêtre « overlay », voir src-tauri/src/overlay.rs).
import { useEffect, useState } from "react";
import { api, on, type Line } from "./api";
import { voiceColor } from "./lines";

const SAMPLE = "Les sous-titres s'afficheront ici.";
const MAX = 2; // au-delà, on lit au lieu de jouer

export default function Overlay() {
  const [lines, setLines] = useState<{ line: Line; until: number }[]>([]);
  const [sample, setSample] = useState(false);
  const [view, setView] = useState({ top: false, voices: true, size: 100 });

  useEffect(() => {
    let place = "";
    let timer = 0;
    const preview = () => {
      setSample(true);
      clearTimeout(timer);
      timer = window.setTimeout(() => setSample(false), 3500);
    };
    void api.snapshot().then(({ view: { settings: s }, phases }) => {
      place = `${s.overlay_top}/${s.overlay_margin}/${s.overlay_size}`;
      setView({ top: s.overlay_top, voices: s.voices, size: s.overlay_size });
      if (phases.listen.kind !== "running") preview();
    });
    const off = [
      on("settings", ({ settings: s }) => {
        setView({ top: s.overlay_top, voices: s.voices, size: s.overlay_size });
        if (place && place !== `${s.overlay_top}/${s.overlay_margin}/${s.overlay_size}`) preview();
        place = `${s.overlay_top}/${s.overlay_margin}/${s.overlay_size}`;
      }),
      on("line", ({ scope, line }) => {
        if (scope !== "listen") return;
        setSample(false);
        const life = Math.min(12, 4 + 0.06 * line.dst.length) * 1000; // le temps de lire
        setLines((l) => [...l, { line, until: Date.now() + life }].slice(-MAX));
      }),
    ];
    const prune = setInterval(() => setLines((l) => (l.some((x) => x.until < Date.now()) ? l.filter((x) => x.until >= Date.now()) : l)), 250);
    return () => {
      off.forEach((f) => f());
      clearInterval(prune);
      clearTimeout(timer);
    };
  }, []);

  if (!lines.length && !sample) return null;
  return (
    <div className={view.top ? "captions top" : "captions"}>
      <div className="captions-box" style={{ fontSize: `${view.size}%` }}>
        {!lines.length && <p className="caption">{SAMPLE}</p>}
        {lines.map(({ line }) => (
          <div key={line.id}>
            {line.lang !== "fr" && <p className="caption-src">{line.src}</p>}
            <p className="caption" style={view.voices ? { color: voiceColor(line.voice, true) } : undefined}>{line.dst}</p>
          </div>
        ))}
      </div>
    </div>
  );
}
