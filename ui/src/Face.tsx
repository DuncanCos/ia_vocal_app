// Téléphone : posé à plat entre deux personnes. Ma moitié est en bas ; celle de
// la personne en face est en haut, retournée vers elle et dans sa langue.
import { useEffect, useRef, useState, type PointerEvent } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { api, type Activity, type Entry, type Lang, type Phase, type Scope, type Settings } from "./api";
import { Failure, FailureNote, Select } from "./controls";
import { DownloadDialog, megabytes } from "./dialogs";
import { Icon, type IconName } from "./icons";
import { useActivity, useProgram } from "./program";
import { SettingsDialog, type Tab } from "./settings";
import Wave from "./Wave";

const WORDS = {
  fr: { talk: "Parler français", on: "Je t'écoute", work: "Je traduis…", say: "Je parle", wait: "Un instant…", empty: "Touche le bouton et parle. Ce qu'on te répond s'affiche ici.",
    hold: "Maintiens et parle français", held: "Maintiens le bouton, parle, puis relâche. Ce qu'on te répond s'affiche ici." },
  en: { talk: "Speak English", on: "Listening", work: "Translating…", say: "Speaking", wait: "One moment…", empty: "Tap the button and speak. The translation appears here.",
    hold: "Hold to speak English", held: "Hold the button, speak, then let go. The translation appears here." },
  ru: { talk: "Говорить по-русски", on: "Слушаю", work: "Перевожу…", say: "Говорю", wait: "Минутку…", empty: "Нажмите кнопку и говорите. Перевод появится здесь.",
    hold: "Удерживайте и говорите", held: "Удерживайте кнопку, говорите, затем отпустите. Перевод появится здесь." },
};
const DENIED = "IA Vocal a besoin du micro pour t'entendre. Autorise-le dans Autorisations, puis Micro.";

/** Bouton à maintenir : micro refermé après ce temps sans parler. */
const REST_MS = 15_000;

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
function Side({ lang, scope, phase, now, lines, hold, held, blocked, onTalk, onHold }: {
  lang: "fr" | Lang; scope: Scope; phase: Phase; now: Activity; lines: Entry[];
  /** Bouton à maintenir plutôt qu'à toucher ; `held` : le doigt est dessus ; `blocked` : l'autre phrase se traduit. */
  hold: boolean; held: boolean; blocked: boolean;
  onTalk: () => void; onHold: (finger: number) => void;
}) {
  const words = WORDS[lang];
  const list = useRef<HTMLOListElement>(null);
  useEffect(() => {
    if (list.current) list.current.scrollTop = list.current.scrollHeight;
  }, [lines]);
  const running = phase.kind === "running";
  // Le micro est coupé pendant « je parle » : ne pas laisser croire qu'on écoute.
  const open = !hold || held || now.speaking;
  const step = phase.kind === "busy" || blocked || (held && !running) ? "wait" : !running ? "talk" : now.saying ? "say"
    : now.working && !now.speaking && !held ? "work" : open ? "on" : "talk";
  const active = hold ? running && step !== "talk" : running;
  const icon: IconName = step === "say" ? "sound" : "mic";
  const mine = (e: Entry) => e.scope === scope;
  return (
    <section className={`side ${lang === "fr" ? "me" : "them"}${active ? " on" : ""}`} lang={lang}>
      <ol ref={list} aria-live="polite">
        {lines.length === 0 && <li className="empty">{hold ? words.held : words.empty}</li>}
        {lines.map((e, i) => <li key={i} className={mine(e) ? "own" : "heard"}>{mine(e) ? e.line.src : e.line.dst}</li>)}
      </ol>
      <button className={hold ? "go hold" : "go"} data-step={step} aria-pressed={active}
        // Désactivé, un bouton ne dit plus quand le doigt se lève.
        disabled={!hold && step === "wait"} aria-disabled={step === "wait"}
        {...(hold ? { onPointerDown: (e: PointerEvent) => onHold(e.pointerId), onContextMenu: (e) => e.preventDefault() } : { onClick: onTalk })}>
        <Icon name={icon} size={26} />
        {hold && step === "talk" ? words.hold : words[step]}
      </button>
      <p className="sr" role="status">{active ? words[step] : ""}</p>
    </section>
  );
}

