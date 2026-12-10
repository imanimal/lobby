// The bar across the top: nogames' mark (Back once something is open), the search box, what's running or
// downloading, the Steam account, the menu, and the window keys. The empty parts drag the window; a double-click there
// maximises it.
import { useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { api, artUrl, displayName, errorText, type Game } from "../lib/api";
import { gameById, go, play, rescan, rescanning, useLibrary, useRoute, useRunning } from "../lib/store";
import { goBack, goHome } from "../ui/transition";
import { windowAction } from "../lib/tauri";
import { Icon } from "../ui/Icon";
import { menuHandler, openMenu, type MenuEntry } from "../ui/ContextMenu";
import { toast } from "../ui/toast";
import { activeDownloads } from "../screens/Downloads";
import { addGames } from "../screens/dialogs";
import { gameMenu } from "../screens/menus";
import { matches, query } from "../screens/Home";

// the bar's empty parts and Back: the window's own keys, and the way back (a right-click in the search box stays the
// field's own)
const windowMenu = (home: boolean) => (e: ReactMouseEvent) => {
  if ((e.target as HTMLElement).closest("input, textarea")) return;
  menuHandler(() => [
    !home && { label: "Back", icon: "left", keys: "Esc", onClick: goBack },
    !home && { label: "Every game", icon: "library", onClick: goHome },
    !home && "-",
    { label: "Minimise", icon: "minus", onClick: () => void windowAction("minimize") },
    { label: "Maximise or restore", icon: "max", onClick: () => void windowAction("toggleMaximize") },
    { label: "Close to the tray", icon: "x", onClick: () => void windowAction("close") },
    "-",
    { label: "Quit nogames", icon: "power", onClick: () => void api.quit() },
  ])(e);
};

// one game's menu, or a submenu per game when there are several
const gamesMenu = (games: Game[]): MenuEntry[] => games.length === 1 ? gameMenu(games[0]!)
  : games.map((g) => ({ label: displayName(g), icon: "play" as const, items: gameMenu(g) }));

export function TopBar() {
  const route = useRoute();
  const home = route.view === "library";
  return (
    <header className="top" data-tauri-drag-region onContextMenu={windowMenu(home)} onDoubleClick={(e) => { if ((e.target as HTMLElement).hasAttribute("data-tauri-drag-region")) void windowAction("toggleMaximize"); }}>
      {home ? <span className="top-mark" data-tauri-drag-region title="nogames" />
        : <button type="button" className="top-back" onClick={goBack} title="Back (Esc, Alt+Left, or the mouse's back button)"><Icon name="left" /><span>Back</span></button>}
      <FindBox />
      <span className="top-sp" data-tauri-drag-region />
      <Activity />
      <Account />
      <MainMenu />
      <span className="top-win">
        <button type="button" className="wk" aria-label="Minimise" title="Minimise" onClick={() => void windowAction("minimize")}><Icon name="minus" /></button>
        <button type="button" className="wk" aria-label="Maximise" title="Maximise" onClick={() => void windowAction("toggleMaximize")}><Icon name="max" /></button>
        <button type="button" className="wk wk-x" aria-label="Close" title="Close (nogames keeps running in the tray)" onClick={() => void windowAction("close")}><Icon name="x" /></button>
      </span>
    </header>
  );
}

/** Typing filters the library as you go; Enter plays the first game, the down arrow moves into the cards. */
function FindBox() {
  const q = query.use();
  const lib = useLibrary();
  const route = useRoute();
  const n = (lib?.games ?? []).filter((g) => !g.user.hidden).length;
  return (
    <label className={`top-find${q ? " has" : ""}`}>
      <Icon name="search" />
      <input id="find" type="text" value={q} spellCheck={false} autoComplete="off" placeholder={lib ? `Find a game (${n})` : "Find a game"}
        aria-label="Find a game. Enter plays the first one"
        onChange={(e) => { if (route.view !== "library") go("library"); query.set(e.target.value); }}
        onKeyDown={(e) => {
          if (e.key === "Enter") { e.preventDefault(); const g = matches()[0]; if (g) void play(g); }
          else if (e.key === "ArrowDown") { e.preventDefault(); document.querySelector<HTMLElement>(".grid .card-b")?.focus(); }
          else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); query.set(""); e.currentTarget.blur(); }
        }} />
      {q ? <button type="button" className="top-find-x" aria-label="Clear" onClick={() => { query.set(""); document.getElementById("find")?.focus(); }}><Icon name="x" /></button>
        : <kbd className="kbd">Ctrl K</kbd>}
    </label>
  );
}

