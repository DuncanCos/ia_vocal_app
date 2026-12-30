// Tous les réglages en une fenêtre, par sujet. Tout s'applique immédiatement.
import { useEffect, useState } from "react";
import { api, type Devices, type Download, type ModelInfo, type Settings, type Snapshot } from "./api";
import { Check, Dialog, Field, Group, KeyPicker, Select, Slider } from "./controls";
import { megabytes, toDownload } from "./dialogs";
import { Icon } from "./icons";
import { LANG_OPTIONS, LANGS, type Lang } from "./langs";

export type Tab = "voix" | "soustitres" | "qualite" | "stockage" | "application";
const NAMES: Record<Tab, string> = {
  voix: "Ma voix", soustitres: "Sous-titres", qualite: "Qualité", stockage: "Stockage", application: "Application",
};

interface Props {
  tab: Tab;
  setTab: (tab: Tab) => void;
  onClose: () => void;
  data: Snapshot;
  s: Settings;
  set: (patch: Partial<Settings>) => void;
  devices: Devices | null;
  reloadDevices?: () => void;
  download: Download | null;
  running: boolean;
  phone?: boolean;
  fail: (e: unknown) => void;
}

const percent = (v: number) => `${Math.round(v * 100)} %`;
const seconds = (v: number) => `${(v / 1000).toFixed(2).replace(".", ",").replace(/0$/, "")} s`;

export function SettingsDialog(p: Props) {
  const tabs: Tab[] = p.phone ? ["voix", "qualite", "stockage"] : ["voix", "soustitres", "qualite", "stockage", "application"];
  const Body = { voix: MyVoice, soustitres: Subtitles, qualite: Quality, stockage: Storage, application: Application }[p.tab];
  return (
    <Dialog title="Réglages" onClose={p.onClose} tabs={
      <nav className="tabs" aria-label="Rubriques">
        {tabs.map((t) => <button key={t} aria-current={t === p.tab ? "page" : undefined} onClick={() => p.setTab(t)}>{p.phone && t === "qualite" ? "Micro" : NAMES[t]}</button>)}
      </nav>
    }>
      <Body key={p.tab} {...p} />
    </Dialog>
  );
}

/** « Heart (femme, États-Unis) » → ["Heart", "Femme, États-Unis"]. */
const split = (label: string) => {
  const [, name, kind] = label.match(/^(.*?) \((.*)\)$/) ?? ["", label, "Autres"];
  return [name, kind[0].toUpperCase() + kind.slice(1)];
};

