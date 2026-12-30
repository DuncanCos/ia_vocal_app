// L'onde entre les deux moitiés de l'accueil, comme dans l'application (ui/src/Wave.tsx).
const band = document.getElementById("onde");
const pen = band.getContext("2d");
const still = matchMedia("(prefers-reduced-motion: reduce)");
let visible = false;

function draw(t) {
  const ratio = Math.max(2, devicePixelRatio), pitch = document.querySelector(".pitch");
  const upright = band.parentElement.clientWidth > pitch.offsetWidth + 1;
  band.style.top = upright ? "0" : `${pitch.offsetHeight - 45}px`;
  const w = band.clientWidth, h = band.clientHeight, long = upright ? h : w, wide = upright ? w : h;
  if (band.width !== Math.round(w * ratio) || band.height !== Math.round(h * ratio)) {
    band.width = Math.round(w * ratio);
    band.height = Math.round(h * ratio);
  }
  pen.setTransform(ratio, 0, 0, ratio, 0, 0);
  pen.fillStyle = "#4a0e1f";
  pen.fillRect(0, 0, w, h);
  pen.fillStyle = "#c7deec";
  pen.beginPath();
  const point = (along, across) => (upright ? pen.lineTo(across, along) : pen.lineTo(along, across));
  point(0, wide);
  const voice = 0.45 + 0.55 * Math.abs(Math.sin(t * 1.3) * Math.sin(t * 0.47)); // on parle, on respire
  for (let i = 0; i <= Math.ceil(long / 4); i++) {
    const x = Math.min(long, i * 4), edge = Math.sin((Math.PI * x) / long) ** 0.6;
    const curve = Math.sin(x * 0.024 + t * 2.4) + 0.6 * Math.sin(x * 0.056 - t * 4) + 0.3 * Math.sin(x * 0.11 + t * 6);
    point(x, wide / 2 + edge * voice * (wide * 0.24) * curve);
  }
  point(long, wide);
  pen.fill();
}

let last = 0;
function step(now) {
  if (!visible) return;
  requestAnimationFrame(step);
  if (now - last < 30) return;
  last = now;
  draw(now / 1000);
}
new IntersectionObserver(([entry]) => {
  const before = visible;
  visible = entry.isIntersecting && !still.matches;
  if (visible && !before) requestAnimationFrame(step);
}).observe(band);
new ResizeObserver(() => draw(last / 1000 || 1)).observe(band.parentElement);
document.fonts.ready.then(() => draw(last / 1000 || 1));
