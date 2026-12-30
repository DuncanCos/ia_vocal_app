// Lien avec le programme, commun au PC et au téléphone : état, événements, erreurs.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, on, type Activity, type Download, type Entry, type Scope, type Settings, type Snapshot } from "./api";
import type { Voices } from "./Wave";

const KEPT = 300;

export function useProgram() {
  const [data, setData] = useState<Snapshot | null>(null);
  const [asked, setAsked] = useState<Scope[] | null>(null); // modèles à télécharger
  const [download, setDownload] = useState<Download | null>(null);
  const [error, setError] = useState<string | null>(null);

  const fail = useCallback((e: unknown) => setError(String(e)), []);
  const set = useCallback((patch: Partial<Settings>) => {
    // L'interface suit tout de suite ; le programme confirme par « settings ».
    setData((d) => d && { ...d, view: { ...d.view, settings: { ...d.view.settings, ...patch } } });
    api.update(patch).catch(fail);
  }, [fail]);

  useEffect(() => {
    const patch = (p: Partial<Snapshot>) => setData((d) => d && { ...d, ...p });
    const off = [
      on("phases", (phases) => patch({ phases })),
      on("settings", (view) => patch({ view })),
      on("models", (models) => patch({ models })),
      on("line", (e: Entry) => setData((d) => d && { ...d, lines: [...d.lines, e].slice(-KEPT) })),
      on("need-models", (scope) => setAsked([scope])), // par-dessus les réglages ouverts
      on("download", (d) => {
        setDownload(d);
        if (!d.active && !d.error) setAsked(null);
      }),
    ];
    void api.snapshot().then((snap) => {
      setData(snap);
      const stt = ["cohere", "parakeet", "nemotron", "canary"]; // aucune reconnaissance installée : premier lancement
      if (!snap.models.some((m) => stt.includes(m.key) && m.installed)) setAsked(["mic", "listen"]);
    }, fail);
    return () => off.forEach((f) => f());
  }, [fail]);

  return { data, setData, asked, setAsked, download, error, clear: () => setError(null), fail, set };
}

const IDLE: Activity = { level: 0, speaking: false, working: false, saying: false };
const same = (a: Activity, b: Activity) => a.speaking === b.speaking && a.working === b.working && a.saying === b.saying;

/** Activité de chaque côté tant que `on` : l'état en clair, et les niveaux pour l'onde. */
export function useActivity(on: boolean) {
  const levels = useRef<Voices>({ micLevel: 0, listenLevel: 0 });
  const [now, setNow] = useState<[Activity, Activity]>([IDLE, IDLE]);
  useEffect(() => {
    levels.current = { micLevel: 0, listenLevel: 0 };
    setNow([IDLE, IDLE]);
    if (!on) return;
    const timer = setInterval(async () => {
      if (document.hidden) return;
      const next = await api.levels();
      levels.current = { micLevel: next[0].level, listenLevel: next[1].level };
      setNow((old) => (same(old[0], next[0]) && same(old[1], next[1]) ? old : next));
    }, 50);
    return () => clearInterval(timer);
  }, [on]);
  return { levels, mic: now[0], listen: now[1] };
}
