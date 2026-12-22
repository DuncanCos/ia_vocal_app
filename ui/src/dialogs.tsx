import { useEffect, useState } from "react";
import { api, type Devices, type Download, type ModelInfo, type Phases, type Preset, type Scope, type Settings, type Snapshot } from "./api";
import { Check, Dialog, Field, Group, KeyPicker, Select, Slider } from "./controls";

type Set = (patch: Partial<Settings>) => void;
interface Props {
  s: Settings;
  set: Set;
  onClose: () => void;
}

const percent = (v: number) => `${Math.round(v * 100)} %`;
const millis = (v: number) => `${v} ms`;
export const megabytes = (n: number) => (n >= 1e9 ? `${(n / 1e9).toFixed(1).replace(".", ",")} Go` : `${Math.max(1, Math.round(n / 1e6))} Mo`);

export function VoiceDialog({ s, set, onClose, voices, models }: Props & Pick<Snapshot, "voices" | "models">) {
  const list = voices[s.lang === "en" ? 0 : 1];
  const installed = (key: string) => models.find((m) => m.key === key)?.installed ?? true;
  return (
    <Dialog title="Ma voix" onClose={onClose}>
      <Group title="Voix traduite">
        <Field label="Je parle français, on entend">
          <Select value={s.lang} onChange={(lang) => set({ lang: lang as Settings["lang"] })}
            options={[{ value: "en", label: "de l'anglais" }, { value: "ru", label: "du russe" }]} />
        </Field>
        <Field label="Voix">
          <Select value={s.lang === "en" ? s.voice_en : s.voice_ru}
            onChange={(v) => set(s.lang === "en" ? { voice_en: v } : { voice_ru: v })}
            options={list.map((v) => ({ value: v.id, label: installed(v.model) ? v.label : `${v.label} · à télécharger` }))} />
        </Field>
        <Field label="Vitesse">
          <Slider value={s.speed} min={0.6} max={1.6} step={0.05} onChange={(speed) => set({ speed })}
            format={(v) => `${v.toFixed(2).replace(".", ",")}×`} />
        </Field>
        <Check label="Rattraper le retard" checked={s.catch_up} onChange={(catch_up) => set({ catch_up })}
          hint="Accélère un peu la voix quand plusieurs phrases attendent." />
      </Group>
      <Group title="Quand traduire">
        <div className="segmented" role="radiogroup" aria-label="Déclenchement">
          <button role="radio" aria-checked={!s.ptt} onClick={() => set({ ptt: false })}>Dès que je parle</button>
          <button role="radio" aria-checked={s.ptt} onClick={() => set({ ptt: true })}>Touche maintenue</button>
        </div>
        {s.ptt ? (
          <Field label="Touche"><KeyPicker value={s.ptt_key} onChange={(ptt_key) => set({ ptt_key })} /></Field>
        ) : (
          <>
            <Field label="Seuil de déclenchement" hint="Plus haut : ignore mieux le bruit, mais peut rater une voix douce.">
              <Slider value={s.threshold} min={0.2} max={0.9} step={0.05} format={percent} onChange={(threshold) => set({ threshold })} />
            </Field>
            <Field label="Fin de phrase après un silence de" hint="Plus court : traduction plus rapide, mais une hésitation coupe la phrase.">
              <Slider value={s.silence_ms} min={80} max={1500} step={10} format={millis} onChange={(silence_ms) => set({ silence_ms })} />
            </Field>
          </>
        )}
      </Group>
    </Dialog>
  );
}

