// The sidebar: the Steam account (click to switch), the pages, the games played last one click away, and Play for
// the last one at the bottom. Folds to an icon rail with Ctrl+B or its button (remembered).
import { useMemo, useState, type MouseEvent as ReactMouseEvent } from "react";
import { api, artUrl, displayName, errorText, type Game } from "../lib/api";
import { go, pref, useLibrary, useRoute, useRunning, play } from "../lib/store";
import { Icon } from "../ui/Icon";
import { openMenu, type MenuEntry } from "../ui/ContextMenu";
import { SideDeco } from "../ui/Deco";
import { GameArt } from "../ui/GameArt";
import { PlayButton } from "../ui/PlayButton";
import { toast } from "../ui/toast";
import { gameMenu } from "../screens/menus";
import { VIEW_INFO } from "./names";
import { activeDownloads } from "../screens/Downloads";

export const sideFolded = pref("sideFolded", false);
export const toggleSide = () => sideFolded.set((v) => !v);

const NAV = ["library", "downloads", "storage", "accounts", "settings"] as const;

export function recentGames(games: Game[], n: number) {
  return games.filter((g) => g.installed && g.lastPlayed && !g.user.hidden).sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0)).slice(0, n);
}

export function Sidebar() {
  const folded = sideFolded.use();
  const lib = useLibrary();
  const games = lib?.games ?? [];
  const recent = useMemo(() => recentGames(games, 7), [games]);
  const favs = useMemo(() => games.filter((g) => g.user.favorite && !g.user.hidden && !recent.slice(0, 7).includes(g)).slice(0, 6), [games, recent]);
  const last = recent[0];
  return (
    <aside className="side" aria-label="Sidebar" data-collapsed={folded ? "" : undefined}>
      <div className="side-top">
        <SteamCard folded={folded} />
        <button type="button" className="side-fold" onClick={toggleSide} aria-label={folded ? "Expand the sidebar" : "Collapse the sidebar"}
          title={folded ? "Expand the sidebar (Ctrl+B)" : "Collapse the sidebar (Ctrl+B)"}>
          <Icon name="sidebar" />
        </button>
      </div>
      <Nav />
      <section className="side-prof" aria-label="Recent games">
        <div className="side-prof-h"><span className="side-h">Recent</span></div>
        <div className="side-prof-list" role="list">
          {recent.map((g) => <SideGame key={g.id} g={g} />)}
          {favs.length > 0 && <div className="side-sub-h" role="presentation"><Icon name="star" /> Favourites</div>}
          {favs.map((g) => <SideGame key={g.id} g={g} />)}
          {!lib && <span className="side-prof-wait" aria-hidden="true" />}
        </div>
      </section>
      <SideDeco label={`${games.filter((g) => g.installed).length} INSTALLED · ${games.length} IN LIBRARY`} />
      <div className="side-foot">
        {last && <span className="side-next" title={displayName(last)}>Last played: <b>{displayName(last)}</b></span>}
        {last && <PlayButton g={last} />}
      </div>
    </aside>
  );
}

function SideGame({ g }: { g: Game }) {
  const route = useRoute();
  const run = useRunning().some((r) => r.id === g.id);
  const on = route.view === "game" && route.id === g.id;
  const menu = (e: ReactMouseEvent) => { e.preventDefault(); e.stopPropagation(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); };
  return (
    <div role="listitem" style={{ display: "contents" }}>
      <button type="button" className={`side-p${on ? " on" : ""}${run ? " running" : ""}`} aria-current={on ? "true" : undefined}
        title={run ? `${displayName(g)} is running` : `${displayName(g)}. Click to open, double-click to play`}
        onClick={() => go({ view: "game", id: g.id })} onDoubleClick={() => void play(g)} onContextMenu={menu}>
        <span className="pthumb pthumb-mini has-img"><GameArt g={g} kind="icon" /></span>
        <span className="side-p-t">{displayName(g)}</span>
        {run && <span className="side-p-run" aria-hidden="true" />}
      </button>
    </div>
  );
}

