import { useCallback, useEffect, useRef, useState } from "react";
import { api, on, type AudibleApp, type Devices, type Download, type Entry, type Phase, type Scope, type Settings, type Snapshot } from "./api";
import { Failure, FailureNote, Select } from "./controls";
import { DownloadDialog, ListenDialog, ModelsDialog, SettingsDialog, VoiceDialog, megabytes, missingSize } from "./dialogs";
import { Icon, type IconName } from "./icons";
import { keyLabel } from "./keys";
import { Feed } from "./lines";
import Orb, { type OrbState } from "./Orb";

type Panel = "voix" | "ecoute" | "modeles" | "reglages";
const NAV: [Panel, IconName, string][] = [
  ["voix", "mic", "Ma voix"], ["ecoute", "headphones", "Écoute"], ["modeles", "cube", "Modèles"], ["reglages", "sliders", "Réglages"],
];
const KEPT = 300;

const average = (v: number[]) => Math.round(v.reduce((a, b) => a + b, 0) / v.length);

function status(phase: Phase, speaking: boolean, s: Settings): string {
  switch (phase.kind) {
    case "busy": return phase.text;
    case "error": return phase.text;
    case "running":
      if (speaking) return "Je t'écoute…";
      return s.ptt ? `Maintiens ${keyLabel(s.ptt_key)} pour parler` : "Parle en français";
    default: return "Prêt à traduire";
  }
}