export function ListenDialog({ s, set, onClose }: Props) {
  return (
    <Dialog title="Écoute" onClose={onClose}>
      <Group title="Sous-titres en français">
        <Field label="Langue entendue">
          <Select value={s.listen_lang} onChange={(v) => set({ listen_lang: v as Settings["listen_lang"] })}
            options={[
              { value: "auto", label: "Détecter (anglais, russe, français)" }, { value: "en", label: "Anglais" },
              { value: "ru", label: "Russe" }, { value: "fr", label: "Français, sans traduction" },
            ]} />
        </Field>
        <Field label="Fin de phrase après un silence de" hint="Plus court : sous-titres plus rapides, mais une hésitation coupe la phrase.">
          <Slider value={s.listen_silence_ms} min={200} max={1000} step={50} format={millis}
            onChange={(listen_silence_ms) => set({ listen_silence_ms })} />
        </Field>
        <Check label="Une couleur par voix" checked={s.voices} onChange={(voices) => set({ voices })} hint="Reconnaît qui parle." />
        <Check label="Atténuer la musique de fond" checked={s.denoise} onChange={(denoise) => set({ denoise })}
          hint="Sans cela, une musique peut empêcher de voir la fin des phrases." />
      </Group>
      <Group title="Sous-titres flottants">
        <Check label="Afficher par-dessus les autres fenêtres" checked={s.overlay} onChange={(overlay) => set({ overlay })} />
        {s.overlay && (
          <>
            <div className="segmented" role="radiogroup" aria-label="Position">
              <button role="radio" aria-checked={!s.overlay_top} onClick={() => set({ overlay_top: false })}>En bas</button>
              <button role="radio" aria-checked={s.overlay_top} onClick={() => set({ overlay_top: true })}>En haut</button>
            </div>
            <Field label="Distance au bord de l'écran">
              <Slider value={s.overlay_margin} min={0} max={60} step={1} format={(v) => `${v} %`}
                onChange={(overlay_margin) => set({ overlay_margin })} />
            </Field>
          </>
        )}
      </Group>
    </Dialog>
  );
}

export function ModelsDialog({ s, set, onClose, models }: Props & Pick<Snapshot, "models">) {
  const ready = (key: string) => (models.find((m) => m.key === key)?.installed ? "" : " · à télécharger");
  const installed = models.filter((m) => m.installed);
  return (
    <Dialog title="Modèles" onClose={onClose}>
      <Group title="Pour ma voix">
        <Field label="Reconnaissance vocale" hint={{
          parakeet: "Le plus juste dans la plupart des cas.",
          nemotron: "Transcrit pendant que tu parles : la traduction part plus tôt.",
          canary: "Plus léger, pour un ordinateur modeste.",
        }[s.stt]}>
          <Select value={s.stt} onChange={(v) => set({ stt: v as Settings["stt"] })}
            options={[
              { value: "parakeet", label: `Parakeet${ready("parakeet")}` },
              { value: "nemotron", label: `Nemotron, en continu${ready("nemotron")}` },
              { value: "canary", label: `Canary, léger${ready("canary")}` },
            ]} />
        </Field>
        <Field label="Détection de parole">
          <Select value={s.vad} disabled={s.ptt} onChange={(v) => set({ vad: v as Settings["vad"] })}
            options={[{ value: "silero", label: "Silero" }, { value: "ten", label: "TEN, plus réactif" }]} />
        </Field>
      </Group>
      <Group title={`Installés (${megabytes(installed.reduce((n, m) => n + m.size, 0))} téléchargés)`}>
        <ul className="models">
          {installed.map((m) => <li key={m.key}><span>{m.label}</span><span className="hint">{m.license}</span></li>)}
          {!installed.length && <li className="hint">Aucun pour l'instant.</li>}
        </ul>
      </Group>
    </Dialog>
  );
}

export function SettingsDialog({ s, set, onClose, presets, preset, setPresets, devices, reloadDevices, platform, version, fail }: Props & {
  presets: Preset[]; preset: string | null; setPresets: (p: Preset[]) => void; devices: Devices | null;
  reloadDevices: () => void; platform: string; version: string; fail: (e: unknown) => void;
}) {
  const [name, setName] = useState("");
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => void api.autostart(null).then(setAuto, () => setAuto(null)), []);
  const current = presets.find((p) => p.name === preset);
  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      setPresets(await api.savePreset(name));
      setName("");
    } catch (err) {
      fail(err);
    }
  };
  return (
    <Dialog title="Réglages" onClose={onClose}>
      <Group title="Préréglages">
        <ul className="presets">
          {presets.map((p) => (
            <li key={p.name}>
              <button className={p.name === preset ? "preset on" : "preset"} aria-pressed={p.name === preset}
                onClick={() => api.applyPreset(p.name).catch(fail)}>
                <span>{p.name}</span>
                {p.description && <span className="hint">{p.description}</span>}
              </button>
              {!p.builtin && (
                <button className="ghost" onClick={() => api.deletePreset(p.name).then(setPresets, fail)}>Supprimer</button>
              )}
            </li>
          ))}
        </ul>
        {!current && (
          <form className="row" onSubmit={save}>
            <input type="text" value={name} onChange={(e) => setName(e.target.value)} placeholder="Nom du préréglage" aria-label="Nom du préréglage" />
            <button disabled={!name.trim()}>Enregistrer mes réglages</button>
          </form>
        )}
      </Group>
      <Group title="Audio">
        <Check label="M'entendre aussi" checked={s.monitor} onChange={(monitor) => set({ monitor })}
          hint="Joue la voix traduite dans mes haut-parleurs en plus." />
        {devices?.cable_at_login != null && (
          <Check label="Micro virtuel prêt dès l'ouverture de session" checked={devices.cable_at_login}
            onChange={(on) => api.setCableAtLogin(on).catch(fail).finally(reloadDevices)}
            hint="Discord le trouve même s'il est lancé avant IA Vocal." />
        )}
        <button onClick={reloadDevices}>Actualiser les micros et les sorties</button>
      </Group>
      {auto !== null && (
        <Group title="Démarrage">
          <Check label={platform === "windows" ? "Démarrer avec Windows" : "Démarrer avec la session"} checked={auto}
            onChange={(on) => api.autostart(on).then(setAuto, fail)} hint="Reste dans la zone de notification." />
        </Group>
      )}
      <p className="hint about">IA Vocal {version}. Tout tourne sur cet appareil : rien n'est envoyé en ligne.</p>
    </Dialog>
  );
}

