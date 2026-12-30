// Téléphone : posé à plat entre deux personnes. Ma moitié est en bas ; celle de
// la personne en face est en haut, retournée vers elle et dans sa langue.
import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { api, type Entry, type Lang, type Phase, type Scope, type Settings } from "./api";
import { Failure, FailureNote, Select } from "./controls";
import { DownloadDialog, ModelsDialog, VoiceDialog, megabytes } from "./dialogs";
import { Icon } from "./icons";
import { useProgram } from "./program";
import Wave, { type Voices } from "./Wave";

const WORDS = {
  fr: { talk: "Parler français", on: "Je t'écoute", wait: "Chargement", empty: "Touche le bouton et parle. Ce qu'on te répond s'affiche ici." },
  en: { talk: "Speak English", on: "Listening", wait: "Loading", empty: "Tap the button and speak. The translation appears here." },
  ru: { talk: "Говорить по-русски", on: "Слушаю", wait: "Загрузка", empty: "Нажмите кнопку и говорите. Перевод появится здесь." },
};

let allowed = false;
/** Demande le micro à Android la première fois. */
async function microphone() {
  if (allowed || !isTauri()) return;
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    stream.getTracks().forEach((t) => t.stop());
    allowed = true;
  } catch {
    throw "IA Vocal a besoin du micro. Autorise-le dans les paramètres d'Android : Applications, IA Vocal, Autorisations.";
  }
}

/** Une moitié de l'écran, pour la personne qui parle `lang`. */
function Side({ lang, scope, phase, lines, onTalk }:
  { lang: "fr" | Lang; scope: Scope; phase: Phase; lines: Entry[]; onTalk: () => void }) {
  const words = WORDS[lang];
  const list = useRef<HTMLOListElement>(null);
  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [lines]);
  const running = phase.kind === "running";
  const mine = (e: Entry) => e.scope === scope;
  return (
    <section className={`side ${lang === "fr" ? "me" : "them"}${running ? " on" : ""}`} lang={lang}>
      <ol ref={list} aria-live="polite">
        {lines.length === 0 && <li className="empty">{words.empty}</li>}
        {lines.map((e, i) => <li key={i} className={mine(e) ? "own" : "heard"}>{mine(e) ? e.line.src : e.line.dst}</li>)}
      </ol>
      <button className="go" aria-pressed={running} disabled={phase.kind === "busy"} onClick={onTalk}>
        <Icon name="mic" size={26} />
        {phase.kind === "busy" ? words.wait : running ? words.on : words.talk}
      </button>
    </section>
  );
}

export default function Face() {
  const { data, asked, setAsked, download, error, clear, fail, set } = useProgram();
  const [panel, setPanel] = useState<"voix" | "modeles" | null>(null);
  const levels = useRef<Voices>({ micLevel: 0, listenLevel: 0 });
  const phases = data?.phases;
  const active: Scope | null = phases?.mic.kind === "running" ? "mic" : phases?.listen.kind === "running" ? "listen" : null;

  // Niveau du micro : l'onde entre les deux moitiés.
  useEffect(() => {
    if (!active) return;
    const timer = setInterval(async () => {
      if (document.hidden) return;
      const [micLevel, , listenLevel] = await api.levels();
      levels.current = { micLevel, listenLevel };
    }, 50);
    return () => {
      clearInterval(timer);
      levels.current = { micLevel: 0, listenLevel: 0 };
    };
  }, [active]);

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
    <Failure value={{ text: error, clear }}>
      <div className="face">
        <Side lang={s.lang} scope="listen" phase={phases.listen} lines={data.lines} onTalk={talk("listen")} />
        <div className="seam">
          <Wave state={levels} running={active !== null} first="them" />
          <div className="middle">
            <span className="langs">
              Français<Icon name="swap" size={18} />{s.lang === "en" ? "English" : "Русский"}
              <Select value={s.lang} label="Langue de la personne en face" onChange={(lang) => change({ lang: lang as Lang })}
                options={[{ value: "en", label: "Français et anglais" }, { value: "ru", label: "Français et russe" }]} />
            </span>
            <button onClick={() => setPanel("voix")} aria-label="Voix et réglages"><Icon name="sliders" size={20} /></button>
            <button onClick={() => setPanel("modeles")} aria-label="Modèles"><Icon name="cube" size={20} /></button>
          </div>
        </div>
        <Side lang="fr" scope="mic" phase={phases.mic} lines={data.lines} onTalk={talk("mic")} />

        {broken && !panel && !asked && <p className="face-note error" role="alert">{broken.text}</p>}
        {download?.active && !asked && !panel && (
          <button className="face-note" onClick={() => setAsked([])}>Téléchargement : {megabytes(download.done)} sur {megabytes(download.total)}</button>
        )}
        {!panel && !asked && <div className="toast"><FailureNote /></div>}
        {panel === "voix" && <VoiceDialog s={s} set={change} onClose={() => setPanel(null)} voices={data.voices} models={data.models}
          devices={null} running={phases.mic.kind === "running"} phone />}
        {panel === "modeles" && <ModelsDialog s={s} set={change} onClose={() => setPanel(null)} models={data.models}
          used={[...needed.mic, ...needed.listen]} download={download} fail={fail} />}
        {asked && (
          <DownloadDialog key={asked.join()} scopes={asked} needed={needed} models={data.models} download={download}
            presets={[]} preset={null} presetModels={{}} phases={phases} onClose={() => setAsked(null)} fail={fail} phone />
        )}
      </div>
    </Failure>
  );
}