export default function App() {
  const [data, setData] = useState<Snapshot | null>(null);
  const [devices, setDevices] = useState<Devices | null>(null);
  const [apps, setApps] = useState<AudibleApp[]>([]);
  const [panel, setPanel] = useState<Panel | null>(new URLSearchParams(location.search).get("dialogue") as Panel | null);
  const [asked, setAsked] = useState<Scope[] | null>(null); // modèles à télécharger
  const [download, setDownload] = useState<Download | null>(null);
  const [speaking, setSpeaking] = useState({ mic: false, listen: false });
  const [error, setError] = useState<string | null>(null);
  const orb = useRef<OrbState>({ mic: false, micLevel: 0, listen: false, listenLevel: 0 });
  const meters = useRef<Record<Scope, HTMLElement | null>>({ mic: null, listen: null });

  const fail = useCallback((e: unknown) => setError(String(e)), []);
  const set = useCallback((patch: Partial<Settings>) => {
    // L'interface suit tout de suite ; le programme confirme par « settings ».
    setData((d) => d && { ...d, view: { ...d.view, settings: { ...d.view.settings, ...patch } } });
    api.update(patch).catch(fail);
  }, [fail]);
  const loadDevices = useCallback(() => void api.devices().then(setDevices, fail), [fail]);
  const loadApps = useCallback(() => void api.apps().then(setApps, fail), [fail]);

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
    loadDevices();
    loadApps();
    // Un casque branché, un jeu lancé : on relit en revenant sur la fenêtre.
    const reload = () => { loadDevices(); loadApps(); };
    window.addEventListener("focus", reload);
    return () => {
      off.forEach((f) => f());
      window.removeEventListener("focus", reload);
    };
  }, [fail, loadDevices, loadApps]);

  const micOn = data?.phases.mic.kind === "running";
  const listenOn = data?.phases.listen.kind === "running";
  useEffect(loadApps, [listenOn, loadApps]);
  useEffect(() => {
    Object.assign(orb.current, { mic: micOn, listen: listenOn, micLevel: 0, listenLevel: 0 });
    const meter = (scope: Scope, level: number) =>
      meters.current[scope]?.style.setProperty("--level", String(Math.min(1, level * 4)));
    if (!micOn && !listenOn) {
      setSpeaking({ mic: false, listen: false });
      meter("mic", 0);
      meter("listen", 0);
      return;
    }
    const timer = setInterval(async () => {
      if (document.hidden) return;
      const [mic, micSpeaks, listen, listenSpeaks] = await api.levels();
      orb.current.micLevel = mic;
      orb.current.listenLevel = listen;
      meter("mic", mic);
      meter("listen", listen);
      setSpeaking((s) => (s.mic === micSpeaks && s.listen === listenSpeaks ? s : { mic: micSpeaks, listen: listenSpeaks }));
    }, 50);
    return () => clearInterval(timer);
  }, [micOn, listenOn]);

  if (!data) return error ? <p className="error page">{error}</p> : null;
  const { view: { settings: s, preset, preset_models: presetModels }, phases, lines, platform } = data;
  const needed = { mic: data.view.needed_mic, listen: data.view.needed_listen };
  const latency = (scope: Scope) => lines.filter((l) => l.scope === scope).slice(-20).map((l) => l.line.latency_ms);
  const cable = devices?.cable;

  const target = (a: { exe: string; pid: number }) => JSON.stringify([a.exe, a.pid]);
  const heard = apps.find((a) => a.exe.toLowerCase() === s.listen_target.toLowerCase());
  const targets = [{ value: target({ exe: "", pid: 0 }), label: "Tout le PC, sauf IA Vocal" }, ...apps.map((a) => ({ value: target(a), label: a.label }))];
  const chosen = s.listen_target ? target(heard ?? { exe: s.listen_target, pid: 0 }) : targets[0].value;
  if (s.listen_target && !heard) targets.push({ value: chosen, label: `${s.listen_target} (${platform === "windows" ? "fermé" : "silencieux"})` });

  const device = (list: { id: string; name: string }[] | undefined, value: string, auto: string) => {
    const options = [{ value: "", label: auto }, ...(list ?? []).map((d) => ({ value: d.id, label: d.name }))];
    if (value && list && !options.some((o) => o.value === value)) options.push({ value, label: "Débranché" });
    return options;
  };

  const round = (scope: Scope, icon: IconName, off: string) => {
    const phase = phases[scope];
    const running = phase.kind === "running";
    return (
      <button className={`round ${scope}`} aria-pressed={running} disabled={phase.kind === "busy"} onClick={() => api.toggle(scope)}>
        <Icon name={icon} size={28} />
        {running ? "Arrêter" : off}
      </button>
    );
  };
  const talk = (onoff: boolean) => () => void api.talk(onoff);

  return (
    <Failure value={{ text: error, clear: () => setError(null) }}>
    <div className="home">
      <main>
        <nav>
          {NAV.map(([id, icon, label]) => (
            <button key={id} className="nav" onClick={() => setPanel(id)}><Icon name={icon} />{label}</button>
          ))}
        </nav>

        <div className="devices">
          <label className="device">
            <span>Mon micro</span>
            <Select value={s.input_device} onChange={(input_device) => set({ input_device })}
              options={device(devices?.inputs, s.input_device, "Micro par défaut")} />
            <span className="meter mic" ref={(el) => { meters.current.mic = el; }} />
          </label>
          <label className="device">
            <span>Sortie de la voix traduite</span>
            <Select value={s.output_device} onChange={(output_device) => set({ output_device })}
              options={device(devices?.outputs, s.output_device, "Micro virtuel (Discord, jeux…)")} />
            {cable && !s.output_device && cable.ready && <span className="hint">Dans Discord, choisis le micro « {cable.mic} ».</span>}
          </label>
        </div>
        {cable && !cable.ready && !s.output_device && (
          <p className="notice">
            {platform === "windows"
              ? <>Pour que Discord et les jeux t'entendent, installe VB-CABLE (gratuit), puis redémarre le PC. <button onClick={() => api.openPage("vbcable").catch(fail)}>Page de VB-CABLE</button></>
              : "Micro virtuel impossible à créer : vérifie que PipeWire tourne."}
          </p>
        )}

        <Orb state={orb} />

        <div className="status">
          <p className={`state ${phases.mic.kind}`} role="status">{status(phases.mic, speaking.mic, s)}</p>
          <p className="hint">
            Français vers {s.lang === "en" ? "anglais" : "russe"} · {preset ?? "réglages personnalisés"}
            {latency("mic").length > 0 && ` · ${average(latency("mic"))} ms en moyenne`}
          </p>
          {micOn && phases.mic.text.startsWith("touche illisible") && (
            <p className="hint">La touche ne peut pas être lue ici : utilise le bouton ci-dessous{platform === "linux" && ", ou ajoute ton compte au groupe « input »"}.</p>
          )}
          {micOn && !download?.active && !asked && missingSize(data.models, needed.mic) > 0 && (
            <button onClick={() => setAsked(["mic"])}>Il manque {megabytes(missingSize(data.models, needed.mic))} : les anciens réglages continuent</button>
          )}
          {download?.active && !asked && panel !== "modeles" && (
            <button onClick={() => setAsked([])}>Téléchargement : {megabytes(download.done)} sur {megabytes(download.total)}</button>
          )}
        </div>
        {s.ptt && micOn && (
          <button className="talk" onPointerDown={talk(true)} onPointerUp={talk(false)} onPointerLeave={talk(false)} onPointerCancel={talk(false)}>
            Maintenir pour parler
          </button>
        )}
        <div className="actions">{round("listen", "headphones", "Écouter")}{round("mic", "mic", "Traduire")}</div>
      </main>

      <aside>
        <Feed entries={lines} settings={s} />
        <div className="listening">
          <p className={`state ${phases.listen.kind}`} role="status">
            {phases.listen.kind === "running" ? (speaking.listen ? "Quelqu'un parle…" : "J'écoute") : phases.listen.text || "Application à écouter"}
            {latency("listen").length > 0 && listenOn && <span className="hint"> · {average(latency("listen"))} ms</span>}
          </p>
          <div className="row">
            <Select value={chosen} options={targets} label="Application à écouter" onChange={(v) => {
              const [exe, pid] = JSON.parse(v) as [string, number];
              setData((d) => d && { ...d, view: { ...d.view, settings: { ...d.view.settings, listen_target: exe } } });
              api.chooseApp(exe, pid).catch(fail);
            }} />
            <button className="ghost" onClick={loadApps} aria-label="Actualiser la liste des applications" title="Actualiser"><Icon name="refresh" size={18} /></button>
          </div>
          <span className="meter listen" ref={(el) => { meters.current.listen = el; }} />
        </div>
      </aside>

      {!panel && !asked && <div className="toast"><FailureNote /></div>}
      {panel === "voix" && <VoiceDialog s={s} set={set} onClose={() => setPanel(null)} voices={data.voices} models={data.models}
        devices={devices} running={micOn} />}
      {panel === "ecoute" && <ListenDialog s={s} set={set} onClose={() => setPanel(null)} />}
      {panel === "modeles" && <ModelsDialog s={s} set={set} onClose={() => setPanel(null)} models={data.models}
        used={[...needed.mic, ...needed.listen]} download={download} fail={fail} />}
      {panel === "reglages" && (
        <SettingsDialog s={s} set={set} onClose={() => setPanel(null)} presets={data.presets} preset={preset}
          models={data.models} presetModels={presetModels} setPresets={(presets) => setData((d) => d && { ...d, presets })} devices={devices} reloadDevices={loadDevices}
          platform={platform} version={data.version} fail={fail} />
      )}
      {asked && (
        <DownloadDialog key={asked.join()} scopes={asked} needed={needed} models={data.models} download={download}
          presets={data.presets} preset={preset} presetModels={presetModels} phases={phases} onClose={() => setAsked(null)} fail={fail} />
      )}
    </div>
    </Failure>
  );
}
