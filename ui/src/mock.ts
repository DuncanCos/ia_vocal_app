// Données factices : travailler l'interface dans un navigateur (npm run dev).
// ?vide = premier lancement ; ?actif = traduction et écoute en marche ;
// ?reglages=voix|soustitres|qualite|stockage|application ouvre les réglages ; ?etape=work|say montre un état.
import type { Entry, ModelInfo, Settings, Snapshot, View } from "./api";

const query = new URLSearchParams(location.search);
const empty = query.has("vide");
const active = query.has("actif") || location.hash === "#overlay";

let settings: Settings = {
  lang: (query.get("langue") ?? "en") as Settings["lang"],
  voice_en: "af_heart", voice_es: "claude", voice_de: "thorsten", voice_it: "paola", voice_pt: "faber", voice_ru: "denis", speed: 1, stt: "cohere", vad: "silero", threshold: 0.5,
  silence_ms: 300, ptt: query.has("ptt"), ptt_key: "f8", catch_up: true, monitor: false, input_device: "", output_device: "",
  listen_target: "Discord", listen_langs: ["en", "ru"], listen_silence_ms: 500, overlay: true, overlay_top: false,
  overlay_margin: 8, overlay_size: 100, voices: true, denoise: true,
};
const PRESETS = {
  "Équilibré": ["silero", "cohere", "fr-en", "kokoro"], "Réactif": ["ten", "nemotron", "parakeet", "fr-en", "inflect"],
  "Léger": ["silero", "canary", "fr-en", "inflect"], "Soirée jeu": ["silero", "cohere", "fr-en", "kokoro"],
};
const view = (): View => ({
  settings, preset: settings.stt === "canary" ? "Léger" : settings.stt === "nemotron" ? "Réactif" : "Équilibré",
  needed_mic: PRESETS[settings.stt === "canary" ? "Léger" : settings.stt === "nemotron" ? "Réactif" : "Équilibré"], preset_models: PRESETS,
  needed_listen: ["silero", "cohere", "en-fr", "ru-fr", "titanet", "dpdfnet"],
});
const model = (key: string, group: string, title: string, label: string, about: string, mo: number, license = "Apache-2.0"): ModelInfo =>
  ({ key, label, title, group, about, size: mo * 1e6, license, installed: !empty && !["nemotron", "canary", "parakeet", "inflect", "ten", "claude", "davefx", "romanes", "de-fr"].includes(key), disk: mo * 1.3e6 });
const [STT, VOICE, TRAD, TOOLS] = ["Comprendre la parole", "Voix", "Traduire", "Outils"];
const models = [
  model("parakeet", STT, "Reconnaissance précise", "Parakeet", "Devine la langue : les sous-titres s'en servent pour plusieurs langues à la fois, et pour le russe.", 488, "CC-BY-4.0"),
  model("nemotron", STT, "Reconnaissance rapide", "Nemotron", "Écrit pendant que tu parles. Demande aussi la précise.", 475, "NVIDIA Open Model License"),
  model("cohere", STT, "Reconnaissance attentive", "Cohere Nano", "La plus juste, même quand tu articules peu ou qu'il y a du bruit.", 454),
  model("canary", STT, "Reconnaissance légère", "Canary", "Moitié moins de mémoire, un peu moins juste.", 154, "CC-BY-4.0"),
  model("kokoro", VOICE, "28 voix anglaises", "Kokoro", "Femmes et hommes, accents américain et britannique.", 350),
  model("inflect", VOICE, "Voix anglaise rapide", "Inflect", "Une voix d'homme, trois fois plus rapide que les autres.", 43),
  model("claude", VOICE, "Voix espagnole, Claude", "Claude", "Femme, accent du Mexique.", 67), model("davefx", VOICE, "Voix espagnole, Davefx", "Davefx", "Homme, accent d'Espagne.", 67, "CC0"),
  model("romanes", TRAD, "Espagnol, italien, portugais", "OPUS-MT", "Vers le français et depuis le français. Un seul fichier pour les trois langues.", 267, "CC-BY-4.0"),
  model("de-fr", TRAD, "Allemand vers français", "OPUS-MT", "Pour ce qu'on te dit.", 110),
  model("denis", VOICE, "Voix russe, Denis", "Denis", "Homme.", 67, "CC0"), model("fr-en", TRAD, "Français vers anglais", "OPUS-MT", "Pour ce que tu dis.", 102),
  model("en-fr", TRAD, "Anglais vers français", "OPUS-MT", "Pour ce qu'on te dit.", 99), model("ru-fr", TRAD, "Russe vers français", "OPUS-MT", "Pour ce qu'on te dit.", 99),
  model("silero", TOOLS, "Détection de parole", "Silero", "Repère quand quelqu'un parle.", 0.6, "MIT"), model("ten", TOOLS, "Détection de parole réactive", "TEN", "Réagit plus vite, moins fiable avec du bruit.", 0.3),
  model("titanet", TOOLS, "Reconnaître qui parle", "TitaNet", "Donne une couleur à chaque voix.", 40, "CC-BY-4.0"), model("dpdfnet", TOOLS, "Atténuer le bruit", "DPDFNet", "Baisse la musique et le bruit de fond.", 9),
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
    { name: "Équilibré", description: "Le meilleur choix pour commencer.", builtin: true },
    { name: "Réactif", description: "La traduction arrive deux fois plus vite, avec un peu plus d'erreurs.", builtin: true },
    { name: "Léger", description: "Pour un PC modeste : moitié moins de mémoire, trois fois moins à télécharger, un peu plus d'erreurs.", builtin: true },
    { name: "Soirée jeu", description: "", builtin: false },
  ],
  phases: active
    ? { mic: { kind: "running", text: "" }, listen: phone ? { kind: "idle", text: "" } : { kind: "running", text: "Discord" } }
    : { mic: { kind: "idle", text: "" }, listen: { kind: "idle", text: "" } },
  models, lines: active ? lines : [],
  voices: {
    en: [{ id: "af_heart", label: "Heart (femme, États-Unis)", model: "kokoro" }, { id: "inflect", label: "Inflect (homme, États-Unis, rapide)", model: "inflect" }],
    es: [{ id: "claude", label: "Claude (femme, Mexique)", model: "claude" }, { id: "davefx", label: "Davefx (homme, Espagne)", model: "davefx" }],
    de: [{ id: "thorsten", label: "Thorsten (homme)", model: "thorsten" }], it: [{ id: "paola", label: "Paola (femme)", model: "paola" }],
    pt: [{ id: "faber", label: "Faber (homme, Brésil)", model: "faber" }], ru: [{ id: "denis", label: "Denis (homme)", model: "denis" }],
  },
  heard_models: { en: "en-fr", es: "romanes", de: "de-fr", it: "romanes", pt: "romanes", ru: "ru-fr" },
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
      case "levels": {
        // ?etape=work|say : ce que fait ma voix, pour voir chaque état.
        const step = query.get("etape"), quiet = { level: 0, speaking: false, working: false, saying: false };
        return active ? [{ ...quiet, level: step ? 0 : 0.12, speaking: !step, working: step === "work", saying: step === "say" }, { ...quiet, level: 0.06 }] : [quiet, quiet];
      }
      case "preview_voice": return new Promise((done) => setTimeout(done, 1500));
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
        settings = { ...settings, stt: args.name === "Léger" ? "canary" : args.name === "Réactif" ? "nemotron" : "cohere" };
        return emit("settings", view());
      default: return undefined;
    }
  },
};
