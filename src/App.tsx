// The window: the backdrop, the bar across the top, the sidebar (the pages and quick launch), home (or a game's page
// over it), and what opens over those: Downloads, Storage, Accounts, and Settings slide in beside the sidebar; menus,
// dialogs, toasts, and the launch screen float above. Keys: typing anywhere (or Ctrl+K) finds a game, Ctrl+1 to
// Ctrl+5 open the pages, Ctrl+B folds the sidebar, Esc, Alt+Left, and the mouse's back button go back.
import { useEffect, useMemo, useRef, useState, type UIEvent } from "react";
import { closeLayer, forward, go, isBase, library, saveSettings, update, useBase, useLibrary, useRoute, useSettings, type View } from "./lib/store";
import { displayName } from "./lib/api";
import { recentGames } from "./lib/games";
import { TopBar } from "./shell/TopBar";
import { Sidebar, toggleSide } from "./shell/Sidebar";
import { LaunchOverlay } from "./shell/LaunchOverlay";
import { VIEW_INFO } from "./shell/names";
import { Stage } from "./ui/Stage";
import { Backdrop } from "./ui/Deco";
import { Drawer } from "./ui/kit";
import { Toasts, toast } from "./ui/toast";
import { ContextMenuHost } from "./ui/ContextMenu";
import { goBack } from "./ui/transition";
import { listenForPictures } from "./ui/artDrop";
import { listenForDoublePlay } from "./ui/dblPlay";
import { cheer } from "./ui/fx";
import { DialogHost, Welcome } from "./screens/dialogs";
import { Home } from "./screens/Home";
import { GamePage } from "./screens/GamePage";
import { GroupPage } from "./screens/GroupPage";
import { isGroupKey } from "./lib/games";
import { Downloads } from "./screens/Downloads";
import { Storage } from "./screens/Storage";
import { Accounts } from "./screens/Accounts";
import { Settings } from "./screens/Settings";

const PAGES: View[] = ["library", "downloads", "storage", "accounts", "settings"];
/** States a game leaves when a download, an install, or an update is done. */
const BUSY = new Set(["downloading", "installing", "update", "queued", "verifying"]);
const typing = (t: EventTarget | null) => t instanceof HTMLElement && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));

export function App() {
  const route = useRoute();
  const base = useBase();
  const lib = useLibrary();
  const s = useSettings();
  const up = update.use();
  const names = useMemo(() => recentGames(lib?.games ?? [], 6).map(displayName), [lib]);
  const [welcome, setWelcome] = useState(false);
  useEffect(() => { if (s && !s.firstRunDone) setWelcome(true); }, [s?.firstRunDone]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => listenForPictures(), []);
  useEffect(() => listenForDoublePlay(), []);
  // a download, install, or update that finishes gets a small cheer wherever the game shows
  useEffect(() => {
    let was = new Map((library.get()?.games ?? []).map((g) => [g.id, g] as const));
    return library.sub(() => {
      const now = library.get()?.games ?? [];
      for (const g of now) {
        const o = was.get(g.id);
        if (o && ((BUSY.has(o.status?.state ?? "") && !g.status) || (!o.installed && g.installed))) cheer(g.id);
      }
      was = new Map(now.map((g) => [g.id, g] as const));
    });
  }, []);

  useEffect(() => {
    if (!up) return;
    toast(`nogames ${up.version} is ready.`, "info", { label: "Settings", run: () => go("settings") }, undefined, { keep: true });
  }, [up?.version]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const find = () => { const f = document.getElementById("find") as HTMLInputElement | null; f?.focus(); return f; };
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const layer = !!document.querySelector(".overlay");
      if ((e.ctrlKey && e.key.toLowerCase() === "k") || (e.key === "/" && !typing(e.target))) { e.preventDefault(); find()?.select(); return; }
      if (e.ctrlKey && !e.altKey && /^[1-5]$/.test(e.key)) { e.preventDefault(); go(PAGES[Number(e.key) - 1]!); return; }
      if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "b" && !typing(e.target)) { e.preventDefault(); toggleSide(); return; }
      if (e.altKey && e.key === "ArrowLeft") { e.preventDefault(); goBack(); return; }
      if (e.altKey && e.key === "ArrowRight") { e.preventDefault(); forward(); return; }
      if (e.key === "Escape" && route.view === "game" && !layer) { goBack(); return; }
      // typing a letter anywhere starts a search; the letter lands in the box
      if (!typing(e.target) && !layer && !e.ctrlKey && !e.altKey && !e.metaKey && e.key.length === 1 && /\S/.test(e.key)) find();
    };
    const mouse = (e: MouseEvent) => { if (e.button === 3) { e.preventDefault(); goBack(); } else if (e.button === 4) { e.preventDefault(); forward(); } };
    window.addEventListener("keydown", key);
    window.addEventListener("mouseup", mouse);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("mouseup", mouse); };
  }, [route.view]);

  const layer = isBase(route) ? null : route.view;
  const gameOpen = base.view === "game" && !!base.id;
  // the top bar turns to glass once the page under it scrolls, and the backdrop steps back deeper down
  const homeRef = useRef<HTMLElement>(null);
  const gameRef = useRef<HTMLElement>(null);
  const scrolled = (y: number) => {
    const r = document.documentElement;
    r.toggleAttribute("data-scrolled", y > 4);
    r.toggleAttribute("data-deep", y > window.innerHeight * 0.4);
  };
  const onScroll = (e: UIEvent<HTMLElement>) => scrolled(e.currentTarget.scrollTop);
  useEffect(() => { scrolled((gameOpen ? gameRef.current : homeRef.current)?.scrollTop ?? 0); }, [gameOpen, base.id]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="app">
      <Stage />
      {s?.theme === "zzz" && <Backdrop names={names} />}
      <TopBar />
      <main className="view view-home" ref={homeRef} onScroll={onScroll} inert={gameOpen} data-under={gameOpen ? "" : undefined}>
        <Home />
      </main>
      <Sidebar />
      {gameOpen && (
        <main className="view view-game" key={base.id} ref={gameRef} onScroll={onScroll}>
          {isGroupKey(base.id) ? <GroupPage id={base.id!} /> : <GamePage id={base.id} tab={base.tab} />}
        </main>
      )}
      {layer && (
        <Drawer key={layer} title={VIEW_INFO[layer].label} onClose={closeLayer} width="min(54rem, calc(100vw - 2rem))" className={`drawer-page drawer-${layer}`}>
          {layer === "downloads" && <Downloads />}
          {layer === "storage" && <Storage />}
          {layer === "accounts" && <Accounts />}
          {layer === "settings" && <Settings />}
        </Drawer>
      )}
      <LaunchOverlay />
      <DialogHost />
      <Toasts />
      <ContextMenuHost />
      {welcome && <Welcome onDone={() => { setWelcome(false); void saveSettings({ firstRunDone: true }); }} />}
    </div>
  );
}
