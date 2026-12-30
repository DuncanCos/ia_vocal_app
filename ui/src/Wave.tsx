// Frontière entre les deux encres : ma couleur et celle des autres. Ma voix la
// pousse chez eux, la leur la ramène vers moi. Seule une bande étroite est
// redessinée, et plus rien quand personne n'écoute : le calcul passe avant.
import { useEffect, useRef } from "react";

export interface Voices {
  micLevel: number;
  listenLevel: number;
}

const STEP = 4; // px entre deux points

/** `first` : l'encre du haut (ou de gauche). L'orientation suit la forme de la bande. */
export default function Wave({ state, running, first }: { state: React.RefObject<Voices>; running: boolean; first: "me" | "them" }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const kept = useRef({ time: 0, mine: 0, theirs: 0, on: 0 }); // garde la forme d'un arrêt à l'autre

  useEffect(() => {
    const el = canvas.current!;
    const g = el.getContext("2d")!;
    const root = getComputedStyle(document.documentElement);
    const ink = { me: root.getPropertyValue("--me").trim(), them: root.getPropertyValue("--them").trim() };
    const still = matchMedia("(prefers-reduced-motion: reduce)");
    const s = kept.current;
    let raf = 0, last = 0;

    const draw = () => {
      const ratio = Math.max(2, devicePixelRatio), w = el.clientWidth, h = el.clientHeight;
      const [pw, ph] = [Math.round(w * ratio), Math.round(h * ratio)];
      if (el.width !== pw || el.height !== ph) Object.assign(el, { width: pw, height: ph });
      const upright = h > w;
      const [long, wide] = upright ? [h, w] : [w, h];
      const [t, loud] = [s.time, Math.max(s.mine, s.theirs)];
      const swing = (3 + 6 * s.on + 34 * loud) * (0.75 + 0.25 * Math.sin(t * 2.3));
      const push = (first === "me" ? 1 : -1) * (s.mine - s.theirs) * 9;
      g.setTransform(ratio, 0, 0, ratio, 0, 0);
      g.fillStyle = ink[first];
      g.fillRect(0, 0, w, h);
      g.fillStyle = ink[first === "me" ? "them" : "me"];
      g.beginPath();
      const point = (along: number, across: number) => (upright ? g.lineTo(across, along) : g.lineTo(along, across));
      point(0, wide);
      for (let i = 0; i <= Math.ceil(long / STEP); i++) {
        const x = Math.min(long, i * STEP);
        const edge = Math.sin((Math.PI * x) / long) ** 0.6; // calme aux deux bouts
        const curve = Math.sin(x * 0.028 + t * 3.4) + 0.6 * Math.sin(x * 0.064 - t * 5.6) + 0.3 * Math.sin(x * 0.12 + t * 8.5);
        point(x, Math.max(1, Math.min(wide - 1, wide / 2 + edge * (push + (swing * curve) / 1.4))));
      }
      point(long, wide);
      g.fill();
    };

    const step = (now: number) => {
      raf = requestAnimationFrame(step);
      const dt = Math.min((now - last) / 1000, 0.1);
      if (now - last < (still.matches ? 250 : 30)) return; // 30 images par seconde
      last = now;
      const f = dt * 30;
      const follow = (cur: number, to: number) => cur + (to - cur) * Math.min(1, (to > cur ? 0.5 : 0.13) * f);
      const level = (v: number) => (running ? Math.min(1, v * 4) : 0);
      s.mine = follow(s.mine, level(state.current.micLevel));
      s.theirs = follow(s.theirs, level(state.current.listenLevel));
      s.on += ((running ? 1 : 0) - s.on) * Math.min(1, 0.12 * f);
      if (!still.matches) s.time += dt * (0.35 + 0.65 * s.on);
      draw();
      if (!running && s.on < 0.01 && s.mine < 0.01 && s.theirs < 0.01) cancelAnimationFrame(raf); // immobile
    };
    raf = requestAnimationFrame(step);
    const resized = new ResizeObserver(draw);
    resized.observe(el);
    return () => {
      cancelAnimationFrame(raf);
      resized.disconnect();
    };
  }, [state, running, first]);

  return <canvas ref={canvas} className="wave" aria-hidden="true" />;
}
