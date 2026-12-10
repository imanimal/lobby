// Puts the look from Settings on <html>: the theme, dark or light, the accent and motion. index.html paints the
// last one before the first frame from localStorage "lobby.paint", so the window never flashes another look.
import type { Settings } from "./api";

export const THEMES = [
  { id: "dot", name: "Dot Matrix", schemes: ["dark", "light", "system"], accents: ["", "amber", "cyan", "mono"] },
  { id: "zzz", name: "New Eridu", schemes: ["dark"], accents: ["", "lime", "cyan", "pink", "yellow"] },
  { id: "lobby", name: "Gradient", schemes: ["dark"], accents: [""] },
  { id: "pocket", name: "Pocket", schemes: ["dark", "light", "system"], accents: ["", "blue", "green", "pink", "gold"] },
] as const;

const light = () => matchMedia("(prefers-color-scheme: light)").matches;
const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
let last: Settings | null = null;

export function applyTheme(s: Settings) {
  last = s;
  const r = document.documentElement;
  const theme = THEMES.find((t) => t.id === s.theme) ?? THEMES[0];
  const want = (theme.schemes as readonly string[]).includes(s.scheme) ? s.scheme : theme.schemes[0];
  const scheme = want === "system" ? (light() ? "light" : "dark") : want;
  const motion = s.motion === "system" ? (reduced() ? "reduced" : "full") : s.motion;
  r.setAttribute("data-theme", theme.id);
  r.setAttribute("data-scheme", scheme);
  r.setAttribute("data-motion", motion);
  r.setAttribute("data-accent", s.accent || "");
  r.setAttribute("data-cards", s.cardSize || "m");
  try { localStorage.setItem("lobby.paint", JSON.stringify({ theme: theme.id, scheme, motion, accent: s.accent || "", cards: s.cardSize || "m" })); } catch { /* blocked */ }
}

// Windows' own dark/light and motion settings, for looks that follow them
matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => { if (last) applyTheme(last); });
matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", () => { if (last) applyTheme(last); });
