// The Lobby theme's backdrop: a slow moving gradient in the colours of the game in front (the open one, the one the
// pointer rests on, or the one played last), with grain over it. It holds still while a game runs or starts, while
// Lobby is hidden or in the background, and with motion off. Settings can turn the movement off for good: it's a
// WebGL canvas, and a few PCs draw those black. Still, it's the same colours in plain CSS.
import { Component, lazy, Suspense, useEffect, useRef, useState, type ReactNode } from "react";
import type { Game } from "../lib/api";
import { cell, launching, useLibrary, useRoute, useRunning, useSettings } from "../lib/store";
import { knownPalette, mix, PLAIN, readPalette, type Palette } from "../lib/palette";
import { recentGames } from "../lib/games";

const Gradient = lazy(() => import("./Gradient"));

/** The game the pointer rests on; the window takes its colours. */
export const featured = cell<string | null>(null);

/** The game whose colours the window wears. */
export function useStageGame(): Game | null {
  const lib = useLibrary();
  const route = useRoute();
  const f = featured.use();
  const live = useRunning();
  const games = lib?.games ?? [];
  const byId = (id: string | null | undefined) => (id ? games.find((x) => x.id === id) : undefined);
  return byId(route.view === "game" ? route.id : null) ?? byId(f) ?? recentGames(games, 1, live)[0] ?? null;
}

export function usePalette(g: Game | null): Palette {
  const [pal, setPal] = useState<Palette>(() => (g && knownPalette(g)) || PLAIN);
  useEffect(() => {
    if (!g) { setPal(PLAIN); return; }
    const have = knownPalette(g);
    if (have) { setPal(have); return; }
    let live = true;
    void readPalette(g).then((p) => { if (live) setPal(p); });
    return () => { live = false; };
  }, [g?.id, g?.artRev, g?.user.art.cover]); // eslint-disable-line react-hooks/exhaustive-deps
  return pal;
}

const reducedQuery = matchMedia("(prefers-reduced-motion: reduce)");
export function useMotionOn(): boolean {
  const s = useSettings();
  const [sys, setSys] = useState(!reducedQuery.matches);
  useEffect(() => {
    const f = () => setSys(!reducedQuery.matches);
    reducedQuery.addEventListener("change", f);
    return () => reducedQuery.removeEventListener("change", f);
  }, []);
  return s?.motion === "full" || (s?.motion !== "reduced" && sys);
}

/** True while nobody is looking or a game needs the graphics card. */
function useStill(): boolean {
  const run = useRunning().length > 0;
  const starting = !!launching.use();
  const [away, setAway] = useState(() => document.hidden || !document.hasFocus());
  useEffect(() => {
    const f = () => setAway(document.hidden || !document.hasFocus());
    window.addEventListener("focus", f);
    window.addEventListener("blur", f);
    document.addEventListener("visibilitychange", f);
    return () => { window.removeEventListener("focus", f); window.removeEventListener("blur", f); document.removeEventListener("visibilitychange", f); };
  }, []);
  return run || starting || away;
}

/** Eases from the colours shown to `to` over `ms`. */
function useTween(to: Palette, ms: number): Palette {
  const [cur, setCur] = useState(to);
  const at = useRef(to);
  useEffect(() => {
    if (ms <= 0) { at.current = to; setCur(to); return; }
    const from = at.current;
    const t0 = performance.now();
    let raf = 0;
    const step = (t: number) => {
      const k = Math.min(1, (t - t0) / ms);
      const e = 1 - (1 - k) ** 3;
      const p = { base: mix(from.base, to.base, e), vivid: mix(from.vivid, to.vivid, e), soft: mix(from.soft, to.soft, e) };
      at.current = p;
      setCur(p);
      if (k < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [to.base, to.vivid, to.soft, ms]); // eslint-disable-line react-hooks/exhaustive-deps
  return cur;
}

class Boundary extends Component<{ onFail: () => void; children: ReactNode }, { bad: boolean }> {
  state = { bad: false };
  static getDerivedStateFromError() { return { bad: true }; }
  componentDidCatch() { this.props.onFail(); }
  render() { return this.state.bad ? null : this.props.children; }
}

const webgl = typeof WebGL2RenderingContext !== "undefined" || typeof WebGLRenderingContext !== "undefined";

export function Stage() {
  const s = useSettings();
  const pal = usePalette(useStageGame());
  const motion = useMotionOn();
  const still = useStill();
  const [broken, setBroken] = useState(false);
  const shown = useTween(pal, motion ? 1400 : 0);
  // every theme gets the colours for its small details; the still background eases between them by itself
  useEffect(() => {
    const r = document.documentElement.style;
    r.setProperty("--g-base", pal.base);
    r.setProperty("--g-vivid", pal.vivid);
    r.setProperty("--g-soft", pal.soft);
  }, [pal]);
  if (!s || s.theme !== "lobby") return null;
  const moving = s.movingBackground && motion && webgl && !broken;
  return (
    <div className="stage" aria-hidden="true">
      <div className="stage-still" />
      {moving && (
        <Boundary onFail={() => setBroken(true)}>
          <Suspense fallback={null}><Gradient pal={shown} still={still} onLost={() => setBroken(true)} /></Suspense>
        </Boundary>
      )}
      <div className="stage-shade" />
      <div className="stage-grain" />
    </div>
  );
}
