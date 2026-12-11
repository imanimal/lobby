// Home: the game played last, big, with Play; the next few played lately, paged with arrows; then every game as a card.
// Versions of one game (Minecraft instances) fold into one card that opens a page with each of them. Typing (in the
// search box or anywhere) finds games as you go, hidden ones too (lib/search.ts), and Enter plays the first. A card
// opens its game on a click, plays on a double-click (ui/dblPlay.ts) or Enter, leans toward the pointer, and takes a
// dropped or pasted picture as its cover.
import { memo, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type FocusEvent as ReactFocusEvent, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { artUrl, displayName, sourceName, type Game, type Settings } from "../lib/api";
import { LazyImg } from "../ui/LazyImg";
import { cell, launching, library, play, pref, saveSettings, useLibrary, useRunning, useSettings } from "../lib/store";
import { folded, hours, isGroup, recentGames, type GameGroup } from "../lib/games";
import { shortStatus, statusText } from "../lib/status";
import { search, type Hit } from "../lib/search";
import { Button, Empty, Select, Skeleton, timeAgo } from "../ui/kit";
import { Icon } from "../ui/Icon";
import { DropNote, GameArt, nameHue } from "../ui/GameArt";
import { fired, PlayButton, stepText } from "../ui/PlayButton";
import { menuHandler, openMenu, type MenuEntry } from "../ui/ContextMenu";
import { featured } from "../ui/Stage";
import { useArtDrop } from "../ui/artDrop";
import { useStripScroll } from "../ui/stripScroll";
import { openGame } from "../ui/transition";
import { armPlay } from "../ui/dblPlay";
import { useTilt } from "../ui/tilt";
import { gameMenu, groupMenu, playButtonMenu } from "./menus";
import { addGames } from "./dialogs";

/** What's typed in the search box. Not remembered: a fresh start shows every game. */
export const query = cell("");
const show = pref<string>("home.show", "all");
const from = pref<string>("home.from", "");
const sort = pref<"recent" | "name" | "playtime" | "size">("lib.sort", "recent");
const showHidden = pref("lib.hidden", false);

const listed = (games: Game[], s: Settings | null, hidden: boolean) =>
  games.filter((g) => (hidden || !g.user.hidden) && (s?.showApps || g.kind !== "app" || g.user.favorite));

/** The game Enter in the search box plays: the best match, or the one of a group played last. */
export function firstMatch(): Game | null {
  const hit = search(library.get()?.games ?? [], query.get())[0];
  return !hit ? null : isGroup(hit.item) ? hit.item.games[0]! : hit.item;
}

// the window takes the colours of the game the pointer rests on, and goes back once it has left the games a while
let restT = 0, awayT = 0;
const hoverOn = (id: string) => { clearTimeout(awayT); clearTimeout(restT); restT = window.setTimeout(() => featured.set(id), 420); };
const hoverOff = () => { clearTimeout(restT); clearTimeout(awayT); awayT = window.setTimeout(() => featured.set(null), 1800); };

// a game's own menu; it stops there, so the library's menu behind it doesn't open too
const menuAt = (g: Game) => menuHandler(() => gameMenu(g));

export function Home() {
  const lib = useLibrary();
  const s = useSettings();
  const q = query.use(), sh = show.use(), fr = from.use(), so = sort.use(), hid = showHidden.use();
  const all = lib?.games ?? [];
  const visible = useMemo(() => listed(all, s, hid), [all, s, hid]);
  const live = useRunning();
  const recent = useMemo(() => recentGames(visible, 7, live), [visible, live]);
  const searching = !!q.trim();
  // search looks through everything, hidden games and apps too
  const hits = useMemo(() => (searching ? search(all, q) : []), [all, searching, q]);
  const tabs = useMemo(() => [
    { value: "all", label: "All", n: visible.length },
    { value: "installed", label: "Installed", n: visible.filter((g) => g.installed).length },
    { value: "favs", label: "Favourites", n: visible.filter((g) => g.user.favorite).length },
    ...(lib?.collections ?? []).map((c) => ({ value: `c:${c}`, label: c, n: visible.filter((g) => g.user.collections.includes(c)).length })),
  ].filter((t) => t.value === "all" || t.n > 0), [visible, lib?.collections]);
  const tab = tabs.some((t) => t.value === sh) ? sh : "all";
  const sources = useMemo(() => [...new Set(visible.map((g) => g.source))].map((id) => ({ id, n: visible.filter((g) => g.source === id).length })).sort((a, b) => b.n - a.n), [visible]);
  const games = useMemo(() => {
    if (searching) return [];
    const list = visible.filter((g) => (tab === "installed" ? g.installed : tab === "favs" ? g.user.favorite : tab.startsWith("c:") ? g.user.collections.includes(tab.slice(2)) : true)
      && (!fr || g.source === fr));
    const by: Record<string, (a: Game, b: Game) => number> = {
      name: (a, b) => displayName(a).localeCompare(displayName(b)),
      recent: (a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0),
      playtime: (a, b) => (b.playtime ?? 0) - (a.playtime ?? 0),
      size: (a, b) => (b.size ?? 0) - (a.size ?? 0),
    };
    const sorted = [...list].sort((a, b) => Number(b.installed) - Number(a.installed) || by[so]!(a, b) || displayName(a).localeCompare(displayName(b)));
    // one launcher picked: its instances show one by one
    return fr ? sorted : folded(sorted);
  }, [visible, searching, tab, fr, so]);

  if (!lib) {
    return (
      <div className="home">
        <div className="spot spot-wait"><Skeleton className="spot-wait-logo" /><Skeleton className="spot-wait-btn" /></div>
        <div className="grid">{Array.from({ length: 12 }, (_, i) => <Skeleton key={i} className="card-wait" />)}</div>
      </div>
    );
  }
  const spot = recent[0];
  return (
    <div className="home" data-searching={searching ? "" : undefined}>
      {!searching && spot && <Spotlight g={spot} />}
      {!searching && recent.length > 1 && (
        <section className="shelf" aria-label="Played lately">
          <h2 className="sec-h">Played lately</h2>
          <Lately games={recent.slice(1)} />
        </section>
      )}
      <section className="lib" aria-label="Library" onContextMenu={menuHandler(() => libItems(s, hid, all.some((g) => g.user.hidden)))}>
        {searching ? (
          <h2 className="sec-h">{hits.length ? <>{hits.length === 1 ? "1 game" : `${hits.length} games`} for "{q.trim()}". Enter plays the first.</> : <>Nothing matches "{q.trim()}".</>}</h2>
        ) : (
          <div className="lib-bar">
            <Tabs tabs={tabs} value={tab} />
            <span className="lib-bar-sp" />
            {sources.length > 1 && (
              <Select value={fr} onChange={from.set} title="Launcher"
                options={[{ value: "", label: "Every launcher" }, ...sources.map((x) => ({ value: x.id, label: `${sourceName(x.id)} (${x.n})` }))]} />
            )}
            <Select value={so} onChange={sort.set} title="Order"
              options={[{ value: "recent", label: "Played last" }, { value: "name", label: "A to Z" }, { value: "playtime", label: "Most played" }, { value: "size", label: "Biggest" }]} />
            <LibMenu s={s} hidden={hid} anyHidden={all.some((g) => g.user.hidden)} />
          </div>
        )}
        {searching ? (
          hits.length > 0 && (
            <div className="grid" role="list" onKeyDown={gridKeys}>
              {hits.map((h, i) => (isGroup(h.item) ? <GroupCard key={h.item.key} grp={h.item} i={i} /> : <Card key={h.item.id} g={h.item} i={i} why={hitWhy(h)} />))}
            </div>
          )
        ) : games.length === 0 ? (
          <Empty icon={visible.length ? "search" : "controller"} title={visible.length ? "No games here" : "No games yet"}
            actions={visible.length ? <Button onClick={() => { show.set("all"); from.set(""); }}>Show every game</Button> : <Button variant="primary" icon="plus" onClick={addGames}>Add games</Button>}>
            {visible.length ? "Nothing fits this tab and launcher." : "nogames looks in Steam, Epic, HoYoPlay, GRYPHLINK, Riot, Battle.net, Ubisoft, GOG, Modrinth, your desktop, and the Start menu."}
          </Empty>
        ) : (
          <div className="grid" role="list" onKeyDown={gridKeys}>
            {games.map((g, i) => (isGroup(g) ? <GroupCard key={g.key} grp={g} i={i} /> : <Card key={g.id} g={g} i={i} />))}
          </div>
        )}
      </section>
    </div>
  );
}

function Tabs({ tabs, value }: { tabs: Array<{ value: string; label: string; n: number }>; value: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useStripScroll(ref);
  return (
    <div className="lib-tabs" role="tablist" aria-label="Show" ref={ref}>
      {tabs.map((t) => (
        <button key={t.value} type="button" role="tab" aria-selected={value === t.value} className={`lib-tab${value === t.value ? " on" : ""}`} onClick={() => show.set(t.value)}>
          {t.label}<span className="lib-tab-n">{t.n}</span>
        </button>
      ))}
    </div>
  );
}

/** How the library shows (card size, hidden games, apps), from its button and a right-click on the library. */
const libItems = (s: Settings | null, hidden: boolean, anyHidden: boolean): MenuEntry[] => [
  { header: "Card size" },
  ...(["s", "m", "l"] as const).map((v) => ({ label: { s: "Small", m: "Medium", l: "Large" }[v], checked: (s?.cardSize ?? "m") === v, onClick: () => void saveSettings({ cardSize: v }) })),
  "-",
  anyHidden && { label: hidden ? "Leave out hidden games" : "Show hidden games", icon: hidden ? "hide" : "eye", onClick: () => showHidden.set(!hidden) },
  { label: s?.showApps ? "Leave out apps" : "Show apps too", icon: "window", title: "Programs that aren't games, like Wallpaper Engine", onClick: () => void saveSettings({ showApps: !s?.showApps }) },
  "-",
  { label: "Add games", icon: "plus", onClick: addGames },
];

function LibMenu({ s, hidden, anyHidden }: { s: Settings | null; hidden: boolean; anyHidden: boolean }) {
  const items = () => libItems(s, hidden, anyHidden);
  return (
    <button type="button" className="lib-more" aria-label="View options" title="Card size, hidden games, apps"
      onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu({ x: r.right - 220, y: r.bottom + 6 }, items()); }}>
      <Icon name="sliders" />
    </button>
  );
}

