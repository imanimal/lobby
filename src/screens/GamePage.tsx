// One game: its banner, cover, and logo (each takes a dropped or pasted picture), Play, what Lobby knows about it, the
// pages that open with it, and its own settings.
import { useEffect, useRef, useState, type MouseEvent as ReactMouseEvent, type RefObject } from "react";
import { open as pickFile } from "@tauri-apps/plugin-dialog";
import { api, artUrl, displayName, sourceName, type BookmarkFolder, type Game, type Link } from "../lib/api";
import { act, fail, play, setTab, setUser, updateGames, updatesHere, useActing, useEpic, useGame, useLibrary, useRunning, useUpdating } from "../lib/store";
import { amountText, fraction, pendingText, statusText } from "../lib/status";
import { Badge, Button, Checkbox, Empty, IconButton, Panel, Progress, Row, Segmented, Select, Spinner, Tabs, TextField, Toggle, formatBytes, timeAgo } from "../ui/kit";
import { Icon, type IconName } from "../ui/Icon";
import { DropNote, GameArt } from "../ui/GameArt";
import { useArtDrop } from "../ui/artDrop";
import { PlayButton } from "../ui/PlayButton";
import { menuHandler, openMenu } from "../ui/ContextMenu";
import { toast } from "../ui/toast";
import { useArrival, useTilt } from "../ui/tilt";
import { burst, spring } from "../ui/fx";
import { accountMenu, extraMenu, gameMenu, linkMenu } from "./menus";
import { editArt, editCollections } from "./dialogs";
import { defaultWay, hours, playWays } from "../lib/games";

const ACTIONS: Array<{ id: string; label: string; icon: IconName; tip: string }> = [
  { id: "folder", label: "Folder", icon: "folder", tip: "Open the install folder" },
  { id: "store", label: "Store", icon: "web", tip: "Open its store page" },
  { id: "achievements", label: "Achievements", icon: "trophy", tip: "Open its achievements on Steam" },
  { id: "verify", label: "Verify", icon: "check", tip: "Steam checks the files and fixes missing or damaged ones" },
];

export function GamePage({ id, tab: openTab }: { id?: string; tab?: string }) {
  const g = useGame(id);
  const lib = useLibrary();
  const scroller = useRef<HTMLDivElement>(null);
  // the banner drifts slower than the page as it scrolls
  useEffect(() => {
    const el = scroller.current?.closest(".view");
    if (!el) return;
    const art = scroller.current?.querySelector<HTMLElement>(".gp-hero-art");
    const f = () => { if (art) art.style.transform = `translate3d(0, ${Math.min(el.scrollTop * 0.35, 200)}px, 0)`; };
    el.addEventListener("scroll", f, { passive: true });
    return () => el.removeEventListener("scroll", f);
  }, [g?.id]);
  if (!g) {
    return lib ? <div className="page"><Empty icon="search" title="That game isn't here any more">It may have been uninstalled or removed from nogames.</Empty></div>
      : <div className="page center-wait"><Spinner /> Reading the library</div>;
  }
  return <Page g={g} tab={(openTab as "about" | "pages" | "options") || "about"} scroller={scroller} />;
}

