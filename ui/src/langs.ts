// Les langues de la personne en face. Même liste que crates/core/src/langs.rs.
export type Lang = "en" | "es" | "de" | "it" | "pt" | "ru";

/** Ce qu'une moitié d'écran dit à la personne qui la regarde, dans sa langue. */
export interface Words {
  talk: string;
  on: string;
  work: string;
  say: string;
  wait: string;
  /** Écran vide, bouton à toucher. */
  empty: string;
  hold: string;
  /** Écran vide, bouton à maintenir. */
  held: string;
}

interface Language {
  code: Lang;
  /** En français, comme dans « On m'entend en… ». */
  name: string;
  /** Dans sa propre langue. */
  own: string;
  words: Words;
}

export const FRENCH: Words = {
  talk: "Parler français", on: "Je t'écoute", work: "Je traduis…", say: "Je parle", wait: "Un instant…",
  empty: "Touche le bouton et parle. Ce qu'on te répond s'affiche ici.",
  hold: "Maintiens et parle français", held: "Maintiens le bouton, parle, puis relâche. Ce qu'on te répond s'affiche ici.",
};

export const LANGS: Language[] = [
  { code: "en", name: "Anglais", own: "English", words: {
    talk: "Speak English", on: "Listening", work: "Translating…", say: "Speaking", wait: "One moment…",
    empty: "Tap the button and speak. The translation appears here.",
    hold: "Hold to speak English", held: "Hold the button, speak, then let go. The translation appears here." } },
  { code: "es", name: "Espagnol", own: "Español", words: {
    talk: "Hablar español", on: "Escuchando", work: "Traduciendo…", say: "Hablando", wait: "Un momento…",
    empty: "Toca el botón y habla. La traducción aparece aquí.",
    hold: "Mantén pulsado y habla", held: "Mantén pulsado el botón, habla y suelta. La traducción aparece aquí." } },
  { code: "de", name: "Allemand", own: "Deutsch", words: {
    talk: "Deutsch sprechen", on: "Ich höre zu", work: "Übersetze…", say: "Ich spreche", wait: "Einen Moment…",
    empty: "Tippe auf den Knopf und sprich. Die Übersetzung erscheint hier.",
    hold: "Halten und sprechen", held: "Halte den Knopf, sprich und lass los. Die Übersetzung erscheint hier." } },
  { code: "it", name: "Italien", own: "Italiano", words: {
    talk: "Parla italiano", on: "Ti ascolto", work: "Traduco…", say: "Sto parlando", wait: "Un momento…",
    empty: "Tocca il pulsante e parla. La traduzione appare qui.",
    hold: "Tieni premuto e parla", held: "Tieni premuto il pulsante, parla e rilascia. La traduzione appare qui." } },
  { code: "pt", name: "Portugais", own: "Português", words: {
    talk: "Falar português", on: "Ouvindo", work: "Traduzindo…", say: "Falando", wait: "Um momento…",
    empty: "Toque no botão e fale. A tradução aparece aqui.",
    hold: "Segure e fale", held: "Segure o botão, fale e solte. A tradução aparece aqui." } },
  { code: "ru", name: "Russe", own: "Русский", words: {
    talk: "Говорить по-русски", on: "Слушаю", work: "Перевожу…", say: "Говорю", wait: "Минутку…",
    empty: "Нажмите кнопку и говорите. Перевод появится здесь.",
    hold: "Удерживайте и говорите", held: "Удерживайте кнопку, говорите, затем отпустите. Перевод появится здесь." } },
];

export const language = (code: Lang) => LANGS.find((l) => l.code === code) ?? LANGS[0];
export const LANG_OPTIONS = LANGS.map((l) => ({ value: l.code, label: l.name }));
