// Touche push-to-talk : nom interne (crates/audio) <-> clavier et souris.
const CODES: Record<string, string> = {
  Space: "space", Tab: "tab", CapsLock: "capslock", Enter: "enter", ControlLeft: "lctrl", ControlRight: "rctrl",
  ShiftLeft: "lshift", ShiftRight: "rshift", AltLeft: "lalt", AltRight: "ralt", Insert: "insert", Delete: "delete",
  Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown",
};
const LABELS: Record<string, string> = {
  space: "Espace", tab: "Tab", capslock: "Verr. maj", enter: "Entrée", ctrl: "Ctrl", shift: "Maj", alt: "Alt",
  lctrl: "Ctrl gauche", rctrl: "Ctrl droite", lshift: "Maj gauche", rshift: "Maj droite", lalt: "Alt", ralt: "Alt Gr",
  insert: "Inser", delete: "Suppr", home: "Début", end: "Fin", pageup: "Page préc.", pagedown: "Page suiv.",
  mouse3: "Clic molette", mouse4: "Souris, bouton latéral 1", mouse5: "Souris, bouton latéral 2",
};

export const keyLabel = (key: string) =>
  LABELS[key] ?? (key.startsWith("num") ? `Pavé num. ${key.slice(3)}` : key.toUpperCase());

/** Nom interne d'une touche, null si elle ne peut pas servir. */
export function fromKeyboard(e: KeyboardEvent): string | null {
  if (CODES[e.code]) return CODES[e.code];
  if (/^F([1-9]|1\d|2[0-4])$/.test(e.code)) return e.code.toLowerCase();
  const digit = /^(Digit|Numpad)(\d)$/.exec(e.code);
  if (digit) return digit[1] === "Numpad" ? `num${digit[2]}` : digit[2];
  if (e.code === "Backquote") return e.key === "`" ? "`" : "²";
  const letter = e.key.toLowerCase();
  return /^[a-z]$/.test(letter) ? letter : null;
}

/** Clic gauche et clic droit restent à l'interface. */
export const fromMouse = (button: number): string | null =>
  ({ 1: "mouse3", 3: "mouse4", 4: "mouse5" } as Record<number, string>)[button] ?? null;
