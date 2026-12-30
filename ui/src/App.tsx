import { useCallback, useEffect, useState } from "react";
import { api, type Activity, type AudibleApp, type Devices, type Phase, type Scope, type Settings } from "./api";
import { Failure, FailureNote, Select } from "./controls";
import { DownloadDialog, megabytes, missingSize } from "./dialogs";
import { Icon, type IconName } from "./icons";
import { keyLabel } from "./keys";
import { Said } from "./lines";
import { useActivity, useProgram } from "./program";
import { SettingsDialog, type Tab } from "./settings";
import Wave from "./Wave";


const average = (v: number[]) => Math.round(v.reduce((a, b) => a + b, 0) / v.length);

function status(phase: Phase, now: Activity, s: Settings): string {
  if (phase.kind !== "running") return phase.text || "Prêt";
  if (now.speaking) return "Je t'écoute…";
  if (now.saying) return s.lang === "en" ? "On t'entend en anglais" : "On t'entend en russe";
  if (now.working) return "Je traduis…";
  return s.ptt ? `Maintiens ${keyLabel(s.ptt_key)} pour parler` : "Parle en français";
}

export default function App() {
  const { data, setData, asked, setAsked, download, error, clear, fail, set } = useProgram();
  const [devices, setDevices] = useState<Devices | null>(null);
  const [apps, setApps] = useState<AudibleApp[]>([]);
  const [tab, setTab] = useState<Tab | null>(new URLSearchParams(location.search).get("reglages") as Tab | null);

  const loadDevices = useCallback(() => void api.devices().then(setDevices, fail), [fail]);
  const loadApps = useCallback(() => void api.apps().then(setApps, fail), [fail]);

  useEffect(() => {
    loadDevices();
    loadApps();
    // Un casque branché, un jeu lancé : on relit en revenant sur la fenêtre.
    const reload = () => { loadDevices(); loadApps(); };
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [loadDevices, loadApps]);

  const micOn = data?.phases.mic.kind === "running";
  const listenOn = data?.phases.listen.kind === "running";
  useEffect(loadApps, [listenOn, loadApps]);
  const { levels, mic: mine, listen: theirs } = useActivity(micOn || listenOn);

  if (!data) return error ? <p className="error page me">{error}</p> : null;
  const { view: { settings: s, preset, preset_models: presetModels }, phases, lines, platform } = data;
  const needed = { mic: data.view.needed_mic, listen: data.view.needed_listen };
  const delay = (scope: Scope) => {
    const last = lines.filter((l) => l.scope === scope).slice(-20).map((l) => l.line.latency_ms);
    return last.length > 0 ? `traduit en ${(average(last) / 1000).toFixed(1).replace(".", ",")} s` : "";
  };
  const cable = devices?.cable;

  const target = (a: { exe: string; pid: number }) => JSON.stringify([a.exe, a.pid]);
  const heard = apps.find((a) => a.exe.toLowerCase() === s.listen_target.toLowerCase());
  const targets = [{ value: target({ exe: "", pid: 0 }), label: "Tout le PC" }, ...apps.map((a) => ({ value: target(a), label: a.label }))];
  const chosen = s.listen_target ? target(heard ?? { exe: s.listen_target, pid: 0 }) : targets[0].value;
  if (s.listen_target && !heard) targets.push({ value: chosen, label: `${s.listen_target} (${platform === "windows" ? "fermé" : "silencieux"})` });

  const device = (list: { id: string; name: string }[] | undefined, value: string, auto: string) => {
    const options = [{ value: "", label: auto }, ...(list ?? []).map((d) => ({ value: d.id, label: d.name }))];
    if (value && list && !options.some((o) => o.value === value)) options.push({ value, label: "Débranché" });
    return options;
  };

  const go = (scope: Scope, icon: IconName, off: string) => {
    const phase = phases[scope];
    const running = phase.kind === "running";
    return (
      <button className="go" aria-pressed={running} disabled={phase.kind === "busy"} onClick={() => api.toggle(scope)}>
        <Icon name={icon} size={24} />
        {running ? "Arrêter" : off}
      </button>
    );
  };
  const talk = (onoff: boolean) => () => void api.talk(onoff);
  const missing = missingSize(data.models, needed.mic);

  return (
    <Failure value={{ text: error, clear }}>
    <div className="home">
      <header className="top">
        <span className="brand"><Logo />IA Vocal</span>
        <button className="open" onClick={() => setTab("voix")}><Icon name="sliders" size={20} />Réglages</button>
      </header>

      <main className="half me">
        <h1>Moi</h1>
        <div className="picks">
          <label>
            <span>Mon micro</span>
            <Select value={s.input_device} onChange={(input_device) => set({ input_device })}
              options={device(devices?.inputs, s.input_device, "Micro par défaut")} />
          </label>
          <label>
            <span>On m'entend en</span>
            <Select value={s.lang} onChange={(lang) => set({ lang: lang as Settings["lang"] })}
              options={[{ value: "en", label: "Anglais" }, { value: "ru", label: "Russe" }]} />
          </label>
        </div>
        {cable?.ready && !s.output_device && <p className="hint">Dans Discord, choisis le micro « {cable.mic} ».</p>}
        {cable && !cable.ready && !s.output_device && (
          <p className="notice">
            {platform === "windows"
              ? <>Pour que Discord et les jeux t'entendent, installe VB-CABLE (gratuit), puis redémarre le PC. <button onClick={() => api.openPage("vbcable").catch(fail)}>Page de VB-CABLE</button></>
              : "Micro virtuel impossible à créer : vérifie que PipeWire tourne."}
          </p>
        )}

        <Said entries={lines} scope="mic" settings={s} empty="Tes phrases s'afficheront ici, traduites." />

        {micOn && !download?.active && !asked && missing > 0 && (
          <button className="extra" onClick={() => setAsked(["mic"])}>Il manque {megabytes(missing)} : les anciens réglages continuent</button>
        )}
        {download?.active && !asked && tab !== "stockage" && (
          <button className="extra" onClick={() => setAsked([])}>Téléchargement : {megabytes(download.done)} sur {megabytes(download.total)}</button>
        )}
        {s.ptt && micOn && (
          <button className="talk" onPointerDown={talk(true)} onPointerUp={talk(false)} onPointerLeave={talk(false)} onPointerCancel={talk(false)}>
            Maintenir pour parler
          </button>
        )}
        <div className="act">
          {go("mic", "mic", "Traduire")}
          <div>
            <p className={`state ${phases.mic.kind}`} role="status">{status(phases.mic, mine, s)}</p>
            <p className="hint">{[preset ?? "Mes réglages", delay("mic")].filter(Boolean).join(", ")}</p>
            {micOn && phases.mic.text.startsWith("touche illisible") && (
              <p className="hint">La touche ne peut pas être lue ici : utilise le bouton « Maintenir pour parler »{platform === "linux" && ", ou ajoute ton compte au groupe « input »"}.</p>
            )}
          </div>
        </div>
      </main>

      <div className="seam"><Wave state={levels} running={micOn || listenOn} first="me" /></div>

      <aside className="half them">
        <h2>Les autres</h2>
        <div className="picks">
          <div>
            <span>J'écoute</span>
            <div className="row">
              <Select value={chosen} options={targets} label="Application à écouter" onChange={(v) => {
                const [exe, pid] = JSON.parse(v) as [string, number];
                setData((d) => d && { ...d, view: { ...d.view, settings: { ...d.view.settings, listen_target: exe } } });
                api.chooseApp(exe, pid).catch(fail);
              }} />
              <button className="ghost" onClick={loadApps} aria-label="Actualiser la liste des applications" title="Actualiser"><Icon name="refresh" size={18} /></button>
            </div>
          </div>
          <label>
            <span>Sous-titres flottants</span>
            <Select value={s.overlay ? (s.overlay_top ? "haut" : "bas") : "non"}
              onChange={(v) => set(v === "non" ? { overlay: false } : { overlay: true, overlay_top: v === "haut" })}
              options={[{ value: "bas", label: "En bas de l'écran" }, { value: "haut", label: "En haut de l'écran" }, { value: "non", label: "Masqués" }]} />
          </label>
        </div>

        <Said entries={lines} scope="listen" settings={s} empty="Ce que disent les autres s'affichera ici, en français." />

        <div className="act">
          {go("listen", "headphones", "Écouter")}
          <div>
            <p className={`state ${phases.listen.kind}`} role="status">
              {phases.listen.kind === "running" ? (theirs.speaking ? "Quelqu'un parle…" : theirs.working ? "Je traduis…" : "J'écoute") : phases.listen.text || "Prêt"}
            </p>
            <p className="hint">{delay("listen").replace("t", "T") || "Sous-titres en français"}</p>
          </div>
        </div>
      </aside>

      {!tab && !asked && <div className="toast"><FailureNote /></div>}
      {tab && (
        <SettingsDialog tab={tab} setTab={setTab} onClose={() => setTab(null)} data={data} s={s} set={set} devices={devices}
          reloadDevices={loadDevices} download={download} running={micOn} fail={fail} />
      )}
      {asked && (
        <DownloadDialog key={asked.join()} scopes={asked} needed={needed} models={data.models} download={download}
          presets={data.presets} preset={preset} presetModels={presetModels} phases={phases} onClose={() => setAsked(null)} fail={fail} />
      )}
    </div>
    </Failure>
  );
}

/** Les deux encres et leur frontière. */
function Logo() {
  return (
    <svg width="28" height="28" viewBox="0 0 28 28" aria-hidden="true">
      <circle cx="14" cy="14" r="14" fill="#ff6a4d" />
      <path d="M14 0a14 14 0 0 1 0 28c4-4.7-4-9.3 0-14s-4-9.3 0-14z" fill="#c7deec" />
    </svg>
  );
}
