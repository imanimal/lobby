// A game's colours, read from a tiny copy of its cover: a dark base, its strongest colour, and a second one. The
// Lobby theme paints its moving background and its small coloured details with them. Each game is read once per
// art version and remembered.
import { artUrl, displayName, type Game } from "./api";
import { nameHue } from "../ui/GameArt";

export interface Palette { base: string; vivid: string; soft: string }

/** Before any game is known: warm graphite. */
export const PLAIN: Palette = { base: "#121013", vivid: "#6f665f", soft: "#2f2a33" };

const KEY = "lobby.palettes";
let saved: Record<string, Palette> = (() => { try { return JSON.parse(localStorage.getItem(KEY) || "{}") as Record<string, Palette>; } catch { return {}; } })();
const reading = new Map<string, Promise<Palette>>();
const keyOf = (g: Game) => `${g.id}@${g.artRev}:${g.user.art.cover ?? ""}`;

export const knownPalette = (g: Game): Palette | null => saved[keyOf(g)] ?? null;

export function readPalette(g: Game): Promise<Palette> {
  const k = keyOf(g);
  const have = saved[k];
  if (have) return Promise.resolve(have);
  let p = reading.get(k);
  if (!p) {
    p = fromArt(artUrl("cover", g.id, g.artRev))
      .catch(() => fromArt(artUrl("hero", g.id, g.artRev)))
      .catch(() => fromHue(nameHue(displayName(g))))
      .then((pal) => {
        saved[k] = pal;
        const keys = Object.keys(saved);
        if (keys.length > 500) for (const old of keys.slice(0, keys.length - 500)) delete saved[old];
        try { localStorage.setItem(KEY, JSON.stringify(saved)); } catch { /* full: kept for this run */ }
        return pal;
      });
    reading.set(k, p);
  }
  return p;
}

async function fromArt(url: string): Promise<Palette> {
  const im = new Image();
  im.crossOrigin = "anonymous";
  im.src = url;
  await im.decode();
  const w = 24, h = 36;
  const c = document.createElement("canvas");
  c.width = w; c.height = h;
  const ctx = c.getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error("no canvas");
  ctx.drawImage(im, 0, 0, w, h);
  return pick(ctx.getImageData(0, 0, w, h).data);
}

function fromHue(h: number): Palette {
  return { base: hex(h, 0.35, 0.08), vivid: hex(h, 0.6, 0.52), soft: hex((h + 32) % 360, 0.42, 0.3) };
}

/** The strongest hue (saturated mid tones count most), a second hue well apart from it, and the dark parts' tone. */
function pick(d: Uint8ClampedArray): Palette {
  const bins = Array.from({ length: 18 }, () => ({ w: 0, r: 0, g: 0, b: 0 }));
  const dark = { r: 0, g: 0, b: 0, n: 0 };
  let n = 0;
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3]! < 200) continue;
    const r = d[i]!, g = d[i + 1]!, b = d[i + 2]!;
    const [hh, s, l] = hsl(r, g, b);
    n++;
    if (l < 0.3) { dark.r += r; dark.g += g; dark.b += b; dark.n++; }
    if (s < 0.2 || l < 0.14 || l > 0.86) continue;
    const wt = s * (1 - Math.abs(l - 0.5) * 1.4);
    const bin = bins[Math.floor(hh / 20) % 18]!;
    bin.w += wt; bin.r += r * wt; bin.g += g * wt; bin.b += b * wt;
  }
  if (!n) throw new Error("empty art");
  const ranked = bins.map((b, i) => ({ ...b, i })).filter((b) => b.w > 0).sort((a, b) => b.w - a.w);
  const top = ranked[0];
  const baseOf = (hue: number, sat: number) => {
    if (!dark.n) return hex(hue, Math.min(sat, 0.4), 0.08);
    const [dh, ds] = hsl(dark.r / dark.n, dark.g / dark.n, dark.b / dark.n);
    return ds < 0.12 ? hex(hue, Math.min(sat * 0.5, 0.3), 0.08) : hex(dh, Math.min(ds, 0.45), 0.08);
  };
  // grey art: greys, with a little of whatever tone the dark parts have
  if (!top || top.w < n * 0.02) return { base: baseOf(30, 0.1), vivid: "#8a8789", soft: "#343236" };
  const [vh, vs, vl] = hsl(top.r / top.w, top.g / top.w, top.b / top.w);
  const vivid = hex(vh, clamp(vs, 0.5, 0.9), clamp(vl, 0.48, 0.6));
  const apart = ranked.slice(1).find((b) => hueGap(b.i * 20 + 10, vh) >= 40 && b.w >= top.w * 0.15);
  let soft: string;
  if (apart) {
    const [sh, ss] = hsl(apart.r / apart.w, apart.g / apart.w, apart.b / apart.w);
    soft = hex(sh, clamp(ss * 0.85, 0.3, 0.7), 0.32);
  } else soft = hex((vh + 28) % 360, clamp(vs * 0.6, 0.25, 0.6), 0.28);
  return { base: baseOf(vh, vs), vivid, soft };
}

const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x));
const hueGap = (a: number, b: number) => { const d = Math.abs(a - b) % 360; return d > 180 ? 360 - d : d; };

function hsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, s, l];
}

function hex(h: number, s: number, l: number): string {
  const a = s * Math.min(l, 1 - l);
  const f = (k: number) => { const x = (k + h / 30) % 12; return l - a * Math.max(-1, Math.min(x - 3, 9 - x, 1)); };
  return `#${[f(0), f(8), f(4)].map((v) => Math.round(v * 255).toString(16).padStart(2, "0")).join("")}`;
}

/** A colour part way from `a` to `b` (both #rrggbb). */
export function mix(a: string, b: string, t: number): string {
  const pa = parseInt(a.slice(1), 16), pb = parseInt(b.slice(1), 16);
  const ch = (shift: number) => Math.round(((pa >> shift) & 255) + ((((pb >> shift) & 255) - ((pa >> shift) & 255)) * t));
  return `#${[16, 8, 0].map((s) => ch(s).toString(16).padStart(2, "0")).join("")}`;
}
