// The title bar: Back and Forward, where you are, the search box (Ctrl+K, or just start typing), what's running and
// the window keys. The empty parts drag the window; a double-click there maximises it.
import { Icon } from "../ui/Icon";
import { Glyphs } from "../ui/Deco";
import { openMenu, type MenuEntry } from "../ui/ContextMenu";
import { windowAction } from "../lib/tauri";
import { displayName } from "../lib/api";
import { back, forward, go, useLibrary, useNav, useRoute, useRunning, gameById, rescan, rescanning } from "../lib/store";
import { VIEW_INFO } from "./names";
import { openFind } from "./Find";
import { gameMenu } from "../screens/menus";

export function Titlebar() {
  const nav = useNav();
  const route = useRoute();
  const lib = useLibrary();
  const run = useRunning();
  const busy = rescanning.use();
  const game = route.view === "game" && route.id ? lib?.games.find((g) => g.id === route.id) : null;
  const playing = run.map((r) => gameById(r.id)).filter(Boolean);
  const viewMenu = (): MenuEntry[] => (["library", "downloads", "storage", "accounts", "settings"] as const).map((v) => ({ label: VIEW_INFO[v].label, icon: VIEW_INFO[v].icon, checked: route.view === v, onClick: () => go(v) }));
  const crumbView = route.view === "game" ? "library" : route.view;

  return (
    <header className="titlebar" data-tauri-drag-region onDoubleClick={(e) => { if (e.target === e.currentTarget || (e.target as HTMLElement).matches(".tb-side, .sp")) void windowAction("toggleMaximize"); }}>
      <div className="tb-side tb-l" data-tauri-drag-region>
        <span className="brand" data-tauri-drag-region title="Lobby"><span className="brand-mark" aria-hidden="true" /></span>
        <span className="tb-nav">
          <button type="button" className="tb-k" disabled={!nav.back} aria-label="Back" title="Back (Alt+Left, mouse button 4)" onClick={back}><Icon name="left" /></button>
          <button type="button" className="tb-k" disabled={!nav.forward} aria-label="Forward" title="Forward (Alt+Right, mouse button 5)" onClick={forward}><Icon name="right" /></button>
        </span>
        <nav className="crumb" aria-label="Where you are" data-tauri-drag-region>
          <span className="crumb-part" style={game ? { flexShrink: 4 } : { flexShrink: 0.25, minWidth: "4.5rem" }}>
            <button type="button" className={`crumb-b${game ? "" : " crumb-view"}`} aria-current={game ? undefined : "page"} onClick={() => go(crumbView)}
              title={game ? `Go to ${VIEW_INFO[crumbView].label}` : VIEW_INFO[crumbView].label} onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, viewMenu()); }}>
              <span className="crumb-t">{VIEW_INFO[crumbView].label}</span>
            </button>
            <button type="button" className="crumb-sep crumb-sep-b" aria-label="Other pages" title="Other pages" aria-haspopup="menu"
              onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu({ x: r.left, y: r.bottom + 4 }, viewMenu()); }}>
              <Icon name={game ? "chevron" : "down"} />
            </button>
          </span>
          {game && (
            <span className="crumb-part" style={{ flexShrink: 0.25, minWidth: "4.5rem" }}>
              <button type="button" className="crumb-b crumb-view" aria-current="page" title={`${displayName(game)}. Right-click for more`}
                onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(game)); }}>
                <span className="crumb-t">{displayName(game)}</span>
              </button>
            </span>
          )}
        </nav>
        <span className="sp" data-tauri-drag-region><Glyphs run /></span>
      </div>

      <button type="button" className="tb-search intro" onClick={() => openFind()} title="Find a game and play it (Ctrl+K, or just start typing)">
        <Icon name="search" /><span className="tb-search-t">Find a game</span><kbd className="kbd">Ctrl K</kbd>
      </button>

      <div className="tb-side tb-r" data-tauri-drag-region>
        {playing.length > 0 && (
          <button type="button" className="tb-playing" title={`Playing ${playing.map((g) => displayName(g!)).join(", ")}`}
            onClick={() => go({ view: "game", id: playing[0]!.id })}>
            <span className="tb-playing-dot" aria-hidden="true" />
            <span className="tb-playing-t">{playing.length === 1 ? displayName(playing[0]!) : `${playing.length} running`}</span>
          </button>
        )}
        <span className="tb-nav">
          <button type="button" className="tb-k" aria-label="Look for games again" disabled={busy}
            title={busy ? "Looking through every launcher" : "Look for games again: reads every launcher, Steam account, and shortcut"} onClick={() => void rescan()}>
            <Icon name="refresh" className={busy ? "spin-i" : undefined} />
          </button>
        </span>
        <span className="winkeys">
          <button type="button" className="wk" aria-label="Minimise" title="Minimise" onClick={() => void windowAction("minimize")}><Icon name="minus" /></button>
          <button type="button" className="wk" aria-label="Maximise" title="Maximise" onClick={() => void windowAction("toggleMaximize")}><Icon name="max" /></button>
          <button type="button" className="wk wk-x" aria-label="Close" title="Close (Lobby keeps running in the tray)" onClick={() => void windowAction("close")}><Icon name="x" /></button>
        </span>
      </div>
    </header>
  );
}