/** What's running, then downloads and updates, each one click from its page. */
function Activity() {
  const lib = useLibrary();
  const run = useRunning();
  const games = lib?.games ?? [];
  const playing = run.map((r) => gameById(r.id)).filter((g) => !!g);
  const dl = activeDownloads(games);
  const updates = games.filter((g) => g.status?.state === "update").length;
  const done = dl.reduce((a, g) => a + (g.status?.done ?? 0), 0);
  const total = dl.reduce((a, g) => a + (g.status?.total ?? 0), 0);
  return (
    <>
      {playing.length > 0 && (
        <button type="button" className="top-pill top-playing" onClick={() => go({ view: "game", id: playing[0]!.id })} onContextMenu={menuHandler(() => gamesMenu(playing as Game[]))}
          title={`Playing ${playing.map((g) => displayName(g!)).join(", ")}`}>
          <span className="live-dot" aria-hidden="true" />
          <span className="top-pill-t">{playing.length === 1 ? displayName(playing[0]!) : `${playing.length} games`}</span>
        </button>
      )}
      {dl.length > 0 ? (
        <button type="button" className="top-pill" onClick={() => go("downloads")} title={dl.map((g) => displayName(g)).join(", ")}
          onContextMenu={menuHandler(() => [{ label: "Downloads", icon: "downloads", keys: "Ctrl+2", onClick: () => go("downloads") }, "-", ...gamesMenu(dl)])}>
          <Ring value={total ? done / total : null} />
          <span className="top-pill-t">{dl.length === 1 ? displayName(dl[0]!) : `${dl.length} downloading`}</span>
        </button>
      ) : updates > 0 && (
        <button type="button" className="top-pill" onClick={() => go("downloads")} title="Games with an update waiting"
          onContextMenu={menuHandler(() => [{ label: "Downloads", icon: "downloads", keys: "Ctrl+2", onClick: () => go("downloads") }, "-", ...gamesMenu(games.filter((g) => g.status?.state === "update"))])}>
          <Icon name="update" /><span className="top-pill-t">{updates === 1 ? "1 update" : `${updates} updates`}</span>
        </button>
      )}
    </>
  );
}

function Ring({ value }: { value: number | null }) {
  const c = 2 * Math.PI * 7;
  return (
    <svg className={`ring${value === null ? " spin" : ""}`} viewBox="0 0 18 18" aria-hidden="true">
      <circle cx="9" cy="9" r="7" className="ring-bg" />
      <circle cx="9" cy="9" r="7" className="ring-fg" strokeDasharray={c} strokeDashoffset={c * (1 - (value ?? 0.3))} />
    </svg>
  );
}

/** The Steam account that's signed in. A click lists the others to switch to. */
function Account() {
  const lib = useLibrary();
  const [busy, setBusy] = useState<string | null>(null);
  const ref = useRef<HTMLButtonElement>(null);
  const accounts = lib?.accounts ?? [];
  if (!accounts.length) return null;
  const me = accounts.find((a) => a.signedIn);
  const switchTo = async (id64: string, name: string) => {
    setBusy(name);
    try { await api.steamSwitch(id64); toast(`Steam is signed in as ${name}.`, "info"); } catch (e) { toast(errorText(e), true); }
    setBusy(null);
  };
  const menu = () => {
    const items: MenuEntry[] = [
      { header: "Steam accounts" },
      ...accounts.map((a) => ({
        label: a.persona, img: a.hasAvatar ? artUrl("avatar", a.id64) : undefined, icon: a.hasAvatar ? undefined : ("user" as const), checked: a.signedIn,
        title: a.signedIn ? "Signed in now" : a.remembered ? `Sign Steam in as ${a.persona} (${a.games} games)` : `${a.persona} needs its password once in Steam`,
        disabled: a.signedIn || !!busy, onClick: () => void switchTo(a.id64, a.persona),
      })),
      "-",
      { label: "Accounts and launchers", icon: "user", onClick: () => go("accounts") },
    ];
    const r = ref.current!.getBoundingClientRect();
    openMenu({ x: r.right - 240, y: r.bottom + 6 }, items);
  };
  return (
    <button ref={ref} type="button" className="top-acct" onClick={menu} onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); menu(); }}
      title={busy ? `Signing in as ${busy}` : me ? `Steam: ${me.persona}. Click to switch accounts` : "Steam isn't signed in. Click to pick an account"}>
      <span className="top-av">{me?.hasAvatar ? <img src={artUrl("avatar", me.id64)} alt="" draggable={false} /> : <Icon name="user" />}</span>
      <span className="top-acct-t">{busy ? `Signing in as ${busy}` : me ? me.persona : "Steam"}</span>
      {busy ? <span className="spin" aria-hidden="true" /> : <Icon name="caretDown" className="top-dd" />}
    </button>
  );
}

function MainMenu() {
  const ref = useRef<HTMLButtonElement>(null);
  const busy = rescanning.use();
  const items = (): MenuEntry[] => [
    { label: "Downloads", icon: "downloads", keys: "Ctrl+2", onClick: () => go("downloads") },
    { label: "Storage", icon: "database", keys: "Ctrl+3", onClick: () => go("storage") },
    { label: "Accounts and launchers", icon: "user", keys: "Ctrl+4", onClick: () => go("accounts") },
    { label: "Settings", icon: "settings", keys: "Ctrl+5", onClick: () => go("settings") },
    "-",
    { label: "Add games", icon: "plus", title: "Shortcuts nogames found, or any program you pick", onClick: addGames },
    { label: busy ? "Looking for games" : "Look for games again", icon: "refresh", disabled: busy, title: "Reads every launcher, Steam account, and shortcut again", onClick: () => void rescan() },
    "-",
    { label: "Quit nogames", icon: "power", onClick: () => void api.quit() },
  ];
  return (
    <button ref={ref} type="button" className="top-k" aria-label="Menu" title="Downloads, storage, accounts, settings"
      onClick={() => { const r = ref.current!.getBoundingClientRect(); openMenu({ x: r.right - 250, y: r.bottom + 6 }, items()); }}
      onContextMenu={menuHandler(items)}>
      <Icon name={busy ? "refresh" : "menu"} className={busy ? "spin-i" : undefined} />
    </button>
  );
}
