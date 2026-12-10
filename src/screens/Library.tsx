// The library: the game you played last up top, then every game as a card. Click a card to open it, its Play button
// (or a double-click) to play. Filters, sources, collections and the sort stay as you left them.
import { memo, useMemo, useRef, type CSSProperties, type MouseEvent as ReactMouseEvent } from "react";
import { displayName, sourceName, type Game } from "../lib/api";
import { go, play, pref, useLibrary, useRunning, launching } from "../lib/store";
import { Button, Chip, Empty, SearchField, Segmented, Select, Skeleton, timeAgo } from "../ui/kit";
import { Icon } from "../ui/Icon";
import { GameArt } from "../ui/GameArt";
import { PlayButton } from "../ui/PlayButton";
import { openMenu } from "../ui/ContextMenu";
import { gameMenu } from "./menus";
import { addGames } from "./dialogs";
import { score } from "../shell/Find";
import { saveSettings, useSettings } from "../lib/store";

const show = pref<"all" | "installed" | "favs" | "missing">("lib.show", "all");
const source = pref<string>("lib.source", "");
const coll = pref<string>("lib.collection", "");
const sort = pref<"name" | "recent" | "playtime" | "size">("lib.sort", "recent");
const query = pref("lib.q", "");
const showHidden = pref("lib.hidden", false);

export const hours = (mins: number | null | undefined) => (!mins ? "" : mins < 60 ? `${mins} min` : `${(mins / 60).toFixed(mins < 600 ? 1 : 0)} h`);

export function Library() {
  const lib = useLibrary();
  const s = useSettings();
  const q = query.use(), sh = show.use(), src = source.use(), c = coll.use(), so = sort.use(), hid = showHidden.use();
  const all = lib?.games ?? [];
  const visible = useMemo(() => all.filter((g) => (hid || !g.user.hidden) && (s?.showApps || g.kind !== "app" || g.user.favorite)), [all, hid, s?.showApps]);
  const games = useMemo(() => {
    let list = visible.filter((g) => (sh === "installed" ? g.installed : sh === "favs" ? g.user.favorite : sh === "missing" ? !g.installed : true)
      && (!src || g.source === src) && (!c || g.user.collections.includes(c)));
    if (q.trim()) return list.map((g) => ({ g, s: score(displayName(g), q) })).filter((x) => x.s > 5).sort((a, b) => b.s - a.s).map((x) => x.g);
    const by: Record<string, (a: Game, b: Game) => number> = {
      name: () => 0,
      recent: (a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0),
      playtime: (a, b) => (b.playtime ?? 0) - (a.playtime ?? 0),
      size: (a, b) => (b.size ?? 0) - (a.size ?? 0),
    };
    list = [...list].sort((a, b) => by[so]!(a, b) || Number(b.installed) - Number(a.installed));
    return list;
  }, [visible, q, sh, src, c, so]);
  const sources = useMemo(() => [...new Set(visible.map((g) => g.source))].map((id) => ({ id, n: visible.filter((g) => g.source === id).length })).sort((a, b) => b.n - a.n), [visible]);
  const last = useMemo(() => visible.filter((g) => g.installed && g.lastPlayed).sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0))[0], [visible]);
  const filtered = !!(q.trim() || sh !== "all" || src || c);

  if (!lib) {
    return (
      <div className="page lib">
        <div className="lib-grid">{Array.from({ length: 12 }, (_, i) => <Skeleton key={i} className="gcard-skel" />)}</div>
      </div>
    );
  }
  return (
    <div className="page lib">
      {last && !filtered && <Hero g={last} />}
      <div className="lib-bar">
        <SearchField value={q} onChange={query.set} placeholder={`Search ${visible.length} games`} className="lib-search" />
        <Segmented value={sh} onChange={show.set} label="Show" size="sm" options={[
          { value: "all", label: "All" }, { value: "installed", label: "Installed" }, { value: "favs", label: "Favourites" }, { value: "missing", label: "Not installed" }]} />
        <span className="lib-bar-sp" />
        <Select value={so} onChange={sort.set} title="Sort by" options={[
          { value: "recent", label: "Played last" }, { value: "name", label: "Name" }, { value: "playtime", label: "Most played" }, { value: "size", label: "Size on disk" }]} />
        {s && <Segmented value={s.cardSize as "s" | "m" | "l"} onChange={(v) => void saveSettings({ cardSize: v })} label="Card size" size="sm"
          options={[{ value: "s", label: "S" }, { value: "m", label: "M" }, { value: "l", label: "L" }]} />}
        <Button icon="plus" onClick={addGames} title="Shortcuts Lobby found, or any program you pick">Add games</Button>
      </div>
      <div className="lib-chips" role="group" aria-label="Sources and collections">
        <Chip on={!src} onClick={() => source.set("")}>Every source</Chip>
        {sources.map((x) => <Chip key={x.id} on={src === x.id} count={x.n} onClick={() => source.set(src === x.id ? "" : x.id)}>{sourceName(x.id)}</Chip>)}
        {lib.collections.length > 0 && <span className="lib-chips-sep" aria-hidden="true" />}
        {lib.collections.map((n) => <Chip key={n} icon="layers" on={c === n} onClick={() => coll.set(c === n ? "" : n)}>{n}</Chip>)}
        {all.some((g) => g.user.hidden) && <Chip icon={hid ? "eye" : "hide"} on={hid} onClick={() => showHidden.set(!hid)} title="Games you hid">Hidden</Chip>}
      </div>
      {games.length === 0 ? (
        <Empty icon={filtered ? "search" : "controller"} title={filtered ? "No games match" : "No games yet"}
          actions={filtered ? <Button onClick={() => { query.set(""); show.set("all"); source.set(""); coll.set(""); }}>Show every game</Button> : <Button variant="primary" icon="plus" onClick={addGames}>Add games</Button>}>
          {filtered ? "Nothing fits the search and filters." : "Lobby looks in Steam, Epic, HoYoPlay, GRYPHLINK, Riot, Battle.net, Ubisoft, GOG, Modrinth, your desktop, and the Start menu."}
        </Empty>
      ) : (
        <div className="lib-grid" role="list">
          {games.map((g, i) => <GameCard key={g.id} g={g} i={i} />)}
        </div>
      )}
    </div>
  );
}