function MyVoice({ s, set, data, devices, reloadDevices, running, phone, fail }: Props) {
  const [playing, setPlaying] = useState(false);
  const list = data.voices[s.lang];
  const id = s[`voice_${s.lang}`];
  const model = data.models.find((m) => m.key === list.find((v) => v.id === id)?.model);
  const kinds = [...new Set(list.map((v) => split(v.label)[1]))];
  const ready = (key: string) => data.models.find((m) => m.key === key)?.installed ?? true;
  const listen = async () => {
    setPlaying(true);
    await api.previewVoice(id).catch(fail);
    setPlaying(false);
  };
  const outputs = [{ value: "", label: "Micro virtuel (Discord, jeux, appels)" }, ...(devices?.outputs ?? []).map((d) => ({ value: d.id, label: d.name }))];
  if (s.output_device && devices && !outputs.some((o) => o.value === s.output_device)) outputs.push({ value: s.output_device, label: "Débranché" });
  return (
    <>
      <Group title="La voix qu'on entend">
        <Field label="Je parle français, on m'entend en">
          <Select value={s.lang} onChange={(lang) => set({ lang: lang as Lang })} options={LANG_OPTIONS} />
        </Field>
        <Field label="Voix" hint={model && !model.installed && running ? "En attendant le téléchargement, la voix précédente continue." : split(list.find((v) => v.id === id)?.label ?? "")[1]}>
          <div className="row">
            <select value={id} aria-label="Voix" onChange={(e) => set({ [`voice_${s.lang}`]: e.target.value })}>
              {kinds.map((kind) => (
                <optgroup key={kind} label={kind}>
                  {list.filter((v) => split(v.label)[1] === kind).map((v) => (
                    <option key={v.id} value={v.id}>{split(v.label)[0]}{ready(v.model) ? "" : " (à télécharger)"}</option>
                  ))}
                </optgroup>
              ))}
            </select>
            {model && !model.installed
              ? <button onClick={() => api.download([model.key], []).catch(fail)}><Icon name="download" size={18} />{megabytes(model.size)}</button>
              : <button onClick={listen} disabled={playing}><Icon name="sound" size={18} />{playing ? "Écoute…" : "Écouter"}</button>}
          </div>
        </Field>
        <Field label="Vitesse">
          <Slider value={s.speed} min={0.6} max={1.6} step={0.05} onChange={(speed) => set({ speed })}
            format={(v) => (v === 1 ? "Normale" : `${v.toFixed(2).replace(".", ",")}×`)} />
        </Field>
      </Group>
      {!phone && (
        <Group title="Quand traduire">
          <div className="segmented" role="radiogroup" aria-label="Déclenchement">
            <button role="radio" aria-checked={!s.ptt} onClick={() => set({ ptt: false })}>Dès que je parle</button>
            <button role="radio" aria-checked={s.ptt} onClick={() => set({ ptt: true })}>En tenant une touche</button>
          </div>
          {s.ptt && (
            <Field label="Touche" hint={devices?.keys_readable === false && (
              <>Ton compte n'a pas le droit de lire le clavier : la touche ne marchera pas, seul le bouton « Maintenir pour parler » de
                l'accueil marche. Pour l'activer, lance <code>sudo usermod -aG input $USER</code>, puis rouvre ta session.</>
            )}><KeyPicker value={s.ptt_key} onChange={(ptt_key) => set({ ptt_key })} /></Field>
          )}
        </Group>
      )}
      {!phone && (
        <Group title="Où on m'entend">
          <Field label="Ma voix traduite sort dans" hint={!s.output_device && devices?.cable.ready && `Dans Discord, choisis le micro « ${devices.cable.mic} ».`}>
            <Select value={s.output_device} onChange={(output_device) => set({ output_device })} options={outputs} />
          </Field>
          <Check label="M'entendre aussi" checked={s.monitor} onChange={(monitor) => set({ monitor })}
            hint="Joue ma voix traduite dans mes haut-parleurs en plus. Pratique pour essayer." />
          {devices?.cable_at_login != null && (
            <Check label="Garder le micro virtuel prêt en permanence" checked={devices.cable_at_login}
              onChange={(on) => api.setCableAtLogin(on).catch(fail).finally(reloadDevices)}
              hint="Discord le trouve même s'il est lancé avant IA Vocal." />
          )}
        </Group>
      )}
    </>
  );
}

function Subtitles({ s, set, data }: Props) {
  const place = !s.overlay ? "non" : s.overlay_top ? "haut" : "bas";
  return (
    <>
      <Group title="Sous-titres flottants">
        <div className="segmented three" role="radiogroup" aria-label="Place des sous-titres">
          <button role="radio" aria-checked={place === "bas"} onClick={() => set({ overlay: true, overlay_top: false })}>En bas</button>
          <button role="radio" aria-checked={place === "haut"} onClick={() => set({ overlay: true, overlay_top: true })}>En haut</button>
          <button role="radio" aria-checked={place === "non"} onClick={() => set({ overlay: false })}>Masqués</button>
        </div>
        {s.overlay && (
          <>
            <Field label="Taille du texte" hint="Un exemple s'affiche à l'écran quand tu changes la taille ou la place.">
              <Slider value={s.overlay_size} min={70} max={180} step={10} format={(v) => (v === 100 ? "Normale" : `${v} %`)}
                onChange={(overlay_size) => set({ overlay_size })} />
            </Field>
            <Field label="Distance au bord de l'écran">
              <Slider value={s.overlay_margin} min={0} max={60} step={1} format={(v) => `${v} %`} onChange={(overlay_margin) => set({ overlay_margin })} />
            </Field>
          </>
        )}
      </Group>
      <Group title="Ce que j'écoute">
        <fieldset className="checks">
          <legend>Langues que j'entends</legend>
          {LANGS.map((l) => (
            <Check key={l.code} label={l.name} checked={s.listen_langs.includes(l.code)} hint={toDownload(data.models, [data.heard_models[l.code]])}
              onChange={(on) => set({ listen_langs: on ? [...s.listen_langs, l.code] : s.listen_langs.filter((x) => x !== l.code) })} />
          ))}
          <p className="hint">{s.listen_langs.length > 1 ? "La langue de chaque phrase est reconnue toute seule."
            : s.listen_langs.length === 1 ? "Tout ce que j'entends est pris pour cette langue."
            : "Aucune : j'écris ce que j'entends en français, sans traduire."}
            {toDownload(data.models, [data.heard_models.es]) && " L'espagnol, l'italien et le portugais partagent un seul fichier."}</p>
        </fieldset>
        <Check label="Une couleur par personne" checked={s.voices} onChange={(voices) => set({ voices })} hint="Reconnaît qui parle." />
        <Check label="Atténuer la musique de fond" checked={s.denoise} onChange={(denoise) => set({ denoise })}
          hint="Sans cela, une musique peut empêcher de voir la fin des phrases." />
      </Group>
    </>
  );
}

