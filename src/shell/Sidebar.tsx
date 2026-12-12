// The sidebar, on every screen: the pages (Library, Downloads, Storage, Accounts, Settings), then quick launch with the
// games played last and your favourites, each with its cover. A click opens a game's page, double-click or its Play
// button starts it. Folds to icons with its button or Ctrl+B and remembers which; a narrow window folds it by itself.
import { useEffect, useMemo, useState } from "react";
import { artUrl, displayName, type Game } from "../lib/api";
import { recentGames } from "../lib/games";
import { closeLayer, go, isBase, play, pref, useBase, useLibrary, useRoute, useRunning, type View } from "../lib/store";
import { GameArt } from "../ui/GameArt";
import { Icon } from "../ui/Icon";
import { LazyImg } from "../ui/LazyImg";
import { menuHandler, type MenuEntry } from "../ui/ContextMenu";
import { goHome, openGame } from "../ui/transition";
import { armPlay } from "../ui/dblPlay";
import { fired } from "../ui/PlayButton";
import { gameMenu, libraryMenu } from "../screens/menus";
import { activeDownloads } from "../screens/Downloads";
import { VIEW_INFO } from "./names";
import { openSearch } from "./Palette";

export const sideFolded = pref("sideFolded", false);
export const toggleSide = () => sideFolded.set(!sideFolded.get());

const PAGES: View[] = ["library", "downloads", "storage", "accounts", "settings"];
const NARROW = "(max-width: 52rem)";

function useNarrow() {
  const [narrow, setNarrow] = useState(() => window.matchMedia(NARROW).matches);
  useEffect(() => {
    const m = window.matchMedia(NARROW);
    const on = () => setNarrow(m.matches);
    m.addEventListener("change", on);
    return () => m.removeEventListener("change", on);
  }, []);
  return narrow;
}

export function Sidebar() {
  const lib = useLibrary();
  const live = useRunning();
  const narrow = useNarrow();
  const folded = sideFolded.use() || narrow;
  // drawers and the pages beside it read the width from the root, since drawers draw outside the app
  useEffect(() => {
    document.documentElement.dataset.side = folded ? "folded" : "open";
    return () => { delete document.documentElement.dataset.side; };
  }, [folded]);

  const games = lib?.games ?? [];
  const recent = useMemo(() => recentGames(games, 6, live), [games, live]);
  const favs = useMemo(() => games.filter((g) => g.user.favorite && g.installed && !g.user.hidden && !recent.includes(g)).slice(0, 5), [games, recent]);
  const foldItem: MenuEntry = !narrow && { label: folded ? "Expand the sidebar" : "Collapse the sidebar", icon: "sidebar", keys: "Ctrl+B", onClick: toggleSide };

  return (
    <aside className="side" aria-label="Sidebar" data-folded={folded ? "" : undefined} onContextMenu={menuHandler(() => [foldItem])}>
      <Pages folded={folded} foldItem={foldItem} />
      <div className="side-ql" role="list" aria-label="Quick launch">
        {recent.length > 0 && <h3 className="side-h" role="presentation"><span>Recent</span></h3>}
        {recent.map((g) => <Quick key={g.id} g={g} folded={folded} run={live.some((r) => r.id === g.id)} />)}
        {favs.length > 0 && <h3 className="side-h" role="presentation"><span>Favourites</span></h3>}
        {favs.map((g) => <Quick key={g.id} g={g} folded={folded} run={live.some((r) => r.id === g.id)} />)}
      </div>
      {!narrow && (
        <button type="button" className="side-fold" onClick={toggleSide} aria-expanded={!folded}
          title={folded ? "Expand the sidebar (Ctrl+B)" : "Collapse the sidebar (Ctrl+B)"}>
          <Icon name={folded ? "expand" : "collapse"} /><span className="side-t">Collapse</span>
        </button>
      )}
    </aside>
  );
}

function Pages({ folded, foldItem }: { folded: boolean; foldItem: MenuEntry }) {
  const route = useRoute();
  const base = useBase();
  const lib = useLibrary();
  const games = lib?.games ?? [];
  const dl = activeDownloads(games).length;
  const updates = games.filter((g) => g.status?.state === "update").length;
  const layer = isBase(route) ? null : route.view;
  const open = (v: View) => {
    if (v === "library") { if (layer) closeLayer(); if (base.view === "game") goHome(); return; }
    if (layer === v) closeLayer(); else go(v);
  };
  return (
    <nav className="side-nav" aria-label="Pages">
      <button type="button" className="nv nv-find" onClick={() => openSearch()} title="Search games, screens, settings, and things to do (Ctrl+K or /)" aria-label={folded ? "Search" : undefined}
        onContextMenu={menuHandler(() => [{ label: "Search", icon: "search", keys: "Ctrl+K", onClick: () => openSearch() }, "-", foldItem])}>
        <Icon name="search" /><span className="side-t">Search</span><kbd className="kbd">Ctrl K</kbd>
      </button>
      {PAGES.map((v, i) => {
        // Library lights up on home only: on a game's page the game's own row is the lit one
        const on = v === "library" ? !layer && base.view === "library" : layer === v;
        const badge = v === "downloads" ? (dl ? { n: dl, tone: "run", say: `${dl} downloading` } : updates ? { n: updates, tone: "warn", say: `${updates} with an update waiting` } : null) : null;
        const label = VIEW_INFO[v].label;
        return (
          <button key={v} type="button" className={`nv${on ? " on" : ""}`} aria-current={on ? "page" : undefined} onClick={() => open(v)}
            title={`${label} (Ctrl+${i + 1})${badge ? `. ${badge.say}` : ""}`} aria-label={folded ? label : undefined}
            onContextMenu={menuHandler(() => [
              { label: on && v !== "library" ? `Close ${label}` : `Open ${label}`, icon: VIEW_INFO[v].icon, keys: `Ctrl+${i + 1}`, onClick: () => open(v) },
              ...(v === "library" ? ["-" as const, ...libraryMenu().slice(1)] : []),
              "-",
              foldItem,
            ])}>
            <Icon name={VIEW_INFO[v].icon} /><span className="side-t">{label}</span>
            {badge && <span className={`nv-b t-${badge.tone}`}>{badge.n}</span>}
          </button>
        );
      })}
    </nav>
  );
}

function Quick({ g, folded, run }: { g: Game; folded: boolean; run: boolean }) {
  const base = useBase();
  const on = base.view === "game" && base.id === g.id;
  const name = displayName(g);
  return (
    <div role="listitem" data-id={g.id} className={`ql${on ? " on" : ""}${run ? " running" : ""}`} onContextMenu={menuHandler(() => gameMenu(g))}>
      <button type="button" className="ql-b" aria-current={on ? "page" : undefined} onClick={(e) => { armPlay(g, e); if (!on) openGame(g); }}
        title={run ? `${name} is running` : `${name}. Click to open, double-click to play`} aria-label={folded ? name : undefined}>
        <span className="ql-art">
          <LazyImg key={`${g.id}-${g.artRev}`} src={artUrl("cover", g.id, g.artRev)} alt="" fallback={<GameArt g={g} kind="icon" />} />
        </span>
        <span className="side-t">{name}</span>
        {run && <span className="live-dot" aria-label="Playing" />}
      </button>
      {!folded && !run && g.installed && (
        <button type="button" className="ql-play" aria-label={`Play ${name}`} title={`Play ${name}`} tabIndex={-1}
          onClick={(e) => { void play(g); fired(e, { n: 10, reach: 40 }); }}>
          <Icon name="play" />
        </button>
      )}
    </div>
  );
}
