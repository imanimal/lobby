// Small bursts of dots for the moments worth a little noise: Play pressed, a double-click that starts a game, a
// favourite added, an install started, a download or update finished. Pure decoration that never holds anything up:
// each dot is a span in one layer over the window, moved by transform and opacity only and gone in well under a
// second. Each theme draws them its own way (Dot Matrix hops them along its dot grid). With motion off nothing flies;
// the controls still show their own pressed and changed states.

export type Tone = "play" | "fav" | "done" | "soft";

const calm = () => /^(reduced|0)$/.test(document.documentElement.getAttribute("data-motion") ?? "");
const theme = () => document.documentElement.getAttribute("data-theme") ?? "dot";

let layer: HTMLDivElement | null = null;
let live = 0;
/** At most this many dots at once, so a burst of clicks stays light. */
const MAX = 90;

function host(): HTMLDivElement {
  if (layer?.isConnected) return layer;
  layer = document.createElement("div");
  layer.className = "fx";
  layer.setAttribute("aria-hidden", "true");
  document.body.appendChild(layer);
  return layer;
}

function centre(el: Element) {
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2, r };
}

/** A ring the shape of `el` that grows a few pixels past its edge and fades. */
function ring(el: Element, tone: Tone) {
  const { r } = centre(el);
  if (!r.width || !r.height) return;
  const o = document.createElement("span");
  o.className = `fx-ring fx-${tone}`;
  const grow = 12;
  Object.assign(o.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px`, borderRadius: getComputedStyle(el).borderRadius });
  host().appendChild(o);
  const sx = (r.width + grow * 2) / r.width, sy = (r.height + grow * 2) / r.height;
  const dot = theme() === "dot";
  const mid = `scale(${1 + (sx - 1) * 0.6}, ${1 + (sy - 1) * 0.6})`;
  const a = dot
    ? o.animate([{ transform: "scale(1)", opacity: 1 }, { transform: `scale(${sx}, ${sy})`, opacity: 0 }], { duration: 360, easing: "steps(4, jump-end)", fill: "forwards" })
    : o.animate([
      { transform: "scale(1)", opacity: 0.9, easing: "cubic-bezier(.2, .7, .3, 1)" },
      { transform: mid, opacity: 0.7, offset: 0.4, easing: "cubic-bezier(.3, .4, .6, 1)" },
      { transform: `scale(${sx}, ${sy})`, opacity: 0 },
    ], { duration: 480, easing: "linear", fill: "forwards" });
  a.onfinish = a.oncancel = () => o.remove();
}

/** Throws dots out from a point (or the middle of an element). `ring`: also an outline of that element grows past it. */
export function burst(at: Element | { x: number; y: number }, o: { tone?: Tone; n?: number; reach?: number; ring?: Element | null } = {}) {
  if (calm()) return;
  const tone = o.tone ?? "play";
  const { x, y } = at instanceof Element ? centre(at) : at;
  if (o.ring) ring(o.ring, tone);
  const n = Math.max(0, Math.min(o.n ?? 16, MAX - live));
  const reach = o.reach ?? 64;
  const look = theme();
  const box = host();
  for (let i = 0; i < n; i++) {
    const p = document.createElement("span");
    p.className = `fx-p fx-${tone} c${i % 3}`;
    p.style.left = `${x}px`;
    p.style.top = `${y}px`;
    box.appendChild(p);
    live++;
    const a = (i / n) * Math.PI * 2 + (Math.random() - 0.5) * ((Math.PI * 2) / n);
    const d = reach * (0.5 + Math.random() * 0.6);
    const dx = Math.cos(a) * d, dy = Math.sin(a) * d;
    const at0 = "translate(-50%, -50%)";
    let frames: Keyframe[];
    let timing: KeyframeAnimationOptions;
    if (look === "dot") {
      // hops along a 6px grid, a lamp at a time, like the dot matrix it's drawn on
      const g = 6, steps = 5;
      frames = Array.from({ length: steps + 1 }, (_, k) => {
        const t = 1 - (1 - k / steps) ** 2;
        return { transform: `${at0} translate(${Math.round((dx * t) / g) * g}px, ${Math.round((dy * t) / g) * g}px)`, opacity: k < steps - 1 ? 1 : k === steps - 1 ? 0.5 : 0, easing: "steps(1, jump-end)" };
      });
      timing = { duration: 380 + Math.random() * 160, easing: "linear", fill: "forwards" };
    } else {
      // Two legs: out fast and solid to most of the way, then the last stretch while it fades. (One eased leg faded
      // the dots out before they had left the button.)
      const out = "cubic-bezier(.2, .7, .3, 1)", tail = "cubic-bezier(.3, .4, .6, 1)";
      const spin = look === "zzz" ? (Math.random() < 0.5 ? -1 : 1) * (120 + Math.random() * 200) : 0;
      const turn = (k: number) => (look === "zzz" ? ` rotate(${spin * k}deg)` : "");
      // pocket's beads pop up and fall back a little; the rest fly straight
      const lift = look === "pocket" ? -12 : 0, drop = look === "pocket" ? 16 : 0;
      frames = [
        { transform: `${at0} translate(0, 0)${turn(0)} scale(1)`, opacity: 1, easing: out },
        { transform: `${at0} translate(${dx * 0.78}px, ${dy * 0.78 + lift}px)${turn(0.7)} scale(.85)`, opacity: 1, offset: 0.5, easing: tail },
        { transform: `${at0} translate(${dx}px, ${dy + drop}px)${turn(1)} scale(${look === "zzz" ? 0.35 : 0.3})`, opacity: 0 },
      ];
      timing = { duration: (look === "zzz" ? 480 : 540) + Math.random() * 200, easing: "linear", fill: "forwards" };
    }
    const anim = p.animate(frames, timing);
    anim.onfinish = anim.oncancel = () => { p.remove(); live--; };
  }
}

/** A press that went through: the control springs back a little past its size and settles (in two hard steps on Dot
 *  Matrix). Pocket's keys already sink and spring, so they skip it. Run on the element, not by a class, since React
 *  rewrites a button's classes when it turns to Starting. */
export function spring(el: Element, big = 1.05) {
  if (calm()) return;
  const look = theme();
  if (look === "pocket" && el.matches(".btn, .ibtn")) return;
  el.animate([{ scale: "0.92" }, { scale: String(big), offset: 0.45 }, { scale: "1" }],
    { duration: look === "dot" ? 300 : 420, easing: look === "dot" ? "steps(2, jump-end)" : "cubic-bezier(.3, 1.6, .5, 1)" });
}

/** A game changed for the better (added to favourites, finished downloading or updating): wherever it shows on screen
 *  (its card, the spotlight, its row in the sidebar), that place pops and throws a few dots. */
export function cheer(id: string, tone: Tone = "done") {
  // after the change has drawn (the star tag exists by then); a timer, since frames don't run in a hidden window
  window.setTimeout(() => {
    const sel = CSS.escape(id);
    const places = document.querySelectorAll<HTMLElement>(`.view:not([data-under]) :is(.gcard, .spot, .ltile)[data-id="${sel}"], .side .ql[data-id="${sel}"]`);
    for (const el of places) {
      const t = (tone === "fav" && el.querySelector(".card-fav")) || el.querySelector(".card-cover, .spot-cover, .tile-b, .ql-art") || el;
      const r = t.getBoundingClientRect();
      if (!r.width || r.bottom < 0 || r.top > window.innerHeight || r.right < 0 || r.left > window.innerWidth) continue;
      if (!calm()) t.animate([{ scale: "1" }, { scale: "1.07", offset: 0.35 }, { scale: "1" }], { duration: 550, easing: theme() === "dot" ? "steps(2, jump-end)" : "cubic-bezier(.3, 1.6, .5, 1)" });
      burst(t, { tone, n: tone === "fav" ? 10 : 16, reach: tone === "fav" ? 40 : 70, ring: tone === "done" ? t : null });
    }
  }, 40);
}