/** The game played last: its logo on the window's colours, Play, and its cover standing at the side. */
function Spotlight({ g }: { g: Game }) {
  const run = useRunning().some((r) => r.id === g.id);
  const drop = useArtDrop(g, "cover");
  const cover = useRef<HTMLButtonElement>(null);
  useTilt(cover, { x: 14, y: 10 });
  return (
    <section className="spot" data-id={g.id} aria-label={displayName(g)} onContextMenu={menuAt(g)}>
      <div className="spot-text">
        <span className="spot-k">{run ? "Playing now" : "Last played"}</span>
        <h1 className="spot-logo"><GameArt g={g} kind="logo" /></h1>
        <p className="spot-meta">
          {g.lastPlayed ? <span>{timeAgo(g.lastPlayed)}</span> : null}
          {g.playtime ? <span>{hours(g.playtime)} played</span> : null}
          <span>{sourceName(g.source)}</span>
        </p>
        <div className="spot-acts">
          <PlayButton g={g} big autoFocus />
          <button type="button" className="glass-btn" onClick={(e) => openGame(g, e.currentTarget.closest(".spot")?.querySelector(".spot-cover-art"))}>Details</button>
        </div>
      </div>
      <button type="button" ref={cover} className={`spot-cover${drop.over ? " drop-on" : ""}`} {...drop.props} title={`Open ${displayName(g)}. Double-click to play. Drop a picture here for a new cover`}
        onClick={(e) => { armPlay(g, e); openGame(g, e.currentTarget.querySelector(".spot-cover-art")); }}>
        <span className="spot-cover-art"><GameArt g={g} kind="cover" /></span>
        <span className="shine" aria-hidden="true" />
        <DropNote on={drop.over} word="cover" />
      </button>
    </section>
  );
}

