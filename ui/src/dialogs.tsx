// Premier lancement, ou réglage qui demande un fichier absent.
import { useEffect, useState } from "react";
import { api, type Download, type ModelInfo, type Phases, type Preset, type Scope } from "./api";
import { Check, Dialog, Field, Select } from "./controls";

export const megabytes = (n: number) => (n >= 1e9 ? `${(n / 1e9).toFixed(1).replace(".", ",")} Go` : `${Math.max(1, Math.round(n / 1e6))} Mo`);

export const missingSize = (models: ModelInfo[], keys: string[]) =>
  models.filter((m) => keys.includes(m.key) && !m.installed).reduce((n, m) => n + m.size, 0);

/** « 300 Mo à télécharger », ou rien si tout est là. */
export const toDownload = (models: ModelInfo[], keys: string[]) => {
  const size = missingSize(models, keys);
  return size > 0 ? `${megabytes(size)} à télécharger` : "";
};

const WHAT: Record<Scope, string> = { mic: "Traduire ma voix", listen: "Sous-titrer les autres" };
const WHAT_PHONE: Record<Scope, string> = { mic: "Traduire ma voix", listen: "Traduire la personne en face" };

export function DownloadDialog({ scopes, needed, models, download, phases, presets, preset, presetModels, onClose, fail, phone }: {
  presets: Preset[]; preset: string | null; presetModels: Record<string, string[]>; scopes: Scope[]; needed: Record<Scope, string[]>; models: ModelInfo[]; download: Download | null; phases: Phases;
  onClose: () => void; fail: (e: unknown) => void; phone?: boolean;
}) {
  const [chosen, setChosen] = useState<Scope[]>(scopes);
  const size = (keys: string[]) => missingSize(models, keys);
  const keys = chosen.flatMap((c) => needed[c]);
  const wanted = models.filter((m) => keys.includes(m.key) && !m.installed);
  const both: Scope[] = ["mic", "listen"];
  const active = download?.active;
  // Un autre téléchargement peut déjà tourner : ce qui manque ici s'ajoute à sa file.
  const covered = active && wanted.every((m) => m.key === download.key || download.queue.includes(m.key));
  useEffect(() => {
    if (covered && scopes.length === 1) api.download([], scopes).catch(fail); // démarrera à la fin
  }, [covered, scopes, fail]);
  const start = () => {
    // Ce qui tournait ou qu'on a voulu lancer démarre une fois les modèles là.
    const then = scopes.length === 1 ? scopes : both.filter((c) => phases[c].kind === "running");
    api.download(wanted.map((m) => m.key), then).catch(fail);
  };
  return (
    <Dialog title={scopes.length > 1 ? "Avant de commencer" : "Il manque un fichier"} onClose={onClose}>
      <p>IA Vocal traduit sur ton appareil, sans rien envoyer en ligne. Pour cela, il télécharge ses voix et ses traductions une seule fois ; ensuite, plus besoin d'Internet.{phone && " Mieux vaut être en Wi-Fi."}</p>
      {covered ? (
        <div className="progress-box">
          <p>{download.label}{download.unpacking ? " : installation…" : ""}</p>
          <progress max={download.total || 1} value={download.done} />
          <p className="hint">{megabytes(download.done)} sur {megabytes(download.total)}. {phone ? "Tu peux quitter l'application, le téléchargement continue." : "Tu peux fermer cette fenêtre, le téléchargement continue."}</p>
          <button onClick={() => api.cancelDownload()}>Annuler</button>
        </div>
      ) : (
        <>
          {scopes.length > 1 && !phone && (
            <Field label="Qualité" hint={presets.find((p) => p.name === preset)?.description ?? "Tu pourras en changer plus tard."}>
              <Select value={preset ?? ""} onChange={(name) => name && api.applyPreset(name).catch(fail)}
                options={[
                  ...(preset ? [] : [{ value: "", label: "Mes réglages" }]),
                  ...presets.map((p) => ({ value: p.name, label: [p.name, toDownload(models, presetModels[p.name] ?? [])].filter(Boolean).join(" · ") })),
                ]} />
            </Field>
          )}
          {both.map((c) => size(needed[c]) > 0 && (
            <Check key={c} label={(phone ? WHAT_PHONE : WHAT)[c]} checked={chosen.includes(c)} hint={megabytes(size(needed[c]))}
              onChange={(on) => setChosen(on ? [...chosen, c] : chosen.filter((x) => x !== c))} />
          ))}
          {download?.error && <p className="error" role="alert">{download.error} Ce qui est déjà reçu est gardé.</p>}
          <button className="primary" disabled={!wanted.length} onClick={start}>
            {download?.error ? "Reprendre le téléchargement" : `Télécharger${wanted.length > 0 ? ` (${megabytes(size(keys))})` : ""}`}
          </button>
        </>
      )}
    </Dialog>
  );
}