function Quality({ s, set, data, phone, fail }: Props) {
  const [name, setName] = useState("");
  const { preset, preset_models: needs } = data.view;
  const [presets, setPresets] = useState(data.presets);
  useEffect(() => setPresets(data.presets), [data.presets]);
  const save = (e: React.FormEvent) => {
    e.preventDefault();
    api.savePreset(name).then((list) => { setPresets(list); setName(""); }, fail);
  };
  const noise = (
    <Field label="Ignorer le bruit autour" hint="Plus haut : le micro se déclenche moins pour rien, mais peut rater une voix douce.">
      <Slider value={s.threshold} min={0.2} max={0.9} step={0.05} format={percent} onChange={(threshold) => set({ threshold })} />
    </Field>
  );
  const pause = (
    <Field label="Je traduis après un silence de" hint="Plus court : plus rapide, mais une hésitation coupe la phrase en deux.">
      <Slider value={s.silence_ms} min={80} max={1500} step={10} format={seconds} onChange={(silence_ms) => set({ silence_ms })} />
    </Field>
  );
  const theirs = (
    <Field label={phone ? "Pour la personne en face, après" : "Pour les autres, après un silence de"}>
      <Slider value={s.listen_silence_ms} min={200} max={1500} step={50} format={seconds} onChange={(listen_silence_ms) => set({ listen_silence_ms })} />
    </Field>
  );
  const ear = (
    <Field label={phone ? "Ce qu'on dit" : "Comprendre ce que je dis"} hint={data.models.find((m) => m.key === s.stt)?.about}>
      <Select value={s.stt} onChange={(v) => set({ stt: v as Settings["stt"] })}
        options={(phone ? ["cohere", "parakeet"] : ["cohere", "parakeet", "nemotron", "canary"]).map((key) => {
          const m = data.models.find((x) => x.key === key);
          return { value: key, label: `${m?.title ?? key}${m && !m.installed ? `, ${megabytes(m.size)} à télécharger` : ""}` };
        })} />
    </Field>
  );
  if (phone) {
    return (
      <>
        <Group title="Bouton pour parler">
          <div className="segmented" role="radiogroup" aria-label="Bouton pour parler">
            <button role="radio" aria-checked={!s.ptt} onClick={() => set({ ptt: false })}>Toucher</button>
            <button role="radio" aria-checked={s.ptt} onClick={() => set({ ptt: true })}>Maintenir</button>
          </div>
          <p className="hint">{s.ptt
            ? "J'écoute tant que tu appuies, et je traduis quand tu relâches. Pratique quand il y a du bruit. Pareil pour la personne en face."
            : "Un appui pour commencer, un autre pour arrêter. Je traduis à chaque silence."}</p>
        </Group>
        {!s.ptt && (
          <Group title="Le micro">
            {noise}
            {pause}
            {theirs}
            <Check label="Atténuer le bruit de fond" checked={s.denoise} onChange={(denoise) => set({ denoise })}
              hint="Pour la personne en face, dans un lieu bruyant. Demande 9 Mo de plus." />
          </Group>
        )}
        <Group title="Compréhension">{ear}</Group>
      </>
    );
  }
  return (
    <>
      <Group title="Rapide ou précis ?">
        <ul className="presets">
          {presets.map((p) => (
            <li key={p.name}>
              <button className={p.name === preset ? "preset on" : "preset"} aria-pressed={p.name === preset} onClick={() => api.applyPreset(p.name).catch(fail)}>
                <span>{p.name}</span>
                <span className="hint">{p.description || "Mes réglages enregistrés."}</span>
                {toDownload(data.models, needs[p.name] ?? []) && <span className="size">{toDownload(data.models, needs[p.name])}</span>}
              </button>
              {!p.builtin && (
                <button className="ghost" onClick={() => api.deletePreset(p.name).then(setPresets, fail)} aria-label={`Supprimer ${p.name}`}><Icon name="trash" size={18} /></button>
              )}
            </li>
          ))}
        </ul>
        {!preset && (
          <form className="row" onSubmit={save}>
            <input type="text" value={name} onChange={(e) => setName(e.target.value)} placeholder="Donner un nom à mes réglages" aria-label="Nom de mes réglages" />
            <button disabled={!name.trim()}>Enregistrer</button>
          </form>
        )}
      </Group>
      <details className="more">
        <summary>Régler moi-même</summary>
        <Group title="Mon micro">
          {!s.ptt && noise}
          {!s.ptt && pause}
          {theirs}
          <Check label="Rattraper le retard" checked={s.catch_up} onChange={(catch_up) => set({ catch_up })}
            hint="Accélère un peu la voix quand plusieurs phrases attendent." />
        </Group>
        <Group title="Moteurs">
          {ear}
          <Field label="Repérer quand je parle" hint={s.ptt && "Ne sert pas quand tu tiens une touche."}>
            <Select value={s.vad} onChange={(v) => set({ vad: v as Settings["vad"] })}
              options={[{ value: "silero", label: "Fiable" }, { value: "ten", label: "Plus réactif" }]} />
          </Field>
        </Group>
      </details>
    </>
  );
}

