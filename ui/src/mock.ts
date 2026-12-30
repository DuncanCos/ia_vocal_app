// Données factices : travailler l'interface dans un navigateur (npm run dev).
// ?vide = premier lancement ; ?actif = traduction et écoute en marche ;
// ?dialogue=voix|ecoute|modeles|reglages ouvre une fenêtre.
import type { Entry, ModelInfo, Settings, Snapshot, View } from "./api";

const query = new URLSearchParams(location.search);
const empty = query.has("vide");
const active = query.has("actif") || location.hash === "#overlay";

let settings: Settings = {
  lang: "en", voice_en: "af_heart", voice_ru: "denis", speed: 1, stt: "parakeet", vad: "silero", threshold: 0.5,
  silence_ms: 300, ptt: query.has("ptt"), ptt_key: "f8", catch_up: true, monitor: false, input_device: "", output_device: "",
  listen_target: "Discord", listen_lang: "auto", listen_silence_ms: 500, overlay: true, overlay_top: false,
  overlay_margin: 8, voices: true, denoise: true,
};
const PRESETS = {
  "Équilibré": ["silero", "parakeet", "fr-en", "kokoro"], "Réactif": ["ten", "nemotron", "parakeet", "fr-en", "inflect"],
  "Léger": ["silero", "canary", "fr-en", "inflect"], "Soirée jeu": ["silero", "parakeet", "fr-en", "kokoro"],
};
const view = (): View => ({
  settings, preset: settings.stt === "canary" ? "Léger" : settings.stt === "nemotron" ? "Réactif" : "Équilibré",
  needed_mic: PRESETS[settings.stt === "canary" ? "Léger" : settings.stt === "nemotron" ? "Réactif" : "Équilibré"], preset_models: PRESETS,
  needed_listen: ["silero", "parakeet", "en-fr", "ru-fr", "titanet", "dpdfnet"],
});
const model = (key: string, group: string, label: string, about: string, mo: number, license = "Apache-2.0"): ModelInfo =>
  ({ key, label, group, about, size: mo * 1e6, license, installed: !empty && !["nemotron", "canary", "inflect", "ten"].includes(key), disk: mo * 1.3e6 });
const [STT, EN, RU, TRAD, TOOLS] = ["Reconnaissance vocale", "Voix anglaises", "Voix russes", "Traduction", "Outils"];
const models = [
  model("parakeet", STT, "Parakeet", "Le plus juste. L'écoute s'en sert toujours.", 488, "CC-BY-4.0"),
  model("nemotron", STT, "Nemotron", "Transcrit pendant que tu parles, le plus rapide. Demande aussi Parakeet.", 475, "NVIDIA Open Model License"),
  model("canary", STT, "Canary", "Moitié moins de mémoire, un peu moins juste.", 154, "CC-BY-4.0"),
  model("kokoro", EN, "Kokoro", "28 voix, femmes et hommes.", 350), model("inflect", EN, "Inflect", "Une voix d'homme, trois fois plus rapide que Kokoro.", 43),
  model("denis", RU, "Denis", "Homme.", 67, "CC0"), model("fr-en", TRAD, "Français → anglais", "Pour ma voix.", 102),
  model("en-fr", TRAD, "Anglais → français", "Pour l'écoute.", 99), model("ru-fr", TRAD, "Russe → français", "Pour l'écoute.", 99),
  model("silero", TOOLS, "Silero", "Repère quand quelqu'un parle.", 0.6, "MIT"), model("ten", TOOLS, "TEN", "Repère la parole, plus réactif.", 0.3),
  model("titanet", TOOLS, "TitaNet", "Donne une couleur à chaque voix.", 40, "CC-BY-4.0"), model("dpdfnet", TOOLS, "DPDFNet", "Atténue la musique de fond.", 9),
];
const line = (scope: "mic" | "listen", id: number, src: string, dst: string, lang = "", voice: number | null = null): Entry =>
  ({ scope, line: { id, src, dst, lang, voice, stt_ms: 128, trad_ms: 36, tts_ms: scope === "mic" ? 381 : 0, latency_ms: scope === "mic" ? 545 : 237 } });