export default function Face() {
  const { data, asked, setAsked, download, error, clear, fail, set } = useProgram();
  const [tab, setTab] = useState<Tab | null>(new URLSearchParams(location.search).get("reglages") as Tab | null);
  const phases = data?.phases;
  const active: Scope | null = phases?.mic.kind === "running" ? "mic" : phases?.listen.kind === "running" ? "listen" : null;

  const { levels, mic: me, listen: other } = useActivity(active !== null);

  // Bouton à maintenir. Le côté reste ouvert un moment après : la phrase finit
  // d'être traduite et dite, et l'appui suivant est immédiat.
  const hold = data?.view.settings.ptt ?? false;
  const ready = data?.models.filter((m) => m.installed).map((m) => m.key).join();
  useEffect(() => {
    if (hold && ready) void api.warm();
  }, [hold, ready, data?.view.settings.lang]);
  const [held, setHeld] = useState<Scope | null>(null);
  const finger = useRef<number | null>(null); // celui qui a appuyé : l'autre personne touche aussi l'écran
  const orders = useRef(Promise.resolve()); // « parle » et « fini » arrivent dans l'ordre
  const order = (f: () => Promise<unknown>) => void (orders.current = orders.current.then(f).then(() => {}, fail));
  const release = () => {
    if (finger.current === null) return;
    finger.current = null;
    setHeld(null);
    order(() => api.talk(false));
  };
  const press = (scope: Scope, id: number) => {
    const now = scope === "mic" ? me : other, waiting = scope === "mic" ? other : me;
    if (finger.current !== null || !phases || phases[scope].kind === "busy" || waiting.working) return;
    finger.current = id;
    setHeld(scope);
    order(async () => {
      try {
        await microphone();
      } catch (e) {
        release();
        throw e;
      }
      if (finger.current === id) await api.talk(true);
      // Pendant qu'une traduction est dite, le micro est muet : la couper.
      if (phases[scope].kind !== "running" || now.saying) await api.start(scope);
    });
  };
  const letGo = useRef(release);
  letGo.current = release;
  useEffect(() => {
    if (!held) return;
    const up = (e: Event) => (!(e instanceof window.PointerEvent) || e.pointerId === finger.current) && letGo.current();
    const events = ["pointerup", "pointercancel", "blur"];
    events.forEach((e) => window.addEventListener(e, up));
    return () => events.forEach((e) => window.removeEventListener(e, up));
  }, [held]);
  const resting = hold && active !== null && held === null && ![me, other].some((a) => a.speaking || a.working || a.saying);
  useEffect(() => {
    if (!resting || !active) return;
    const timer = setTimeout(() => void api.toggle(active), REST_MS);
    return () => clearTimeout(timer);
  }, [resting, active]);

  // Android coupe le micro d'une application cachée : autant s'arrêter.
  useEffect(() => {
    if (!active) return;
    const hide = () => {
      if (!document.hidden) return;
      letGo.current();
      void api.toggle(active);
    };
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
        <Side lang={s.lang} scope="listen" phase={phases.listen} now={other} lines={data.lines} onTalk={talk("listen")}
          hold={hold} held={held === "listen"} blocked={hold && me.working} onHold={(id) => press("listen", id)} />
        <div className="seam">
          <Wave state={levels} running={hold ? held !== null : active !== null} first="them" />
          <div className="middle">
            <span className="langs">
              Français<Icon name="swap" size={18} />{s.lang === "en" ? "English" : "Русский"}
              <Select value={s.lang} label="Langue de la personne en face" onChange={(lang) => change({ lang: lang as Lang })}
                options={[{ value: "en", label: "Français et anglais" }, { value: "ru", label: "Français et russe" }]} />
            </span>
            <button onClick={() => setTab("voix")} aria-label="Réglages"><Icon name="sliders" size={22} /></button>
          </div>
        </div>
        <Side lang="fr" scope="mic" phase={phases.mic} now={me} lines={data.lines} onTalk={talk("mic")}
          hold={hold} held={held === "mic"} blocked={hold && other.working} onHold={(id) => press("mic", id)} />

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
