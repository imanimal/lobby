// The window: title bar, sidebar, the open page, and what floats over them (menus, toasts, dialogs, the finder, the
// launch screen). Keys: Ctrl+K or typing finds a game, Ctrl+1 to Ctrl+5 open the pages, Ctrl+B folds the sidebar,
// Alt+Left and Alt+Right (and the mouse's side buttons) go back and forward.
import { useEffect, useMemo, useRef, useState } from "react";
import { back, forward, go, saveSettings, useLibrary, useRoute, useSettings, update } from "./lib/store";
import { Titlebar } from "./shell/Titlebar";
import { Sidebar, recentGames, sideFolded, toggleSide } from "./shell/Sidebar";
import { Find, openFind } from "./shell/Find";
import { LaunchOverlay } from "./shell/LaunchOverlay";
import { Backdrop } from "./ui/Deco";
import { Toasts, toast } from "./ui/toast";
import { ContextMenuHost } from "./ui/ContextMenu";
import { DialogHost, Welcome } from "./screens/dialogs";
import { Library } from "./screens/Library";
import { GamePage } from "./screens/GamePage";
import { Downloads } from "./screens/Downloads";
import { Storage } from "./screens/Storage";
import { Accounts } from "./screens/Accounts";
import { Settings } from "./screens/Settings";
import { displayName } from "./lib/api";

const PAGES = ["library", "downloads", "storage", "accounts", "settings"] as const;

export function App() {
  const route = useRoute();
  const lib = useLibrary();
  const folded = sideFolded.use();
  const s = useSettings();
  const up = update.use();
  const view = useRef<HTMLElement>(null);
  const names = useMemo(() => recentGames(lib?.games ?? [], 6).map(displayName), [lib]);
  const [welcome, setWelcome] = useState(false);
  useEffect(() => { if (s && !s.firstRunDone) setWelcome(true); }, [s?.firstRunDone]); // eslint-disable-line react-hooks/exhaustive-deps

  // each page opens at its top
  useEffect(() => { view.current?.scrollTo({ top: 0 }); }, [route.view, route.id]);

  useEffect(() => {
    if (!up) return;
    toast(`Lobby ${up.version} is ready.`, "info", { label: "Settings", run: () => go("settings") }, undefined, { keep: true });
  }, [up?.version]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const typing = (t: EventTarget | null) => t instanceof HTMLElement && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      if ((e.ctrlKey && e.key.toLowerCase() === "k") || (e.key === "/" && !typing(e.target))) { e.preventDefault(); openFind(); return; }
      if (e.ctrlKey && !e.altKey && /^[1-5]$/.test(e.key)) { e.preventDefault(); go(PAGES[Number(e.key) - 1]!); return; }
      if (e.ctrlKey && e.key.toLowerCase() === "b") { e.preventDefault(); toggleSide(); return; }
      if (e.altKey && e.key === "ArrowLeft") { e.preventDefault(); back(); return; }
      if (e.altKey && e.key === "ArrowRight") { e.preventDefault(); forward(); return; }
      if (e.key === "Escape" && route.view === "game" && !document.querySelector(".overlay")) { back(); return; }
      // typing a letter anywhere starts a search
      if (!typing(e.target) && !e.ctrlKey && !e.altKey && !e.metaKey && e.key.length === 1 && /\S/.test(e.key) && !document.querySelector(".overlay")) { e.preventDefault(); openFind(e.key); }
    };
    const mouse = (e: MouseEvent) => { if (e.button === 3) { e.preventDefault(); back(); } else if (e.button === 4) { e.preventDefault(); forward(); } };
    window.addEventListener("keydown", key);
    window.addEventListener("mouseup", mouse);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("mouseup", mouse); };
  }, [route.view]);

  return (
    <div className="app" data-side={folded ? "rail" : ""}>
      <Backdrop names={names} />
      <Titlebar />
      <Sidebar />
      <main className="view" ref={view} key={`${route.view}:${route.id ?? ""}`}>
        {route.view === "library" && <Library />}
        {route.view === "game" && <GamePage />}
        {route.view === "downloads" && <Downloads />}
        {route.view === "storage" && <Storage />}
        {route.view === "accounts" && <Accounts />}
        {route.view === "settings" && <Settings />}
      </main>
      <LaunchOverlay />
      <Find />
      <DialogHost />
      <Toasts />
      <ContextMenuHost />
      {welcome && <Welcome onDone={() => { setWelcome(false); void saveSettings({ firstRunDone: true }); }} />}
    </div>
  );
}