const phone = query.get("os") === "android";
const lines: Entry[] = phone ? [
  line("mic", 1, "Bonsoir ! On peut avoir la table près de la fenêtre ?", "Good evening! Could we have the table by the window?"),
  line("listen", 1, "Of course. Is it for two?", "Bien sûr. C'est pour deux personnes ?", "en"),
] : [
  line("listen", 1, "Hey, are you there? We're about to start the raid.", "Hé, tu es là ? On va commencer le raid.", "en", 0),
  line("mic", 1, "Oui, j'arrive, laissez-moi deux minutes.", "Yes, I'm coming, give me two minutes."),
  line("listen", 2, "Take your time, we still need a healer.", "Prends ton temps, il nous manque encore un soigneur.", "en", 1),
  line("listen", 3, "Я могу лечить, если никто не против.", "Je peux soigner si personne n'est contre.", "ru", 2),
  line("mic", 2, "Parfait, on se retrouve devant la porte.", "Perfect, let's meet at the door."),
];
const snapshot = (): Snapshot => ({
  view: view(),
  presets: [
    { name: "Équilibré", description: "Réglages par défaut.", builtin: true },
    { name: "Réactif", description: "Latence minimale, un peu moins précis.", builtin: true },
    { name: "Léger", description: "Moitié moins de mémoire et trois fois moins à télécharger pour traduire sa voix. Un peu moins précis.", builtin: true },
    { name: "Soirée jeu", description: "", builtin: false },
  ],
  phases: active
    ? { mic: { kind: "running", text: "" }, listen: phone ? { kind: "idle", text: "" } : { kind: "running", text: "Discord" } }
    : { mic: { kind: "idle", text: "" }, listen: { kind: "idle", text: "" } },
  models, lines: active ? lines : [],
  voices: [
    [{ id: "af_heart", label: "Heart (femme, États-Unis)", model: "kokoro" }, { id: "inflect", label: "Inflect (homme, États-Unis, rapide)", model: "inflect" }],
    [{ id: "denis", label: "Denis (homme)", model: "denis" }],
  ],
  platform: query.get("os") ?? "linux", version: "0.1.0",
});
const handlers = new Map<string, Set<(p: unknown) => void>>();
const emit = (name: string, payload: unknown) => handlers.get(name)?.forEach((f) => f(payload));

export const mock = {
  on(name: string, f: (p: unknown) => void) {
    if (!handlers.has(name)) handlers.set(name, new Set());
    handlers.get(name)!.add(f);
    if (name === "line" && location.hash === "#overlay") lines.filter((l) => l.scope === "listen").forEach(f);
    return () => void handlers.get(name)!.delete(f);
  },
  async invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    switch (cmd) {
      case "snapshot": return snapshot();
      case "update":
        settings = { ...settings, ...(args.patch as Partial<Settings>) };
        return emit("settings", view());
      case "levels": return active ? [0.12, true, 0.06, false] : [0, false, 0, false];
      case "devices": return {
        inputs: [{ id: "a", name: "Ryzen HD Audio Controller Stéréo analogique" }], outputs: [{ id: "b", name: "Haut-parleurs" }],
        cable: { ready: query.get("os") !== "windows", mic: query.get("os") === "windows" ? "CABLE Output (VB-Audio Virtual Cable)" : "IA Vocal (micro virtuel)" },
        cable_at_login: false, keys_readable: !new URLSearchParams(location.search).has("clavier"),
      };
      case "apps": return [{ exe: "firefox", pid: 12, label: "Firefox (2 flux audio)" }, { exe: "Discord", pid: 34, label: "Discord" }];
      case "autostart": return Boolean(args.on);
      case "download":
        return emit("download", { active: true, key: (args.keys as string[])[0], label: "Parakeet", queue: ["inflect"], done: 312e6, total: 940e6, unpacking: false, error: null });
      case "apply_preset":
        settings = { ...settings, stt: args.name === "Léger" ? "canary" : args.name === "Réactif" ? "nemotron" : "parakeet" };
        return emit("settings", view());
      default: return undefined;
    }
  },
};
