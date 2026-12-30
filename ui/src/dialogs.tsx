import { useEffect, useState } from "react";
import { api, type Devices, type Download, type ModelInfo, type Phases, type Preset, type Scope, type Settings, type Snapshot } from "./api";
import { Check, Dialog, Field, Group, KeyPicker, Select, Slider } from "./controls";
import { Icon } from "./icons";

type Set = (patch: Partial<Settings>) => void;
interface Props {
  s: Settings;
  set: Set;
  onClose: () => void;
}

const percent = (v: number) => `${Math.round(v * 100)} %`;
const millis = (v: number) => `${v} ms`;
export const megabytes = (n: number) => (n >= 1e9 ? `${(n / 1e9).toFixed(1).replace(".", ",")} Go` : `${Math.max(1, Math.round(n / 1e6))} Mo`);

export function VoiceDialog({ s, set, onClose, voices, models, devices, running, phone }: Props & Pick<Snapshot, "voices" | "models"> & { devices: Devices | null; running: boolean; phone?: boolean }) {
  const list = voices[s.lang === "en" ? 0 : 1];
  const installed = (key: string) => models.find((m) => m.key === key)?.installed ?? true;
  const current = list.find((v) => v.id === (s.lang === "en" ? s.voice_en : s.voice_ru));
  const absent = current && toDownload(models, [current.model]);
  return (
    <Dialog title="Ma voix" onClose={onClose} tone={phone ? "them" : "me"}>
      <Group title="Voix traduite">
        <Field label="Je parle français, on entend">
          <Select value={s.lang} onChange={(lang) => set({ lang: lang as Settings["lang"] })}
            options={[{ value: "en", label: "de l'anglais" }, { value: "ru", label: "du russe" }]} />
        </Field>
        <Field label="Voix" hint={absent && `${absent}. ${running ? "En attendant, la voix précédente continue." : "L'application le proposera au démarrage."}`}>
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
        {!phone && <div className="segmented" role="radiogroup" aria-label="Déclenchement">
          <button role="radio" aria-checked={!s.ptt} onClick={() => set({ ptt: false })}>Dès que je parle</button>
          <button role="radio" aria-checked={s.ptt} onClick={() => set({ ptt: true })}>Touche maintenue</button>
        </div>}
        {s.ptt ? (
          <Field label="Touche" hint={devices?.keys_readable === false && (
            <>Ton compte n'a pas le droit de lire le clavier : la touche ne marchera pas, seul le bouton « Maintenir pour parler » de
              l'accueil marche. Pour l'activer, lance <code>sudo usermod -aG input $USER</code>, puis rouvre ta session.</>
          )}><KeyPicker value={s.ptt_key} onChange={(ptt_key) => set({ ptt_key })} /></Field>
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

export const missingSize = (models: ModelInfo[], keys: string[]) =>
  models.filter((m) => keys.includes(m.key) && !m.installed).reduce((n, m) => n + m.size, 0);

/** « 300 Mo à télécharger », ou rien si tout est là. */
const toDownload = (models: ModelInfo[], keys: string[]) => {
  const size = missingSize(models, keys);
  return size > 0 ? `${megabytes(size)} à télécharger` : "";
};

function ModelRow({ model: m, used, download, fail }:
  { model: ModelInfo; used: boolean; download: Download | null; fail: (e: unknown) => void }) {
  const [sure, setSure] = useState(false);
  const current = download?.active && download.key === m.key;
  const waiting = download?.active && download.queue.includes(m.key);
  let action;
  if (current) {
    action = <button onClick={() => api.cancelDownload()}>Annuler</button>;
  } else if (waiting) {
    action = <span className="hint">En attente</span>;
  } else if (!m.installed) {
    action = <button onClick={() => api.download([m.key], []).catch(fail)} aria-label={`Télécharger ${m.label}`}>{megabytes(m.size)} <Icon name="download" size={16} /></button>;
  } else if (sure) {
    action = <button className="danger" autoFocus onBlur={() => setSure(false)} onClick={() => { setSure(false); api.removeModel(m.key).catch(fail); }}>Supprimer {megabytes(m.disk)} ?</button>;
  } else {
    action = <button className="ghost" onClick={() => setSure(true)} aria-label={`Supprimer ${m.label}`}><Icon name="trash" size={18} /></button>;
  }
  return (
    <li className={m.installed ? "model installed" : "model"}>
      <div>
        <p className="model-name">{m.label}{used && <span className="tag">{m.installed ? "Utilisé" : "Nécessaire"}</span>}</p>
        <p className="hint">{m.about}</p>
        <p className="license">{m.installed && `${megabytes(m.disk)} · `}Licence : {m.license}</p>
        {current && <progress aria-label={`Téléchargement de ${m.label}`} max={download.total || 1} value={download.done} />}
      </div>
      {action}
    </li>
  );
}

export function ModelsDialog({ s, set, onClose, models, used, download, fail }: Props & Pick<Snapshot, "models"> & {
  used: string[]; download: Download | null; fail: (e: unknown) => void;
}) {
  const ready = (key: string) => {
    const size = toDownload(models, [key]);
    return size && ` · ${size}`;
  };
  const installed = models.filter((m) => m.installed);
  return (
    <Dialog title="Modèles" onClose={onClose}>
      <Group title="Pour ma voix">
        <Field label="Reconnaissance vocale" hint={models.find((m) => m.key === s.stt)?.about}>
          <Select value={s.stt} onChange={(v) => set({ stt: v as Settings["stt"] })}
            options={[
              { value: "parakeet", label: `Parakeet, précis${ready("parakeet")}` },
              { value: "nemotron", label: `Nemotron, rapide${ready("nemotron")}` },
              { value: "canary", label: `Canary, léger${ready("canary")}` },
            ]} />
        </Field>
        <Field label="Détection de parole" hint={s.ptt && "Servira quand tu repasseras de « Touche maintenue » à « Dès que je parle »."}>
          <Select value={s.vad} onChange={(v) => set({ vad: v as Settings["vad"] })}
            options={[{ value: "silero", label: "Silero" }, { value: "ten", label: "TEN, plus réactif" }]} />
        </Field>
        <p className="hint">La voix et la langue se choisissent dans « Ma voix ».</p>
      </Group>
      <Group title="Tous les modèles">
        <p className="hint">
          {installed.length} sur {models.length} installés, {megabytes(installed.reduce((n, m) => n + m.disk, 0))} sur le disque.
          Un modèle supprimé se retélécharge quand tu veux.
        </p>
        {[...new Set(models.map((m) => m.group))].map((group) => (
          <section key={group}>
            <h4>{group}</h4>
            <ul className="models">
              {models.filter((m) => m.group === group).map((m) => (
                <ModelRow key={m.key} model={m} used={used.includes(m.key)} download={download} fail={fail} />
              ))}
            </ul>
          </section>
        ))}
      </Group>
    </Dialog>
  );
}

export function SettingsDialog({ s, set, onClose, presets, preset, setPresets, models, presetModels, devices, reloadDevices, platform, version, fail }: Props & {
  models: ModelInfo[]; presetModels: Record<string, string[]>; presets: Preset[]; preset: string | null; setPresets: (p: Preset[]) => void; devices: Devices | null;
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
                {toDownload(models, presetModels[p.name] ?? []) && <span className="size">{toDownload(models, presetModels[p.name])}</span>}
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
const WHAT_PHONE: Record<Scope, string> = { mic: "Traduire ma voix", listen: "Traduire la personne en face" };

/** Premier lancement, ou réglage qui demande un modèle absent. */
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
    <Dialog title="Modèles à télécharger" onClose={onClose}>
      <p>La reconnaissance, la traduction et la voix tournent sur ton appareil. Il faut les télécharger une fois ; ensuite, plus besoin d'Internet.{phone && " Mieux vaut être en Wi-Fi."}</p>
      {covered ? (
        <div className="progress-box">
          <p>{download.label}{download.unpacking ? " : installation…" : ""}</p>
          <progress max={download.total || 1} value={download.done} />
          <p className="hint">{megabytes(download.done)} sur {megabytes(download.total)}. Tu peux fermer cette fenêtre, le téléchargement continue.</p>
          <button onClick={() => api.cancelDownload()}>Annuler</button>
        </div>
      ) : (
        <>
          {scopes.length > 1 && !phone && (
            <Field label="Préréglage" hint={presets.find((p) => p.name === preset)?.description ?? "Tu pourras en changer plus tard."}>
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
            Télécharger{wanted.length > 0 && ` (${megabytes(size(keys))})`}
          </button>
        </>
      )}
    </Dialog>
  );
}