function ModelRow({ model: m, used, download, fail }: { model: ModelInfo; used: boolean; download: Download | null; fail: (e: unknown) => void }) {
  const [sure, setSure] = useState(false);
  const current = download?.active && download.key === m.key;
  let action;
  if (current) {
    action = <button onClick={() => api.cancelDownload()}>Annuler</button>;
  } else if (download?.active && download.queue.includes(m.key)) {
    action = <span className="hint">En attente</span>;
  } else if (!m.installed) {
    action = <button onClick={() => api.download([m.key], []).catch(fail)} aria-label={`Télécharger ${m.title}`}><Icon name="download" size={16} />{megabytes(m.size)}</button>;
  } else if (sure) {
    action = <button className="danger" autoFocus onBlur={() => setSure(false)} onClick={() => { setSure(false); api.removeModel(m.key).catch(fail); }}>Supprimer {megabytes(m.disk)} ?</button>;
  } else {
    action = <button className="ghost" onClick={() => setSure(true)} aria-label={`Supprimer ${m.title}`}><Icon name="trash" size={18} /></button>;
  }
  return (
    <li className={m.installed ? "model installed" : "model"}>
      <div>
        <p className="model-name">{m.title}{used && <span className="tag">{m.installed ? "Utilisé" : "Nécessaire"}</span>}</p>
        <p className="hint">{m.about}</p>
        <p className="license">{m.installed && `${megabytes(m.disk)}, `}modèle {m.label}, licence {m.license}</p>
        {current && <progress aria-label={`Téléchargement : ${m.title}`} max={download.total || 1} value={download.done} />}
      </div>
      {action}
    </li>
  );
}

function Storage({ data: { models, view, version }, download, phone, fail }: Props) {
  const installed = models.filter((m) => m.installed);
  const used = [...view.needed_mic, ...view.needed_listen];
  return (
    <>
      <p>
        IA Vocal occupe {megabytes(installed.reduce((n, m) => n + m.disk, 0))} avec ses voix et ses traductions.
        Ce que tu supprimes se retélécharge quand tu veux.
      </p>
      {[...new Set(models.map((m) => m.group))].map((group) => (
        <Group key={group} title={group}>
          <ul className="models">
            {models.filter((m) => m.group === group).map((m) => <ModelRow key={m.key} model={m} used={used.includes(m.key)} download={download} fail={fail} />)}
          </ul>
        </Group>
      ))}
      {phone && <p className="hint">IA Vocal {version}. Tout tourne sur ton téléphone : rien n'est envoyé en ligne.</p>}
    </>
  );
}

function Application({ data: { platform, version }, fail }: Props) {
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => void api.autostart(null).then(setAuto, () => setAuto(null)), []);
  return (
    <Group title="Démarrage">
      {auto !== null && (
        <Check label={platform === "windows" ? "Démarrer avec Windows" : "Démarrer avec la session"} checked={auto}
          onChange={(on) => api.autostart(on).then(setAuto, fail)} hint="IA Vocal attend dans la zone de notification, sans rien écouter." />
      )}
      <p className="hint">IA Vocal {version}. Tout tourne sur cet appareil : rien n'est envoyé en ligne.</p>
    </Group>
  );
}
