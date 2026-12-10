// One game: its banner and Play, what Lobby knows about it, the pages that open with it, and its own settings.
import { useEffect, useRef, useState } from "react";
import { open as pickFile } from "@tauri-apps/plugin-dialog";
import { api, artUrl, displayName, errorText, sourceName, type BookmarkFolder, type Game, type Link } from "../lib/api";
import { act, setTab, setUser, useGame, useLibrary, useRoute, useRunning } from "../lib/store";
import { Badge, Button, Checkbox, Empty, IconButton, Panel, Progress, Row, Segmented, Select, Spinner, Tabs, TextField, Toggle, formatBytes, timeAgo } from "../ui/kit";
import { Icon, type IconName } from "../ui/Icon";
import { GameArt } from "../ui/GameArt";
import { PlayButton } from "../ui/PlayButton";
import { openMenu } from "../ui/ContextMenu";
import { toast } from "../ui/toast";
import { gameMenu } from "./menus";
import { editArt, editCollections } from "./dialogs";
import { hours } from "./Library";

const ACTIONS: Array<{ id: string; label: string; icon: IconName; tip: string }> = [
  { id: "folder", label: "Folder", icon: "folder", tip: "Open the install folder" },
  { id: "store", label: "Store", icon: "web", tip: "Open its store page" },
  { id: "achievements", label: "Achievements", icon: "trophy", tip: "Open its achievements on Steam" },
  { id: "verify", label: "Verify", icon: "check", tip: "Steam checks the files and fixes missing or damaged ones" },
];

export function GamePage() {
  const route = useRoute();
  const g = useGame(route.id);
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
    return lib ? <div className="page"><Empty icon="search" title="That game isn't here any more">It may have been uninstalled or removed from Lobby.</Empty></div>
      : <div className="page center-wait"><Spinner /> Reading the library</div>;
  }
  const tab = (route.tab as "about" | "pages" | "options") || "about";
  return (
    <div className="page gp" ref={scroller}>
      <header className="gp-hero" onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
        <div className="gp-hero-art" aria-hidden="true"><GameArt g={g} kind="hero" /></div>
        <div className="gp-hero-logo"><GameArt g={g} kind="logo" /></div>
        <IconButton className="gp-art-btn" icon="image" label="Change art" onClick={() => editArt(g)} />
      </header>
      <div className="gp-bar">
        <PlayButton g={g} big />
        <Facts g={g} />
        <span className="gp-bar-sp" />
        {g.launcher && g.actions.includes("launcher") && (
          <Button icon="external" onClick={() => void act(g, "launcher")} title={`Open ${displayName(g)} in ${g.launcher}`}>{g.launcher}</Button>
        )}
        {ACTIONS.filter((a) => g.actions.includes(a.id)).map((a) => <IconButton key={a.id} icon={a.icon} label={a.tip} onClick={() => void act(g, a.id)} />)}
        <IconButton icon={g.user.favorite ? "star" : "star"} on={g.user.favorite} label={g.user.favorite ? "Take out of favourites" : "Add to favourites"} onClick={() => void setUser(g, { favorite: !g.user.favorite })} />
        <IconButton icon="more" label="More" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu({ x: r.right - 220, y: r.bottom + 4 }, gameMenu(g)); }} />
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
  const st = g.status;
  if (!st) return null;
  const pct = st.total ? (st.done ?? 0) / st.total : null;
  const words: Record<string, string> = {
    downloading: "Downloading", installing: "Installing", update: "An update is waiting", queued: "Queued in Steam", paused: "Paused in Steam",
    verifying: "Steam is checking the files", uninstalling: "Uninstalling", broken: "Needs repair",
  };
  return (
    <div className={`gp-status st-${st.state}`}>
      <Icon name={st.state === "broken" ? "warn" : st.state === "update" ? "update" : "downloads"} />
      <span className="gp-status-t">{words[st.state] ?? st.state}{st.total ? ` · ${formatBytes(st.done ?? 0)} of ${formatBytes(st.total)}` : ""}{st.note ? `. ${st.note}` : ""}</span>
      {pct !== null && <Progress value={pct} />}
      <Button size="sm" onClick={() => void act(g, st.state === "broken" ? "verify" : "update")}>{st.state === "broken" ? "Verify files" : `Open ${g.launcher ?? "the launcher"}`}</Button>
    </div>
  );
}