function Page({ g, tab, scroller }: { g: Game; tab: "about" | "pages" | "options"; scroller: RefObject<HTMLDivElement | null> }) {
  const hero = useArtDrop(g, "hero");
  const cover = useArtDrop(g, "cover");
  const logo = useArtDrop(g, "logo");
  const coverRef = useRef<HTMLButtonElement>(null);
  useTilt(coverRef, { x: 16, y: 12 });
  useArrival(coverRef);
  const menu = (e: ReactMouseEvent) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); };
  return (
    <div className="page gp" ref={scroller}>
      <header className={`gp-hero${hero.over ? " drop-on" : ""}`} onContextMenu={menu} {...hero.props}>
        <div className="gp-hero-art" aria-hidden="true"><GameArt g={g} kind="hero" /></div>
        <DropNote on={hero.over} word="banner" />
      </header>
      <div className="gp-head">
        <button type="button" ref={coverRef} className={`gp-cover${cover.over ? " drop-on" : ""}`} {...cover.props} onClick={() => editArt(g)} onContextMenu={menu}
          title="Change the art. You can also drop a picture on the cover, banner, or logo, or paste one with Ctrl+V">
          <span className="gp-cover-art"><GameArt g={g} kind="cover" /></span>
          <span className="shine" aria-hidden="true" />
          <DropNote on={cover.over} word="cover" />
        </button>
        <div className="gp-id">
          <div className={`gp-logo${logo.over ? " drop-on" : ""}`} {...logo.props}>
            <GameArt g={g} kind="logo" />
            <DropNote on={logo.over} word="logo" />
          </div>
          <div className="gp-bar">
            <PlayButton g={g} big autoFocus />
            {g.launcher && g.actions.includes("launcher") && (
              <ActButton g={g} action="launcher" icon="external" title={`Open ${displayName(g)} in ${g.launcher}`}>{g.launcher}</ActButton>
            )}
            {ACTIONS.filter((a) => g.actions.includes(a.id)).map((a) => <ActIcon key={a.id} g={g} action={a.id} icon={a.icon} label={a.tip} />)}
            <IconButton icon="star" on={g.user.favorite} label={g.user.favorite ? "Take out of favourites" : "Add to favourites"}
              onClick={(e) => {
                const on = !g.user.favorite;
                void setUser(g, { favorite: on });
                if (on) { spring(e.currentTarget, 1.12); burst(e.currentTarget, { tone: "fav", n: 12, reach: 44 }); }
              }} />
            <IconButton icon="more" label="More" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu({ x: r.right - 220, y: r.bottom + 4 }, gameMenu(g)); }} />
          </div>
          <Facts g={g} />
        </div>
      </div>
      <StatusStrip g={g} />
      <Tabs value={tab} onChange={setTab} tabs={[
        { value: "about", label: "About", icon: "info" },
        { value: "pages", label: "Pages", icon: "web", count: g.user.links.length || undefined, title: "Web pages that open with the game: build planners, maps, wikis" },
        { value: "options", label: "Options", icon: "sliders" },
      ]} />
      <div className="gp-body">
        {tab === "about" && <About g={g} />}
        {tab === "pages" && <Pages g={g} />}
        {tab === "options" && <Options g={g} />}
      </div>
    </div>
  );
}

/** A button that runs one of the game's actions and stays busy until it went through (lib/store.ts `act`). */
function ActButton({ g, action, ...rest }: Omit<Parameters<typeof Button>[0], "onClick" | "busy"> & { g: Game; action: string }) {
  const busy = useActing(g.id, action);
  return <Button {...rest} busy={busy} onClick={() => void act(g, action)} />;
}
function ActIcon({ g, action, icon, label }: { g: Game; action: string; icon: IconName; label: string }) {
  const busy = useActing(g.id, action);
  return <IconButton icon={icon} label={label} busy={busy} onClick={() => void act(g, action)} />;
}