/** Games played lately, as wide banners with their logos. As many as fit show at once; the arrows either side (or the
 * arrow keys, or a swipe) page through the rest. It never scrolls. */
function Lately({ games }: { games: Game[] }) {
  const view = useRef<HTMLDivElement>(null);
  const track = useRef<HTMLDivElement>(null);
  const [per, setPer] = useState(4);
  const [at, setAt] = useState(0);
  useLayoutEffect(() => {
    const el = view.current;
    if (!el) return;
    const fit = () => {
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      const gap = parseFloat(getComputedStyle(track.current ?? el).columnGap) || rem;
      setPer(Math.max(1, Math.floor((el.clientWidth + gap) / (19 * rem + gap))));
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const max = Math.max(0, games.length - per);
  const a = Math.min(at, max);
  const page = (d: number) => setAt(Math.max(0, Math.min(max, a + d * per)));
  // a tile that gets the focus brings its page along
  const focus = (e: ReactFocusEvent) => {
    const i = Number((e.target as HTMLElement).closest<HTMLElement>("[data-i]")?.dataset.i ?? NaN);
    if (Number.isNaN(i)) return;
    if (i < a) setAt(i);
    else if (i >= a + per) setAt(i - per + 1);
  };
  const keys = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if ((e.key !== "ArrowLeft" && e.key !== "ArrowRight") || e.altKey || e.ctrlKey) return;
    const items = [...e.currentTarget.querySelectorAll<HTMLElement>(".tile-b")];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (i < 0) return;
    e.preventDefault();
    items[Math.max(0, Math.min(items.length - 1, i + (e.key === "ArrowRight" ? 1 : -1)))]?.focus();
  };
  const swipe = useRef<{ id: number; x: number } | null>(null);
  return (
    <div className="lately">
      {max > 0 && (
        <button type="button" className="lately-arrow lately-prev" aria-label="Earlier games" title="Earlier games" disabled={a === 0} onClick={() => page(-1)}>
          <Icon name="left" />
        </button>
      )}
      <div className="lately-view" ref={view}
        onPointerDown={(e) => { if (e.pointerType === "touch") swipe.current = { id: e.pointerId, x: e.clientX }; }}
        onPointerUp={(e) => { const s = swipe.current; swipe.current = null; if (s?.id === e.pointerId && Math.abs(e.clientX - s.x) > 40) page(e.clientX < s.x ? 1 : -1); }}
        onPointerCancel={() => { swipe.current = null; }}>
        <div className="lately-track" role="list" ref={track} style={{ "--per": per, "--at": a } as CSSProperties} onFocus={focus} onKeyDown={keys}>
          {games.map((g, i) => <Tile key={g.id} g={g} i={i} />)}
        </div>
      </div>
      {max > 0 && (
        <button type="button" className="lately-arrow lately-next" aria-label="More games" title="More games" disabled={a >= max} onClick={() => page(1)}>
          <Icon name="right" />
        </button>
      )}
    </div>
  );
}

const Tile = memo(function Tile({ g, i }: { g: Game; i: number }) {
  const run = useRunning().some((r) => r.id === g.id);
  const drop = useArtDrop(g, "hero");
  return (
    <div role="listitem" data-i={i} data-id={g.id} className={`ltile${run ? " running" : ""}${drop.over ? " drop-on" : ""}`} {...drop.props}
      onPointerEnter={() => { drop.props.onPointerEnter(); hoverOn(g.id); }} onPointerLeave={(e) => { drop.props.onPointerLeave(e); hoverOff(); }}>
      <button type="button" className="tile-b" title={`${displayName(g)}. Click to open, double-click to play`}
        onClick={(e) => { armPlay(g, e); openGame(g); }} onContextMenu={menuAt(g)}
        onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); void play(g); } }}>
        <span className="tile-art"><GameArt g={g} kind="hero" /></span>
        <span className="tile-logo"><GameArt g={g} kind="logo" /></span>
        <span className="tile-when">{run ? "Playing" : g.lastPlayed ? timeAgo(g.lastPlayed) : ""}</span>
        <DropNote on={drop.over} word="banner" />
      </button>
      {!run && <CardPlay g={g} />}
    </div>
  );
});

