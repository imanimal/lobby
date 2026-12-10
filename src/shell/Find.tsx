// The finder: Ctrl+K, or start typing anywhere. Type a few letters of a game, Enter plays it, Shift+Enter opens its
// page. Pages are in it too ("stor" finds Storage).
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { displayName, sourceName, type Game } from "../lib/api";
import { cell, go, library, play, type View } from "../lib/store";
import { Icon } from "../ui/Icon";
import { GameArt } from "../ui/GameArt";
import { VIEW_INFO } from "./names";

const state = cell<{ open: boolean; seed: string }>({ open: false, seed: "" });
export const openFind = (seed = "") => state.set({ open: true, seed });
const close = () => state.set({ open: false, seed: "" });

/** How well `q` matches `name`: word starts beat letters inside words; 0 is no match. */
export function score(name: string, q: string): number {
  const n = name.toLowerCase();
  const s = q.toLowerCase().trim();
  if (!s) return 1;
  if (n.startsWith(s)) return 100;
  const words = n.split(/[^a-z0-9]+/).filter(Boolean);
  if (words.some((w) => w.startsWith(s))) return 80;
  // initials: "bg3" finds Baldur's Gate 3, "hsr" Honkai: Star Rail
  const initials = words.map((w) => (/^\d+$/.test(w) ? w : w[0])).join("");
  if (initials.startsWith(s)) return 70;
  if (n.includes(s)) return 50;
  // letters in order
  let i = 0;
  for (const c of n) if (c === s[i]) i++;
  return i === s.length ? 10 : 0;
}

type Hit = { kind: "game"; g: Game; s: number } | { kind: "page"; v: View; s: number };

export function Find() {
  const { open, seed } = state.use();
  if (!open) return null;
  return <FindBox seed={seed} />;
}

function FindBox({ seed }: { seed: string }) {
  const [q, setQ] = useState(seed);
  const [at, setAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const lib = library.use();
  useEffect(() => { input.current?.focus(); }, []);
  const hits = useMemo<Hit[]>(() => {
    const games = (lib?.games ?? []).map((g) => ({ kind: "game" as const, g, s: score(displayName(g), q) + (g.installed ? 5 : 0) + (q ? 0 : (g.lastPlayed ?? 0) / 1e10) }))
      .filter((h) => h.s > (q ? 5 : 0)).sort((a, b) => b.s - a.s || (b.g.lastPlayed ?? 0) - (a.g.lastPlayed ?? 0)).slice(0, q ? 12 : 8);
    const pages = q ? (["library", "downloads", "storage", "accounts", "settings"] as const).map((v) => ({ kind: "page" as const, v, s: score(VIEW_INFO[v].label, q) })).filter((h) => h.s >= 50) : [];
    return [...games, ...pages];
  }, [lib, q]);
  useEffect(() => setAt(0), [q]);
  useEffect(() => { list.current?.querySelector(".find-i.on")?.scrollIntoView({ block: "nearest" }); }, [at]);
  const pick = (h: Hit | undefined, page: boolean) => {
    if (!h) return;
    close();
    if (h.kind === "page") go(h.v);
    else if (page || !h.g.installed) go({ view: "game", id: h.g.id });
    else void play(h.g);
  };
  return createPortal(
    <div className="overlay find-ov" onMouseDown={(e) => { if (e.target === e.currentTarget) close(); }}>
      <div className="find" role="dialog" aria-label="Find a game">
        <label className="find-q">
          <Icon name="search" />
          <input ref={input} value={q} onChange={(e) => setQ(e.target.value)} placeholder="Find a game or a page" spellCheck={false}
            onKeyDown={(e) => {
              if (e.key === "Escape") { e.preventDefault(); close(); }
              else if (e.key === "ArrowDown") { e.preventDefault(); setAt((a) => Math.min(hits.length - 1, a + 1)); }
              else if (e.key === "ArrowUp") { e.preventDefault(); setAt((a) => Math.max(0, a - 1)); }
              else if (e.key === "Enter") { e.preventDefault(); pick(hits[at], e.shiftKey); }
            }} />
          <kbd className="kbd">Esc</kbd>
        </label>
        <div className="find-list" ref={list} role="listbox">
          {hits.length === 0 && <p className="find-none">Nothing called that. Add it from the library's Add games.</p>}
          {hits.map((h, i) => h.kind === "game" ? (
            <button key={h.g.id} type="button" role="option" aria-selected={i === at} className={`find-i${i === at ? " on" : ""}`}
              onMouseMove={() => setAt(i)} onClick={(e) => pick(h, e.shiftKey)}>
              <span className="find-ico"><GameArt g={h.g} kind="icon" /></span>
              <span className="find-t">{displayName(h.g)}</span>
              <span className="find-s">{h.g.installed ? sourceName(h.g.source) : "Not installed"}</span>
              <span className="find-k">{i === at ? (h.g.installed ? "Enter plays · Shift+Enter opens" : "Enter opens") : ""}</span>
            </button>
          ) : (
            <button key={h.v} type="button" role="option" aria-selected={i === at} className={`find-i${i === at ? " on" : ""}`}
              onMouseMove={() => setAt(i)} onClick={() => pick(h, true)}>
              <span className="find-ico"><Icon name={VIEW_INFO[h.v].icon} /></span>
              <span className="find-t">{VIEW_INFO[h.v].label}</span>
              <span className="find-s">Page</span>
              <span className="find-k" />
            </button>
          ))}
        </div>
      </div>
    </div>,
    document.body,
  );
}