function Facts({ g }: { g: Game }) {
  const run = useRunning().find((r) => r.id === g.id);
  return (
    <dl className="gp-facts">
      {run ? <div><dt>Playing</dt><dd>since {new Date(run.since * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}</dd></div>
        : g.lastPlayed ? <div><dt>Last played</dt><dd>{timeAgo(g.lastPlayed)}</dd></div> : null}
      {g.playtime ? <div><dt>Play time</dt><dd>{hours(g.playtime)}</dd></div> : null}
      {g.size ? <div><dt>Size</dt><dd>{formatBytes(g.size)}</dd></div> : null}
    </dl>
  );
}

function StatusStrip({ g }: { g: Game }) {
  const epic = useEpic();
  const pending = useUpdating().has(g.id);
  const st = g.status;
  const fix = st?.state === "broken" && g.actions.includes("verify");
  const action = fix ? "verify" : st?.state === "update" ? "update" : "launcher";
  const acting = useActing(g.id, action);
  if (!st) return null;
  const pct = fraction(st);
  const n = amountText(st);
  const working = pending || ["downloading", "installing", "verifying", "uninstalling"].includes(st.state);
  const launcher = g.launcher && g.actions.includes("launcher");
  return (
    <div className={`gp-status st-${st.state}`} role="status">
      <Icon name={st.state === "broken" ? "warn" : st.state === "update" ? "update" : "downloads"} />
      <span className="gp-status-t">{pending ? pendingText(g, epic) : statusText(g, epic)}{n && !pending ? ` ${n}.` : ""}</span>
      {pct !== null && !pending ? <Progress value={pct} label={n} /> : working ? <Progress value={null} /> : null}
      {st.state === "update" && updatesHere(g, epic)
        ? <Button size="sm" icon="update" busy={pending} onClick={() => void updateGames([g])}>{pending ? "Updating" : "Update now"}</Button>
        : fix || (launcher && (["update", "broken", "paused", "queued"].includes(st.state) || !updatesHere(g, epic)))
          ? <Button size="sm" icon={fix ? "check" : "external"} busy={acting} onClick={() => void act(g, action)}>{fix ? "Verify files" : `Open ${g.launcher}`}</Button>
          : null}
    </div>
  );
}

function About({ g }: { g: Game }) {
  const lib = useLibrary();
  const owners = (lib?.accounts ?? []).filter((a) => g.owners.includes(a.id64));
  const tools = g.extras.filter((e) => e.kind === "tool");
  // its mod managers, the one its menu opens first
  const managers = g.extras.filter((e) => e.kind === "manager");
  const plays = g.extras.filter((e) => e.kind === "play" || e.kind === "launch");
  return (
    <div className="gp-grid">
      <Panel title="Details" icon="info">
        <dl className="kv">
          <dt>From</dt><dd>{sourceName(g.source)}{g.detail ? ` · ${g.detail}` : ""}</dd>
          {g.installDir && <><dt>Folder</dt><dd><button type="button" className="linkish mono" onClick={() => void act(g, "folder")} title="Open the folder">{g.installDir}</button></dd></>}
          {g.exe && <><dt>Program</dt><dd className="mono">{g.exe.split(/[\\/]/).pop()}</dd></>}
          {g.steamApp && <><dt>Steam app</dt><dd className="mono">{g.steamApp}</dd></>}
          {g.user.collections.length > 0 && <><dt>Collections</dt><dd>{g.user.collections.join(", ")}</dd></>}
          {g.user.trackedMinutes > 0 && g.source !== "steam" && <><dt>Tracked here</dt><dd>{hours(g.user.trackedMinutes)}</dd></>}
        </dl>
      </Panel>
      {owners.length > 0 && (
        <Panel title="Steam accounts that own it" icon="user">
          <ul className="owner-list">
            {owners.map((a) => (
              <li key={a.id64} className="owner" onContextMenu={menuHandler(() => [
                g.installed && { label: `Play as ${a.persona}`, icon: "play", onClick: () => void play(g, { account: a.id64 }) },
                { label: "Play signs in to this one", checked: g.user.account === a.id64, onClick: () => void setUser(g, { account: g.user.account === a.id64 ? null : a.id64 }) },
                "-",
                ...accountMenu(a),
              ])}>
                {a.hasAvatar ? <img src={artUrl("avatar", a.id64)} alt="" /> : <Icon name="user" />}
                <span className="owner-n">{a.persona}</span>
                {a.signedIn && <Badge tone="ok">Signed in</Badge>}
                {g.user.account === a.id64 && <Badge tone="accent">Plays with this one</Badge>}
              </li>
            ))}
          </ul>
          <p className="hint">Play signs Steam in to one of these first if another account is signed in.</p>
        </Panel>
      )}
      {(g.gachamod || plays.length > 0 || tools.length > 0 || managers.length > 0) && (
        <Panel title="Other ways to start" icon="zap">
          <ul className="extra-list">
            {g.gachamod && <li onContextMenu={menuHandler(() => extraMenu(g, "mods"))}><Icon name="mods" /><span>gachamod starts it with your mods on</span><Button size="sm" onClick={() => void play(g, { via: "mods" })}>Play with mods</Button></li>}
            {plays.map((e) => <li key={e.id} onContextMenu={menuHandler(() => extraMenu(g, e.id))}><Icon name={e.kind === "launch" ? "play" : "zap"} /><span>{e.label}</span><Button size="sm" onClick={() => void play(g, { via: e.id })}>Start</Button></li>)}
            {managers.map((e, i) => (
              <li key={e.id} onContextMenu={menuHandler(() => [
                { label: `Open ${e.label}`, icon: "tool", onClick: () => void act(g, `extra:${e.id}`) },
                i > 0 && { label: "Make it this game's mod manager", icon: "check", title: "Its menu opens this one from then on", onClick: () => void setUser(g, { manager: e.id.slice(4) }) },
              ])}>
                <Icon name="tool" /><span>{e.label}{i === 0 && managers.length > 1 ? ", the mod manager its menu opens" : ", a mod manager that has it"}</span>
                <ActButton size="sm" g={g} action={`extra:${e.id}`}>Open</ActButton>
              </li>
            ))}
            {tools.map((e) => <li key={e.id} onContextMenu={menuHandler(() => extraMenu(g, e.id))}><Icon name="tool" /><span>{e.label}</span><ActButton size="sm" g={g} action={`extra:${e.id}`}>Open</ActButton></li>)}
          </ul>
        </Panel>
      )}
    </div>
  );
}

/** Pages that open with the game, in Lobby's own browser window or your default browser. */
function Pages({ g }: { g: Game }) {
  const [title, setTitle] = useState("");
  const [url, setUrl] = useState("");
  const [folders, setFolders] = useState<BookmarkFolder[] | null>(null);
  const [loading, setLoading] = useState(false);
  const links = g.user.links;
  const save = (next: Link[]) => void setUser(g, { links: next });
  const add = () => {
    const u = url.trim();
    if (!u) return;
    const full = /^[a-z]+:\/\//i.test(u) ? u : `https://${u}`;
    save([...links, { title: title.trim() || full.replace(/^https?:\/\/(www\.)?/, "").split("/")[0]!, url: full }]);
    setTitle(""); setUrl("");
  };
  const loadFolders = async () => {
    setLoading(true);
    try { setFolders(await api.bookmarks()); } catch (e) { fail("nogames couldn't read your browsers' bookmarks.", e, "Close the browser and try again, since some lock their bookmarks while open."); }
    setLoading(false);
  };
  const move = (i: number, d: number) => { const n = [...links]; const [x] = n.splice(i, 1); n.splice(i + d, 0, x!); save(n); };
  return (
    <div className="gp-grid">
      <Panel title="Pages" icon="web" count={links.length} actions={links.length > 0 && <ActButton size="sm" icon="external" g={g} action="links">Open them now</ActButton>}>
        <Row label="When the game starts" hint="The built-in browser keeps them together in tabs, in a window of its own.">
          <Segmented value={(g.user.linksOpen || "lobby") as "lobby" | "browser" | "off"} onChange={(v) => void setUser(g, { linksOpen: v })} size="sm"
            options={[{ value: "lobby", label: "Built-in browser" }, { value: "browser", label: "My browser" }, { value: "off", label: "Don't open" }]} />
        </Row>
        {links.length === 0 ? <p className="hint">No pages yet. Add a build planner, an interactive map, or a wiki below, or bring in a bookmark folder.</p> : (
          <ul className="link-list">
            {links.map((l, i) => (
              <li key={`${l.url}-${i}`} className="link-row" onContextMenu={menuHandler(() => linkMenu(g, i))}>
                <Icon name="link" />
                <span className="link-t" title={l.url}>{l.title || l.url}<span className="link-u">{safeHost(l.url)}</span></span>
                <IconButton size="sm" icon="up" label="Move up" disabled={i === 0} onClick={() => move(i, -1)} />
                <IconButton size="sm" icon="down" label="Move down" disabled={i === links.length - 1} onClick={() => move(i, 1)} />
                <IconButton size="sm" icon="trash" label="Remove" onClick={() => save(links.filter((_, j) => j !== i))} />
              </li>
            ))}
          </ul>
        )}
        <form className="row-form" onSubmit={(e) => { e.preventDefault(); add(); }}>
          <TextField value={url} onChange={setUrl} placeholder="Address, like bg3.wiki" />
          <TextField value={title} onChange={setTitle} placeholder="Name (optional)" />
          <Button type="submit" icon="plus" disabled={!url.trim()}>Add</Button>
        </form>
      </Panel>
      <Panel title="From your bookmarks" icon="import">
        {folders === null ? (
          <div className="stack">
            <p className="hint">Brings in every link from a bookmark folder in Firefox, Chrome, Edge, Brave, Opera, or Vivaldi.</p>
            <Button icon="import" busy={loading} onClick={() => void loadFolders()}>Read my bookmark folders</Button>
          </div>
        ) : folders.length === 0 ? <p className="hint">No bookmark folders found.</p> : (
          <ul className="bm-list">
            {folders.map((f) => (
              <li key={`${f.browser}/${f.path}`} className="bm-row">
                <Icon name="folder" />
                <span className="bm-t">{f.path}<span className="bm-s">{f.browser} · {f.links.length} links</span></span>
                <Button size="sm" onClick={() => {
                  const have = new Set(links.map((l) => l.url));
                  const fresh = f.links.filter((l) => !have.has(l.url));
                  if (!fresh.length) { toast(`Every page in ${f.path} is already here.`, "info"); return; }
                  save([...links, ...fresh]);
                  toast(fresh.length === 1 ? "Added 1 page." : `Added ${fresh.length} pages.`, "info");
                }}>Add all</Button>
              </li>
            ))}
          </ul>
        )}
      </Panel>
    </div>
  );
}

/** What happens to the launch options typed here, and what the game or Steam adds of its own. */
export function launchHint(g: Game) {
  if (g.source !== "steam") return "Added after the program's own.";
  return g.steamArgs ? <>Added to the ones set in Steam: <code>{g.steamArgs}</code></> : "Added to any you set in Steam.";
}

function safeHost(u: string) { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return u; } }

