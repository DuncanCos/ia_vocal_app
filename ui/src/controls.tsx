// Briques des fenêtres de réglages. Tout s'applique immédiatement.
import { createContext, useContext, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { onBackButtonPress } from "@tauri-apps/api/app";
import { isTauri } from "@tauri-apps/api/core";
import { Icon } from "./icons";
import { fromKeyboard, fromMouse, keyLabel } from "./keys";

/** Dernière erreur. Une fenêtre ouverte l'affiche elle-même : elle cache le reste. */
interface Problem {
  text: string | null;
  clear: () => void;
  /** De quoi s'en sortir, quand un bouton suffit. */
  action?: { label: string; run: () => void };
}
export const Failure = createContext<Problem>({ text: null, clear: () => {} });

export function FailureNote() {
  const { text, clear, action } = useContext(Failure);
  if (!text) return null;
  return (
    <div className="failure" role="alert">
      <span>{text}{action && <button className="fix" onClick={action.run}>{action.label}</button>}</span>
      <button className="ghost" onClick={clear} aria-label="Masquer l'erreur"><Icon name="close" size={18} /></button>
    </div>
  );
}

/** `tabs` : rubriques, sur le côté ou en haut selon la largeur. */
export function Dialog({ title, onClose, children, tabs }: { title: string; onClose: () => void; children: ReactNode; tabs?: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const d = ref.current!;
    if (!d.open) d.showModal();
    return () => d.close();
  }, []);
  // Android : « Retour » ferme la fenêtre ; sans cela, il quitte l'application.
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    if (!isTauri() || !/Android/.test(navigator.userAgent)) return;
    const back = onBackButtonPress(() => close.current());
    return () => void back.then((b) => b.unregister());
  }, []);
  return (
    <dialog ref={ref} className={tabs ? "them wide" : "them"} aria-labelledby={id} onCancel={(e) => { e.preventDefault(); onClose(); }}
      onClick={(e) => e.target === ref.current && onClose()}>
      <div className="dialog">
        <header>
          <h2 id={id}>{title}</h2>
          <button className="ghost" onClick={onClose} aria-label="Fermer"><Icon name="close" /></button>
        </header>
        <FailureNote />
        {tabs}
        <div className="dialog-body" tabIndex={-1}>{children}</div>
      </div>
    </dialog>
  );
}

export function Group({ title, children }: { title: string; children: ReactNode }) {
  return <section className="group"><h3>{title}</h3>{children}</section>;
}

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <label className="field">
      <span className="field-label">{label}</span>
      {children}
      {hint && <span className="hint">{hint}</span>}
    </label>
  );
}

export type Option = { value: string; label: string };

export function Select({ value, options, onChange, disabled, label }:
  { value: string; options: Option[]; onChange: (v: string) => void; disabled?: boolean; label?: string }) {
  return (
    <select value={value} disabled={disabled} aria-label={label} onChange={(e) => onChange(e.target.value)}>
      {options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
    </select>
  );
}

/** Curseur : la valeur suit le doigt, le réglage part au relâchement. */
export function Slider({ value, min, max, step, format, onChange, disabled }: {
  value: number; min: number; max: number; step: number; format: (v: number) => string;
  onChange: (v: number) => void; disabled?: boolean;
}) {
  const [draft, setDraft] = useState<number | null>(null);
  const shown = draft ?? value;
  const commit = () => {
    if (draft !== null && draft !== value) onChange(draft);
    setDraft(null);
  };
  return (
    <span className="slider">
      <input type="range" min={min} max={max} step={step} value={shown} disabled={disabled}
        style={{ "--fill": `${((shown - min) / (max - min)) * 100}%` } as React.CSSProperties}
        onChange={(e) => setDraft(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
      <output>{format(shown)}</output>
    </span>
  );
}

export function Check({ label, hint, checked, onChange }:
  { label: string; hint?: ReactNode; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="check">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}{hint && <span className="hint">{hint}</span>}</span>
    </label>
  );
}

/** Capture la prochaine touche ou le prochain bouton de souris. */
export function KeyPicker({ value, onChange }: { value: string; onChange: (key: string) => void }) {
  const [waiting, setWaiting] = useState(false);
  useEffect(() => {
    if (!waiting) return;
    const done = (e: Event, key: string | null) => {
      e.preventDefault();
      e.stopPropagation();
      if (key) onChange(key);
      if (key || (e as KeyboardEvent).code === "Escape") setWaiting(false);
    };
    const key = (e: KeyboardEvent) => done(e, fromKeyboard(e));
    const mouse = (e: MouseEvent) => (e.button === 0 ? setWaiting(false) : done(e, fromMouse(e.button)));
    window.addEventListener("keydown", key, true);
    window.addEventListener("mousedown", mouse, true);
    return () => {
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("mousedown", mouse, true);
    };
  }, [waiting, onChange]);
  return (
    <button type="button" className={waiting ? "key waiting" : "key"} onClick={() => setWaiting(true)}>
      {waiting ? "Appuie sur une touche ou un bouton de souris…" : keyLabel(value)}
    </button>
  );
}