/** Play over a picture, shown while the pointer is on it. */
function CardPlay({ g, label = "Play" }: { g: Game; label?: string }) {
  return (
    <button type="button" className="card-play" aria-label={`Play ${displayName(g)}`} title={`Play ${displayName(g)}`} tabIndex={-1}
      onClick={(e) => { void play(g); fired(e, { n: 12, reach: 48 }); }} onContextMenu={menuHandler(() => playButtonMenu(g))}>
      <Icon name="play" /><span className="card-play-t">{label}</span>
    </button>
  );
}

/** A group's cover: the art its versions share (Minecraft's, for Modrinth instances), or its name and how many it
 * holds as a big number when there's none. `kind` "hero" is the banner on its page. */
export function GroupArt({ grp, kind = "cover" }: { grp: GameGroup; kind?: "cover" | "hero" }) {
  const first = grp.games[0]!;
  const n = grp.games.length;
  const stand = kind === "hero" ? <span className="art-stand art-stand-hero" aria-hidden="true" /> : (
    <span className="art-stand art-stand-cover art-stand-group" style={{ "--hue": nameHue(grp.name) } as CSSProperties} aria-hidden="true">
      <span className="art-stand-t">{grp.name}</span>
      <span className="group-n"><b>{n}</b>{n === 1 ? "instance" : "instances"}</span>
    </span>
  );
  return <LazyImg key={`${first.id}-${kind}-${first.artRev}`} src={artUrl(kind, first.id, first.artRev)} alt="" fallback={stand} />;
}