const WHAT: Record<Scope, string> = { mic: "Traduire ma voix", listen: "Écouter et sous-titrer" };

/** Premier lancement, ou réglage qui demande un modèle absent. */
export function DownloadDialog({ scopes, needed, models, download, phases, onClose, fail }: {
  scopes: Scope[]; needed: Record<Scope, string[]>; models: ModelInfo[]; download: Download | null; phases: Phases;
  onClose: () => void; fail: (e: unknown) => void;
}) {
  const [chosen, setChosen] = useState<Scope[]>(scopes);
  const missing = (keys: string[]) => models.filter((m) => keys.includes(m.key) && !m.installed);
  const size = (keys: string[]) => missing(keys).reduce((n, m) => n + m.size, 0);
  const wanted = missing(chosen.flatMap((c) => needed[c]));
  const both: Scope[] = ["mic", "listen"];
  const active = download?.active;
  const start = () => {
    // Ce qui tournait ou qu'on a voulu lancer démarre une fois les modèles là.
    const then = scopes.length === 1 ? scopes : both.filter((c) => phases[c].kind === "running");
    api.download(wanted.map((m) => m.key), then).catch(fail);
  };
  return (
    <Dialog title="Modèles à télécharger" onClose={onClose}>
      <p>La reconnaissance, la traduction et la voix tournent sur ton appareil. Il faut les télécharger une fois ; ensuite, plus besoin d'Internet.</p>
      {active ? (
        <div className="progress-box">
          <p>{download.label}{download.unpacking ? " : installation…" : ""}</p>
          <progress max={download.total || 1} value={download.done} />
          <p className="hint">{megabytes(download.done)} sur {megabytes(download.total)}. Tu peux fermer cette fenêtre, le téléchargement continue.</p>
          <button onClick={() => api.cancelDownload()}>Annuler</button>
        </div>
      ) : (
        <>
          {both.map((c) => size(needed[c]) > 0 && (
            <Check key={c} label={WHAT[c]} checked={chosen.includes(c)} hint={megabytes(size(needed[c]))}
              onChange={(on) => setChosen(on ? [...chosen, c] : chosen.filter((x) => x !== c))} />
          ))}
          {download?.error && <p className="error" role="alert">{download.error} Ce qui est déjà reçu est gardé.</p>}
          <button className="primary" disabled={!wanted.length} onClick={start}>
            Télécharger{wanted.length > 0 && ` (${megabytes(wanted.reduce((n, m) => n + m.size, 0))})`}
          </button>
        </>
      )}
    </Dialog>
  );
}
