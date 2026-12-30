// Commandes et événements du programme (src-tauri/src/commands.rs, state.rs).
import { invoke as tauriInvoke, isTauri } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import type { Lang } from "./langs";
import { mock } from "./mock";

export type Scope = "mic" | "listen";
export type { Lang };

/** Une voix par langue : `voice_en`, `voice_es`… */
type VoiceSettings = { [L in Lang as `voice_${L}`]: string };

export interface Settings extends VoiceSettings {
  lang: Lang;
  speed: number;
  stt: "parakeet" | "cohere" | "nemotron" | "canary";
  vad: "silero" | "ten";
  threshold: number;
  silence_ms: number;
  ptt: boolean;
  ptt_key: string;
  catch_up: boolean;
  monitor: boolean;
  input_device: string;
  output_device: string;
  listen_target: string;
  /** Langues qu'on peut entendre ; aucune : du français, sans traduire. */
  listen_langs: Lang[];
  listen_silence_ms: number;
  overlay: boolean;
  overlay_top: boolean;
  overlay_margin: number;
  overlay_size: number;
  voices: boolean;
  denoise: boolean;
}

export interface View {
  settings: Settings;
  preset: string | null;
  needed_mic: string[];
  needed_listen: string[];
  /** Modèles que chaque préréglage demanderait pour ma voix. */
  preset_models: Record<string, string[]>;
}

export interface Preset {
  name: string;
  description: string;
  builtin: boolean;
}

export interface Phase {
  kind: "idle" | "busy" | "running" | "error";
  text: string;
}
export type Phases = Record<Scope, Phase>;

export interface Line {
  id: number;
  src: string;
  dst: string;
  lang: string;
  voice: number | null;
  stt_ms: number;
  trad_ms: number;
  tts_ms: number;
  latency_ms: number;
}
export interface Entry {
  scope: Scope;
  line: Line;
}

/** Ce que fait une chaîne à cet instant. */
export interface Activity {
  level: number;
  speaking: boolean;
  working: boolean;
  saying: boolean;
}

export interface ModelInfo {
  key: string;
  label: string;
  group: string;
  /** À quoi il sert, en quelques mots. */
  title: string;
  about: string;
  size: number;
  license: string;
  installed: boolean;
  disk: number;
}

export interface Voice {
  id: string;
  label: string;
  model: string;
}

export interface Snapshot {
  view: View;
  presets: Preset[];
  phases: Phases;
  models: ModelInfo[];
  lines: Entry[];
  voices: Record<Lang, Voice[]>;
  /** Traduction qui sert à entendre chaque langue. */
  heard_models: Record<Lang, string>;
  platform: string;
  version: string;
}

export interface Device {
  id: string;
  name: string;
}
export interface Devices {
  inputs: Device[];
  outputs: Device[];
  cable: { ready: boolean; mic: string };
  cable_at_login: boolean | null;
  /** Faux : ce compte n'a pas le droit de lire le clavier (Linux). */
  keys_readable: boolean;
}
export interface AudibleApp {
  exe: string;
  pid: number;
  label: string;
}

export interface Download {
  active: boolean;
  key: string;
  label: string;
  queue: string[];
  done: number;
  total: number;
  unpacking: boolean;
  error: string | null;
}

export interface Events {
  phases: Phases;
  line: Entry;
  settings: View;
  models: ModelInfo[];
  download: Download;
  "need-models": Scope;
}

// Hors de l'application (navigateur, captures d'écran) : données factices.
const invoke = <T>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  isTauri() ? tauriInvoke<T>(cmd, args) : (mock.invoke(cmd, args) as Promise<T>);

/** Abonnement ; rend la fonction de désabonnement. */
export function on<K extends keyof Events>(name: K, f: (payload: Events[K]) => void): () => void {
  if (!isTauri()) return mock.on(name, f as (p: unknown) => void);
  const off = tauriListen<Events[K]>(name, (e) => f(e.payload));
  return () => void off.then((stop) => stop());
}

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  update: (patch: Partial<Settings>) => invoke<void>("update", { patch }),
  toggle: (scope: Scope) => invoke<void>("toggle", { scope }),
  start: (scope: Scope) => invoke<void>("start", { scope }),
  warm: () => invoke<void>("warm"),
  talk: (on: boolean) => invoke<void>("talk", { on }),
  levels: () => invoke<[Activity, Activity]>("levels"),
  previewVoice: (voice: string) => invoke<void>("preview_voice", { voice }),
  openAppSettings: () => invoke<void>("open_app_settings"),
  devices: () => invoke<Devices>("devices"),
  setCableAtLogin: (on: boolean) => invoke<void>("set_cable_at_login", { on }),
  apps: () => invoke<AudibleApp[]>("apps"),
  chooseApp: (exe: string, pid: number) => invoke<void>("choose_app", { exe, pid }),
  applyPreset: (name: string) => invoke<void>("apply_preset", { name }),
  savePreset: (name: string) => invoke<Preset[]>("save_preset", { name }),
  deletePreset: (name: string) => invoke<Preset[]>("delete_preset", { name }),
  download: (keys: string[], then: Scope[]) => invoke<void>("download", { keys, then }),
  cancelDownload: () => invoke<void>("cancel_download"),
  removeModel: (key: string) => invoke<void>("remove_model", { key }),
  openPage: (page: "vbcable") => invoke<void>("open_page", { page }),
  autostart: (on: boolean | null) => invoke<boolean>("autostart", { on }),
};