/** Versions of one game as one card. A click opens the page with each of them; Play starts the one played last. */
const GroupCard = memo(function GroupCard({ grp, i }: { grp: GameGroup; i: number }) {
  const live = useRunning();
  const run = grp.games.find((g) => live.some((r) => r.id === g.id));
  const last = grp.games[0]!;
  const open = (from?: Element | null) => openGame({ id: grp.key }, from);
  const menu = menuHandler(() => groupMenu(grp));
  const ref = useRef<HTMLDivElement>(null);
  useTilt(ref);
  return (
    <div role="listitem" ref={ref} data-id={grp.key} style={{ "--i": i } as CSSProperties} className={`gcard group${run ? " running" : ""}`}
      onPointerEnter={() => hoverOn(last.id)} onPointerLeave={hoverOff}>
      <button type="button" className="card-b" title={`${grp.name}: ${grp.games.map(displayName).join(", ")}. Enter or double-click plays ${displayName(last)}`}
        onClick={(e) => { armPlay(last, e); open(e.currentTarget.querySelector(".card-art")); }} onContextMenu={menu}
        onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); void play(last); } }}>
        <span className="card-cover">
          <span className="card-art"><GroupArt grp={grp} /></span>
          <span className="shine" aria-hidden="true" />
          {run && <span className="card-tags" aria-hidden="true"><span className="card-live"><span className="live-dot" />Playing</span></span>}
        </span>
        <span className="card-name">
          <span className="card-t">{grp.name}</span>
          <span className="card-s">{run ? `Playing ${displayName(run)}` : last.lastPlayed ? `${displayName(last)}, ${timeAgo(last.lastPlayed)}` : `${grp.games.length} instances`}</span>
        </span>
      </button>
      {!run && <CardPlay g={last} />}
    </div>
  );
});

/** What a search result shows under its name when the name isn't what matched. */
const hitWhy = (h: Hit) => (h.why && h.why !== "Hidden" ? h.why : undefined);

/** One game. The cover leans toward the pointer and catches a little light (ui/tilt.ts). In search results `why` says
 *  what matched, and a hidden game says it's hidden. */
