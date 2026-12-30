// Téléphone : posé à plat entre deux personnes. Ma moitié est en bas ; celle de
// la personne en face est en haut, retournée vers elle et dans sa langue.
import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { api, type Activity, type Entry, type Lang, type Phase, type Scope, type Settings } from "./api";
import { Failure, FailureNote, Select } from "./controls";
import { DownloadDialog, megabytes } from "./dialogs";
import { Icon, type IconName } from "./icons";
import { useActivity, useProgram } from "./program";
import { SettingsDialog, type Tab } from "./settings";
import Wave from "./Wave";

const WORDS = {
  fr: { talk: "Parler français", on: "Je t'écoute", work: "Je traduis…", say: "Je parle", wait: "Un instant…", empty: "Touche le bouton et parle. Ce qu'on te répond s'affiche ici." },
  en: { talk: "Speak English", on: "Listening", work: "Translating…", say: "Speaking", wait: "One moment…", empty: "Tap the button and speak. The translation appears here." },
  ru: { talk: "Говорить по-русски", on: "Слушаю", work: "Перевожу…", say: "Говорю", wait: "Минутку…", empty: "Нажмите кнопку и говорите. Перевод появится здесь." },
};
const DENIED = "IA Vocal a besoin du micro pour t'entendre. Autorise-le dans Autorisations, puis Micro.";

let allowed = false;
/** Demande le micro à Android la première fois. */
async function microphone() {
  if (allowed || !isTauri()) return;
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    stream.getTracks().forEach((t) => t.stop());
    allowed = true;
  } catch {
    throw DENIED;
  }
}

/** Une moitié de l'écran, pour la personne qui parle `lang`. */
function Side({ lang, scope, phase, now, lines, onTalk }:
  { lang: "fr" | Lang; scope: Scope; phase: Phase; now: Activity; lines: Entry[]; onTalk: () => void }) {
  const words = WORDS[lang];
  const list = useRef<HTMLOListElement>(null);
  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [lines]);
  const running = phase.kind === "running";
  // Le micro est coupé pendant « je parle » : ne pas laisser croire qu'on écoute.
  const step = phase.kind === "busy" ? "wait" : !running ? "talk" : now.saying ? "say" : now.working && !now.speaking ? "work" : "on";
  const icon: IconName = step === "say" ? "sound" : "mic";
  const mine = (e: Entry) => e.scope === scope;
  return (
    <section className={`side ${lang === "fr" ? "me" : "them"}${running ? " on" : ""}`} lang={lang}>
      <ol ref={list} aria-live="polite">
        {lines.length === 0 && <li className="empty">{words.empty}</li>}
        {lines.map((e, i) => <li key={i} className={mine(e) ? "own" : "heard"}>{mine(e) ? e.line.src : e.line.dst}</li>)}
      </ol>
      <button className="go" data-step={step} aria-pressed={running} disabled={step === "wait"} onClick={onTalk}>
        <Icon name={icon} size={26} />
        {words[step]}
      </button>
      <p className="sr" role="status">{running ? words[step] : ""}</p>
    </section>
  );
}

export default function Face() {
  const { data, asked, setAsked, download, error, clear, fail, set } = useProgram();
  const [tab, setTab] = useState<Tab | null>(new URLSearchParams(location.search).get("reglages") as Tab | null);
  const phases = data?.phases;
  const active: Scope | null = phases?.mic.kind === "running" ? "mic" : phases?.listen.kind === "running" ? "listen" : null;

  const { levels, mic: me, listen: other } = useActivity(active !== null);

  // Android coupe le micro d'une application cachée : autant s'arrêter.
  useEffect(() => {
    if (!active) return;
    const hide = () => document.hidden && void api.toggle(active);
    document.addEventListener("visibilitychange", hide);
    return () => document.removeEventListener("visibilitychange", hide);
  }, [active]);

  if (!data || !phases) return error ? <p className="error page me">{error}</p> : null;
  const s = data.view.settings;
  const needed = { mic: data.view.needed_mic, listen: data.view.needed_listen };
  const talk = (scope: Scope) => () => void microphone().then(() => api.toggle(scope)).catch(fail);
  // La personne en face parle la langue dans laquelle on me traduit.
  const change = (patch: Partial<Settings>) => set(patch.lang ? { ...patch, listen_lang: patch.lang } : patch);
  const broken = [phases.mic, phases.listen].find((p) => p.kind === "error");

  return (
    <Failure value={{ text: error, clear, action: error === DENIED ? { label: "Ouvrir les réglages", run: () => void api.openAppSettings() } : undefined }}>
      <div className="face">
        <Side lang={s.lang} scope="listen" phase={phases.listen} now={other} lines={data.lines} onTalk={talk("listen")} />
        <div className="seam">
          <Wave state={levels} running={active !== null} first="them" />
          <div className="middle">
            <span className="langs">
              Français<Icon name="swap" size={18} />{s.lang === "en" ? "English" : "Русский"}
              <Select value={s.lang} label="Langue de la personne en face" onChange={(lang) => change({ lang: lang as Lang })}
                options={[{ value: "en", label: "Français et anglais" }, { value: "ru", label: "Français et russe" }]} />
            </span>
            <button onClick={() => setTab("voix")} aria-label="Réglages"><Icon name="sliders" size={22} /></button>
          </div>
        </div>
        <Side lang="fr" scope="mic" phase={phases.mic} now={me} lines={data.lines} onTalk={talk("mic")} />

        {broken && !tab && !asked && <p className="face-note error" role="alert">{broken.text}</p>}
        {download?.active && !asked && !tab && (
          <button className="face-note" onClick={() => setAsked([])}>Téléchargement : {megabytes(download.done)} sur {megabytes(download.total)}</button>
        )}
        {!tab && !asked && <div className="toast"><FailureNote /></div>}
        {tab && (
          <SettingsDialog tab={tab} setTab={setTab} onClose={() => setTab(null)} data={data} s={s} set={change} devices={null}
            download={download} running={phases.mic.kind === "running"} fail={fail} phone />
        )}
        {asked && (
          <DownloadDialog key={asked.join()} scopes={asked} needed={needed} models={data.models} download={download}
            presets={[]} preset={null} presetModels={{}} phases={phases} onClose={() => setAsked(null)} fail={fail} phone />
        )}
      </div>
    </Failure>
  );
}
