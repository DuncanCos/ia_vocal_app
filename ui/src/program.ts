// Lien avec le programme, commun au PC et au téléphone : état, événements, erreurs.
import { useCallback, useEffect, useState } from "react";
import { api, on, type Download, type Entry, type Scope, type Settings, type Snapshot } from "./api";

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
      const stt = ["parakeet", "nemotron", "canary"]; // aucune reconnaissance installée : premier lancement
      if (!snap.models.some((m) => stt.includes(m.key) && m.installed)) setAsked(["mic", "listen"]);
    }, fail);
    return () => off.forEach((f) => f());
  }, [fail]);

  return { data, setData, asked, setAsked, download, error, clear: () => setError(null), fail, set };
}