export const Card = memo(function Card({ g, i, why }: { g: Game; i: number; why?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const run = useRunning().some((r) => r.id === g.id);
  const l = launching.use();
  const starting = l?.id === g.id ? l : null;
  const drop = useArtDrop(g, "cover");
  useTilt(ref);
  const st = g.status;
  const pct = st?.total ? Math.min(1, (st.done ?? 0) / st.total) : null;
  const said = shortStatus(g);
  const sub = run ? "Playing" : starting ? stepText(starting, g) : !g.installed ? said || "Not installed" : said ? said : why ?? (g.lastPlayed ? timeAgo(g.lastPlayed) : sourceName(g.source));
  const hid = g.user.hidden;
  return (
    <div role="listitem" ref={ref} data-id={g.id} style={{ "--i": i } as CSSProperties} {...drop.props}
      className={`gcard${g.installed ? "" : " off"}${hid ? " hid" : ""}${run ? " running" : ""}${starting ? " starting" : ""}${drop.over ? " drop-on" : ""}`}
      onPointerEnter={() => { drop.props.onPointerEnter(); hoverOn(g.id); }} onPointerLeave={(e) => { drop.props.onPointerLeave(e); hoverOff(); }}>
      <button type="button" className="card-b" title={`${displayName(g)}${g.installed ? "" : " (not installed)"}${hid ? " (hidden from the library)" : ""}. ${starting ? `${stepText(starting, g, true)} ` : st ? `${statusText(g)} ` : ""}Enter or double-click plays`}
        onClick={(e) => { armPlay(g, e); openGame(g, e.currentTarget.querySelector(".card-art")); }} onContextMenu={menuAt(g)}
        onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); void play(g); } }}>
        <span className="card-cover">
          <span className="card-art"><GameArt g={g} kind="cover" /></span>
          <span className="shine" aria-hidden="true" />
          {(g.user.favorite || run || hid) && (
            <span className="card-tags" aria-hidden="true">
              {run && <span className="card-live"><span className="live-dot" />Playing</span>}
              {hid && !run && <span className="card-hid"><Icon name="hide" />Hidden</span>}
              {g.user.favorite && !run && <span className="card-fav"><Icon name="star" /></span>}
            </span>
          )}
          {pct !== null && <span className="card-prog" aria-hidden="true"><span style={{ transform: `scaleX(${pct})` }} /></span>}
          <DropNote on={drop.over} word="cover" />
        </span>
        <span className="card-name">
          <span className="card-t">{displayName(g)}</span>
          <span className={`card-s${said ? ` st-${st!.state}` : ""}`}>{sub}</span>
        </span>
      </button>
      {g.installed && !run && <CardPlay g={g} />}
    </div>
  );
});

/** Arrow keys move between cards by where they sit on screen; up from the top row goes back to the search box. */
export function gridKeys(e: ReactKeyboardEvent<HTMLElement>) {
  if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(e.key) || e.altKey || e.ctrlKey) return;
  const items = [...e.currentTarget.querySelectorAll<HTMLElement>(".card-b")];
  const i = items.indexOf(document.activeElement as HTMLElement);
  if (i < 0) return;
  e.preventDefault();
  let j = i;
  if (e.key === "ArrowLeft") j = i - 1;
  else if (e.key === "ArrowRight") j = i + 1;
  else if (e.key === "Home") j = 0;
  else if (e.key === "End") j = items.length - 1;
  else {
    const dir = e.key === "ArrowDown" ? 1 : -1;
    const r = items[i]!.getBoundingClientRect();
    const cx = r.left + r.width / 2;
    let best = -1, bestTop = 0, bestD = Infinity;
    for (let k = i + dir; k >= 0 && k < items.length; k += dir) {
      const b = items[k]!.getBoundingClientRect();
      if (Math.abs(b.top - r.top) < 4) continue;
      if (best >= 0 && Math.abs(b.top - bestTop) > 4) break;
      const d = Math.abs(b.left + b.width / 2 - cx);
      if (d < bestD) { best = k; bestTop = b.top; bestD = d; }
    }
    if (best < 0) { if (dir < 0) document.getElementById("find")?.focus(); return; }
    j = best;
  }
  const to = items[Math.max(0, Math.min(items.length - 1, j))];
  to?.focus();
  to?.scrollIntoView({ block: "nearest" });
}