function Nav() {
  const route = useRoute();
  const lib = useLibrary();
  const dl = activeDownloads(lib?.games ?? []);
  const updates = (lib?.games ?? []).filter((g) => g.status?.state === "update").length;
  const badge = dl.length ? { n: dl.length, tone: "run" } : updates ? { n: updates, tone: "warn" } : null;
  return (
    <nav className="side-nav" aria-label="Pages">
      {NAV.map((v, i) => {
        const on = route.view === v || (v === "library" && route.view === "game");
        const b = v === "downloads" ? badge : null;
        return (
          <button key={v} type="button" className={`nv${on ? " on" : ""}`} aria-current={on ? "page" : undefined} data-view={v}
            onClick={() => go(v)} title={`${VIEW_INFO[v].label} (Ctrl+${i + 1})${b ? `. ${b.tone === "run" ? `${b.n} downloading` : `${b.n} with updates`}` : ""}`}>
            <Icon name={VIEW_INFO[v].icon} /><span className="nv-t">{VIEW_INFO[v].label}</span>
            {b && <span className={`nv-b t-${b.tone}`}><span>{b.n}</span></span>}
            <span className="nv-fill" aria-hidden="true" />
          </button>
        );
      })}
    </nav>
  );
}

/** The Steam account that's signed in. A click lists the others to switch to. */
function SteamCard({ folded }: { folded: boolean }) {
  const lib = useLibrary();
  const [busy, setBusy] = useState<string | null>(null);
  const accounts = lib?.accounts ?? [];
  const me = accounts.find((a) => a.signedIn);
  const switchTo = async (id64: string, name: string) => {
    setBusy(name);
    try { await api.steamSwitch(id64); toast(`Steam is signed in as ${name}.`, "info"); } catch (e) { toast(errorText(e), true); }
    setBusy(null);
  };
  const menu = (el: Element) => {
    const r = el.getBoundingClientRect();
    const items: MenuEntry[] = [
      { header: "Steam accounts" },
      ...accounts.map((a) => ({ label: a.persona, img: a.hasAvatar ? artUrl("avatar", a.id64) : undefined, icon: a.hasAvatar ? undefined : ("user" as const), checked: a.signedIn,
        title: a.signedIn ? "Signed in now" : a.remembered ? `Sign Steam in as ${a.persona} (${a.games} games)` : `${a.persona} needs its password once in Steam`,
        disabled: a.signedIn || !!busy, onClick: () => void switchTo(a.id64, a.persona) })),
      "-",
      { label: "Accounts page", icon: "user", onClick: () => go("accounts") },
    ];
    openMenu(folded ? { x: r.right + 6, y: r.top } : { x: r.left, y: r.bottom + 4 }, items);
  };
  if (!accounts.length) {
    return folded ? <span className="side-me" aria-hidden="true"><Icon name="controller" /></span>
      : <div className="player-card acct-card is-plain"><span className="player-av"><Icon name="controller" /></span><span className="player-text"><span className="player-name">Lobby</span><span className="player-title">No Steam accounts</span></span></div>;
  }
  const av = me?.hasAvatar ? <img src={artUrl("avatar", me.id64)} alt="" draggable={false} /> : <Icon name="user" className="player-av-ph" />;
  if (folded) {
    return <button type="button" className="side-me" title={me ? `Steam: ${me.persona}. Click to switch` : "Steam isn't signed in. Click to pick an account"} onClick={(e) => menu(e.currentTarget)}>{av}</button>;
  }
  return (
    <button type="button" className="player-card acct-card" onClick={(e) => menu(e.currentTarget)} title="Click to switch Steam accounts">
      <span className="player-banner" aria-hidden="true" />
      <span className="player-av">{av}</span>
      <span className="player-text">
        <span className="player-name">{busy ? `Signing in as ${busy}` : me ? me.persona : "Not signed in"}</span>
        <span className="player-title">{busy && <span className="spin" aria-hidden="true" />}Steam{accounts.length > 1 ? ` · ${accounts.length} accounts` : ""}</span>
      </span>
      <Icon name="caretDown" className="player-dd" />
    </button>
  );
}
