// Orbe de l'accueil : une sphère et trois anneaux en 3D. La sphère suit ma voix,
// le troisième anneau l'écoute. Ne se dessine que si elle est visible.
import { useEffect, useRef } from "react";

export interface OrbState {
  mic: boolean;
  micLevel: number;
  listen: boolean;
  listenLevel: number;
}

type Rgb = [number, number, number];
const VIOLET: Rgb = [124, 92, 255];
const BLUE: Rgb = [58, 160, 232];
const GREY: Rgb = [74, 74, 90];
const SPHERE: Rgb[] = [[214, 204, 255], [143, 115, 255], [74, 47, 208], [23, 16, 74]]; // du reflet vers l'ombre
// inclinaison (degrés), tours par seconde au repos, rayon relatif
const RINGS = [[72, 1 / 14, 1], [-58, -1 / 18, 1], [28, 1 / 11, 0.84]];
const POINTS = 96;
const TURN = Math.PI * 2;

const mix = (a: Rgb, b: Rgb, t: number) => a.map((v, i) => v + (b[i] - v) * t) as Rgb;
const css = (c: Rgb, alpha = 1) => `rgb(${c.map(Math.round).join(" ")} / ${alpha})`;
/** Vers un gris de même luminosité : orbe à l'arrêt. */
const dull = (c: Rgb, t: number) => {
  const g = (c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11) * 0.7;
  return mix(c, [g, g, g * 1.15], t);
};

export default function Orb({ state }: { state: React.RefObject<OrbState> }) {
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const el = canvas.current!;
    const g = el.getContext("2d")!;
    const still = matchMedia("(prefers-reduced-motion: reduce)");
    const spin = [0, 2, 4];
    let on = 0, hear = 0, level = 0, heard = 0, time = 0, last = 0, raf = 0;

    const ring = (i: number, radius: number, cx: number, cy: number) => {
      const [tilt, , rel] = RINGS[i];
      const a = (tilt * Math.PI) / 180, r = radius * rel, focal = radius * 4;
      const [ca, sa, cs, ss] = [Math.cos(a), Math.sin(a), Math.cos(spin[i]), Math.sin(spin[i])];
      const pts = Array.from({ length: POINTS + 1 }, (_, k) => {
        const th = (TURN * k) / POINTS;
        const y0 = r * Math.sin(th), x0 = r * Math.cos(th);
        const z0 = y0 * sa;
        const x = x0 * cs + z0 * ss, z = -x0 * ss + z0 * cs;
        const s = focal / (focal - z);
        return [cx + x * s, cy - y0 * ca * s, z];
      });
      const half = (front: boolean) => {
        const path = new Path2D();
        for (let k = 1, open = false; k < pts.length; k++) {
          const mine = pts[k][2] + pts[k - 1][2] >= 0 === front;
          if (mine && !open) path.moveTo(pts[k - 1][0], pts[k - 1][1]);
          if (mine) path.lineTo(pts[k][0], pts[k][1]);
          open = mine;
        }
        return path;
      };
      return { back: half(false), front: half(true), bead: pts[0] };
    };

    const draw = (w: number, h: number) => {
      const cx = w / 2, cy = h / 2, radius = Math.min(w, h) * 0.4, off = (1 - on) * 0.75;
      const core = radius * 0.52 * (1 + 0.035 * Math.sin(time * 1.6) + 0.16 * level);
      g.clearRect(0, 0, w, h);

      const halo = g.createRadialGradient(cx, cy, 0, cx, cy, core * 2.1);
      const tint = dull(VIOLET, off);
      halo.addColorStop(0.35, css(tint, 0.47 * (0.25 + 0.75 * on) * Math.min(1, 0.7 + 0.6 * level)));
      halo.addColorStop(1, css(tint, 0));
      g.fillStyle = halo;
      g.fillRect(0, 0, w, h);

      const base = mix(GREY, VIOLET, on);
      const colors = [base, base, mix(base, BLUE, hear)];
      const widths = [level, level, Math.max(level, heard)].map((l) => 2 + 1.5 * l);
      const rings = RINGS.map((_, i) => ring(i, radius, cx, cy));
      const side = (front: boolean) => rings.forEach((r, i) => {
        const alpha = front ? 0.92 : 0.37;
        g.strokeStyle = css(colors[i], alpha);
        g.lineWidth = widths[i];
        g.stroke(front ? r.front : r.back);
        if (r.bead[2] >= 0 === front) { // une perle rend la rotation lisible
          g.fillStyle = css(mix(colors[i], [255, 255, 255], 0.3), alpha);
          g.beginPath();
          g.arc(r.bead[0], r.bead[1], widths[i] + 1.5, 0, TURN);
          g.fill();
        }
      });

      side(false);
      const light = g.createRadialGradient(cx - core * 0.32, cy - core * 0.38, 0, cx, cy, core * 1.2);
      [0, 0.28, 0.62, 1].forEach((stop, i) => light.addColorStop(stop, css(dull(SPHERE[i], off))));
      g.fillStyle = light;
      g.beginPath();
      for (let k = 0; k < 90; k++) { // contour ondulé par la voix
        const phi = (TURN * k) / 90;
        const wobble = 0.5 * (Math.sin(3 * phi + 2.1 * time) + Math.sin(5 * phi - 3.3 * time));
        const r = core * (1 + 0.11 * level * wobble);
        g.lineTo(cx + r * Math.cos(phi), cy + r * Math.sin(phi));
      }
      g.fill();
      side(true);
    };

    const step = (now: number) => {
      raf = requestAnimationFrame(step);
      const s = state.current;
      const busy = s.mic || s.listen || on > 0.01 || hear > 0.01;
      const dt = (now - last) / 1000;
      if (dt < (still.matches ? 0.25 : busy ? 0.03 : 0.06)) return; // 30 images/s, 15 au repos
      last = now;
      const f = Math.min(dt, 0.1) * 30;
      const follow = (cur: number, to: number) => cur + (to - cur) * Math.min(1, (to > cur ? 0.5 : 0.12) * f);
      level = follow(level, s.mic ? Math.min(1, s.micLevel * 4) : 0);
      heard = follow(heard, s.listen ? Math.min(1, s.listenLevel * 4) : 0);
      on += ((s.mic ? 1 : 0) - on) * Math.min(1, 0.1 * f);
      hear += ((s.listen ? 1 : 0) - hear) * Math.min(1, 0.1 * f);
      if (!still.matches) {
        time += Math.min(dt, 0.1);
        RINGS.forEach(([, speed], i) => {
          const [run, loud] = i === 2 ? [Math.max(on, hear), Math.max(level, heard)] : [on, level];
          spin[i] += speed * (1 + 2.2 * run + 5 * loud) * Math.min(dt, 0.1) * TURN;
        });
      }
      const ratio = devicePixelRatio, w = el.clientWidth, h = el.clientHeight;
      if (el.width !== Math.round(w * ratio) || el.height !== Math.round(h * ratio)) {
        el.width = Math.round(w * ratio);
        el.height = Math.round(h * ratio);
      }
      g.setTransform(ratio, 0, 0, ratio, 0, 0);
      draw(w, h);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [state]);

  return <canvas ref={canvas} className="orb" aria-hidden="true" />;
}