/** The game played last, big: its banner, logo and Play. */
function Hero({ g }: { g: Game }) {
  return (
    <section className="lib-hero" onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
      <div className="lib-hero-art" aria-hidden="true"><GameArt g={g} kind="hero" /></div>
      <div className="lib-hero-in">
        <span className="lib-hero-k">Continue</span>
        <button type="button" className="lib-hero-logo" onClick={() => go({ view: "game", id: g.id })} title={`Open ${displayName(g)}`}>
          <GameArt g={g} kind="logo" />
        </button>
        <div className="lib-hero-row">
          <PlayButton g={g} big />
          <span className="lib-hero-meta">
            {g.lastPlayed ? <span>Played {timeAgo(g.lastPlayed)}</span> : null}
            {g.playtime ? <span>{hours(g.playtime)} in total</span> : null}
          </span>
        </div>
      </div>
    </section>
  );
}

const STATE_TEXT: Record<string, string> = {
  downloading: "Downloading", installing: "Installing", update: "Update", queued: "Queued", paused: "Paused", verifying: "Verifying", uninstalling: "Uninstalling", broken: "Needs repair",
};

/** One game. The cover leans toward the pointer and catches a little light. */
export const GameCard = memo(function GameCard({ g, i }: { g: Game; i: number }) {
  const ref = useRef<HTMLDivElement>(null);
  const run = useRunning().some((r) => r.id === g.id);
  const starting = launching.use()?.id === g.id;
  const frame = useRef(0);
  const lean = (e: ReactMouseEvent) => {
    const el = ref.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => {
      el.style.setProperty("--rx", `${(0.5 - y) * 9}deg`);
      el.style.setProperty("--ry", `${(x - 0.5) * 11}deg`);
      el.style.setProperty("--gx", `${x * 100}%`);
      el.style.setProperty("--gy", `${y * 100}%`);
    });
  };
  const rest = () => { cancelAnimationFrame(frame.current); const el = ref.current; if (el) { el.style.removeProperty("--rx"); el.style.removeProperty("--ry"); } };
  const st = g.status;
  const pct = st?.total ? Math.min(1, (st.done ?? 0) / st.total) : null;
  return (
    <div role="listitem" className={`gcard${g.installed ? "" : " off"}${run ? " running" : ""}${starting ? " starting" : ""}`} ref={ref}
      style={{ "--i": Math.min(i, 30) } as CSSProperties} onMouseMove={lean} onMouseLeave={rest}>
      <button type="button" className="gcard-b" title={`${displayName(g)}${g.installed ? "" : " (not installed)"}`}
        onClick={() => go({ view: "game", id: g.id })} onDoubleClick={() => void play(g)}
        onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
        <span className="gcard-art"><GameArt g={g} kind="cover" /></span>
        <span className="gcard-glare" aria-hidden="true" />
        <span className="gcard-tags">
          {g.user.favorite && <span className="gcard-fav" title="Favourite"><Icon name="star" /></span>}
          {st && STATE_TEXT[st.state] && <span className={`gcard-st st-${st.state}`}>{STATE_TEXT[st.state]}</span>}
          {run && <span className="gcard-st st-run">Playing</span>}
        </span>
        {pct !== null && <span className="gcard-prog" aria-hidden="true"><span style={{ transform: `scaleX(${pct})` }} /></span>}
        <span className="gcard-name">
          <span className="gcard-t">{displayName(g)}</span>
          <span className="gcard-s">{g.installed ? (g.lastPlayed ? timeAgo(g.lastPlayed) : sourceName(g.source)) : "Not installed"}</span>
        </span>
      </button>
      {g.installed && !run && (
        <button type="button" className="gcard-play" aria-label={`Play ${displayName(g)}`} title={`Play ${displayName(g)}`} onClick={() => void play(g)}>
          <Icon name="play" />
        </button>
      )}
    </div>
  );
});