function About({ g }: { g: Game }) {
  const lib = useLibrary();
  const owners = (lib?.accounts ?? []).filter((a) => g.owners.includes(a.id64));
  const tools = g.extras.filter((e) => e.kind === "tool");
  const plays = g.extras.filter((e) => e.kind === "play");
  return (
    <div className="gp-grid">
      <Panel title="Details" icon="info">
        <dl className="kv">
          <dt>From</dt><dd>{sourceName(g.source)}{g.detail ? ` · ${g.detail}` : ""}</dd>
          {g.installDir && <><dt>Folder</dt><dd><button type="button" className="linkish mono" onClick={() => void act(g, "folder")} title="Open the folder">{g.installDir}</button></dd></>}
          {g.exe && <><dt>Program</dt><dd className="mono">{g.exe.split(/[\\/]/).pop()}</dd></>}
          {g.steamApp && <><dt>Steam app</dt><dd className="mono">{g.steamApp}</dd></>}
          {g.user.collections.length > 0 && <><dt>Collections</dt><dd>{g.user.collections.join(", ")}</dd></>}
          {g.user.trackedMinutes > 0 && g.source !== "steam" && <><dt>Seen by Lobby</dt><dd>{hours(g.user.trackedMinutes)}</dd></>}
        </dl>
      </Panel>
      {owners.length > 0 && (
        <Panel title="Steam accounts that own it" icon="user">
          <ul className="owner-list">
            {owners.map((a) => (
              <li key={a.id64} className="owner">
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
      {(g.gachamod || plays.length > 0 || tools.length > 0) && (
        <Panel title="Other ways to start" icon="zap">
          <ul className="extra-list">
            {g.gachamod && <li><Icon name="mods" /><span>gachamod starts it with your mods on</span><Button size="sm" onClick={() => void api.play(g.id, { via: "mods" }).catch((e) => toast(errorText(e), true))}>Play with mods</Button></li>}
            {plays.map((e) => <li key={e.id}><Icon name="zap" /><span>{e.label}</span><Button size="sm" onClick={() => void api.play(g.id, { via: e.id }).catch((x) => toast(errorText(x), true))}>Start</Button></li>)}
            {tools.map((e) => <li key={e.id}><Icon name="tool" /><span>{e.label}</span><Button size="sm" onClick={() => void act(g, `extra:${e.id}`)}>Open</Button></li>)}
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
    try { setFolders(await api.bookmarks()); } catch (e) { toast(errorText(e), true); }
    setLoading(false);
  };
  const move = (i: number, d: number) => { const n = [...links]; const [x] = n.splice(i, 1); n.splice(i + d, 0, x!); save(n); };
  return (
    <div className="gp-grid">
      <Panel title="Pages" icon="web" count={links.length} actions={links.length > 0 && <Button size="sm" icon="external" onClick={() => void act(g, "links")}>Open them now</Button>}>
        <Row label="When the game starts" hint="Lobby's browser keeps them together in tabs, in a window of its own.">
          <Segmented value={(g.user.linksOpen || "lobby") as "lobby" | "browser" | "off"} onChange={(v) => void setUser(g, { linksOpen: v })} size="sm"
            options={[{ value: "lobby", label: "Lobby's browser" }, { value: "browser", label: "My browser" }, { value: "off", label: "Don't open" }]} />
        </Row>
        {links.length === 0 ? <p className="hint">No pages yet. Add a build planner, an interactive map, or a wiki below, or bring in a bookmark folder.</p> : (
          <ul className="link-list">
            {links.map((l, i) => (
              <li key={`${l.url}-${i}`} className="link-row">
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
                <Button size="sm" onClick={() => { const have = new Set(links.map((l) => l.url)); save([...links, ...f.links.filter((l) => !have.has(l.url))]); toast(`Added ${f.links.filter((l) => !have.has(l.url)).length} pages.`, "info"); }}>Add all</Button>
              </li>
            ))}
          </ul>
        )}
      </Panel>
    </div>
  );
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
  const toolChoices = (lib?.games ?? []).filter((x) => x.id !== g.id && x.installed && (x.kind === "app" || x.user.collections.includes("Tools")));
  const pickProgram = async () => {
    const f = await pickFile({ multiple: false, filters: [{ name: "Programs and shortcuts", extensions: ["exe", "lnk", "bat", "cmd", "url"] }] });
    if (typeof f === "string") void setUser(g, { playWith: f });
  };
  return (
    <div className="gp-grid">
      <Panel title="Starting" icon="play">
        <Row label="Launch options" hint={g.source === "steam" ? "Added to the ones you set in Steam." : "Added after the program's own."}>
          <TextField value={args} onChange={setArgs} onBlur={() => args !== g.user.args && void setUser(g, { args })} placeholder="-dx11 -skipintro" mono />
        </Row>
        {g.source === "steam" && accounts.length > 1 && (
          <Row label="Steam account" hint="Play signs Steam in to this one first.">
            <Select value={g.user.account ?? ""} onChange={(v) => void setUser(g, { account: v || null })}
              options={[{ value: "", label: "An account that owns it" }, ...accounts.map((a) => ({ value: a.id64, label: `${a.persona}${g.owners.includes(a.id64) ? "" : " (may not own it)"}` }))]} />
          </Row>
        )}
        {g.gachamod && (
          <Row label="Play with mods" hint="Play starts it through gachamod. The arrow beside Play still has the other way.">
            <Toggle checked={g.user.modsDefault} onChange={(v) => void setUser(g, { modsDefault: v })} />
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
        <Row label="Name" hint={`Lobby found "${g.name}".`}>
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