function Options({ g }: { g: Game }) {
  const lib = useLibrary();
  const [name, setName] = useState(g.user.name ?? "");
  const [args, setArgs] = useState(g.user.args);
  const [notes, setNotes] = useState(g.user.notes);
  const [pwArgs, setPwArgs] = useState(g.user.playWithArgs);
  useEffect(() => { setName(g.user.name ?? ""); setArgs(g.user.args); setNotes(g.user.notes); setPwArgs(g.user.playWithArgs); }, [g.id]); // eslint-disable-line react-hooks/exhaustive-deps
  const accounts = lib?.accounts ?? [];
  const ways = playWays(g);
  const toolChoices = (lib?.games ?? []).filter((x) => x.id !== g.id && x.installed && (x.kind === "app" || x.user.collections.includes("Tools")));
  const pickProgram = async () => {
    const f = await pickFile({ multiple: false, filters: [{ name: "Programs and shortcuts", extensions: ["exe", "lnk", "bat", "cmd", "url"] }] });
    if (typeof f === "string") void setUser(g, { playWith: f });
  };
  return (
    <div className="gp-grid">
      <Panel title="Starting" icon="play">
        <Row label="Launch options" hint={launchHint(g)}>
          <TextField value={args} onChange={setArgs} onBlur={() => args !== g.user.args && void setUser(g, { args })} placeholder="-dx11 -skipintro" mono />
        </Row>
        {g.source === "steam" && accounts.length > 1 && (
          <Row label="Steam account" hint="Play signs Steam in to this one first.">
            <Select value={g.user.account ?? ""} onChange={(v) => void setUser(g, { account: v || null })}
              options={[{ value: "", label: "An account that owns it" }, ...accounts.map((a) => ({ value: a.id64, label: `${a.persona}${g.owners.includes(a.id64) ? "" : " (may not own it)"}` }))]} />
          </Row>
        )}
        {ways.length > 1 && (
          <Row label="Play starts it" hint="The arrow beside Play still has the other ways.">
            <Select value={defaultWay(g).id} onChange={(v) => void setUser(g, { playDefault: v })} options={ways.map((w) => ({ value: w.id, label: w.label }))} />
          </Row>
        )}
        <Row label="Start with another program" hint="For a mod loader or the game's own launcher. Play starts this instead.">
          <span className="row-inline">
            {g.user.playWith ? <span className="mono ellip" title={g.user.playWith}>{g.user.playWith.split(/[\\/]/).pop()}</span> : <span className="hint">None</span>}
            <Button size="sm" icon="folder" onClick={() => void pickProgram()}>Pick</Button>
            {g.user.playWith && <Button size="sm" variant="ghost" onClick={() => void setUser(g, { playWith: null })}>Clear</Button>}
          </span>
        </Row>
        {g.user.playWith && (
          <Row label="Its options">
            <TextField value={pwArgs} onChange={setPwArgs} onBlur={() => pwArgs !== g.user.playWithArgs && void setUser(g, { playWithArgs: pwArgs })} mono />
          </Row>
        )}
        <Row label="Also start" hint="Programs that open along with the game, unless they already run (a recorder, a mod manager, Discord).">
          <div className="stack-sm">
            {toolChoices.length === 0 && <span className="hint">Add a program to the library first (Add games), then tick it here.</span>}
            {toolChoices.slice(0, 40).map((t) => (
              <Checkbox key={t.id} label={displayName(t)} checked={g.user.tools.includes(t.id)}
                onChange={(v) => void setUser(g, { tools: v ? [...g.user.tools, t.id] : g.user.tools.filter((x) => x !== t.id) })} />
            ))}
          </div>
        </Row>
      </Panel>
      <Panel title="In the library" icon="library">
        <Row label="Name" hint={`Found as "${g.name}".`}>
          <TextField value={name} onChange={setName} onBlur={() => (name.trim() || null) !== g.user.name && void setUser(g, { name: name.trim() || null })} placeholder={g.name} />
        </Row>
        <Row label="Collections"><span className="row-inline"><span>{g.user.collections.join(", ") || "None"}</span><Button size="sm" icon="layers" onClick={() => editCollections(g)}>Change</Button></span></Row>
        <Row label="Art"><Button size="sm" icon="image" onClick={() => editArt(g)}>Change cover, banner, logo, or icon</Button></Row>
        <Row label="Hide from the library" hint="It stays in the finder and under Hidden.">
          <Toggle checked={g.user.hidden} onChange={(v) => void setUser(g, { hidden: v })} />
        </Row>
        <Row label="Notes">
          <TextField multiline rows={4} value={notes} onChange={setNotes} onBlur={() => notes !== g.user.notes && void setUser(g, { notes })} placeholder="Builds, codes, where you left off" />
        </Row>
      </Panel>
    </div>
  );
}
