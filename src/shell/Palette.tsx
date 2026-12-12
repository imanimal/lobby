// Search for everything, from anywhere (Ctrl+K, "/", or Search in the sidebar). A panel in the middle of the window,
// over whatever is open, finds games first, then the screens, things nogames can do, settings by name, Steam accounts,
// and launchers. Enter does the top one: plays a game, opens a screen, runs an action. The groups come in the order of
// their best match, so typing "settings" opens Settings even when some game's name is close.
import { useEffect, useMemo, useRef, useState } from "react";
import { api, artUrl, displayName, sourceName, type Game } from "../lib/api";
import { cell, go, play, rescan, stopGame, switchSteam, updateGames, useLibrary, useRunning, type View } from "../lib/store";
import { search, textScore } from "../lib/search";
import { recentGames } from "../lib/games";
import { openGame } from "../ui/transition";
import { GameArt } from "../ui/GameArt";
import { Icon, type IconName } from "../ui/Icon";
import { LazyImg } from "../ui/LazyImg";
import { menuHandler } from "../ui/ContextMenu";
import { addGames } from "../screens/dialogs";
import { gameMenu } from "../screens/menus";
import { query } from "../screens/Home";
import { VIEW_INFO } from "./names";

export const finding = cell(false);
/** What the search starts with: the letter that opened it, when typing anywhere did. */
let seed = "";
export const openSearch = (text = "") => { seed = text; finding.set(true); };

interface Item {
  key: string;
  group: string;
  label: string;
  sub?: string;
  /** Said at the row's right: a game's state, an action's count. */
  note?: string;
  icon?: IconName;
  game?: Game;
  /** What Enter does, in a word or two, for the hint at the bottom. */
  verb: string;
  run: () => void;
  /** Shift+Enter, for a game: its page. */
  alt?: () => void;
  score: number;
}

const PAGES: Array<[View, string]> = [
  ["library", "home games all"],
  ["downloads", "updates downloading queue patches needs repair"],
  ["storage", "disk space size drives cache free up"],
  ["accounts", "steam epic sign in login password launchers"],
  ["settings", "options preferences theme about version"],
];

/** Settings by the name on their row, with the other words people type for them. */
const SETTINGS: Array<[string, string]> = [
  ["Theme", "look style dot matrix new eridu gradient pocket"],
  ["Dark or light", "scheme mode night day"],
  ["Colour", "accent color"],
  ["Motion", "animation reduce effects tilt"],
  ["Moving background", "shader gradient animated"],
  ["Start with Windows", "startup boot autostart"],
  ["Start in the tray", "hidden minimised startup"],
  ["Close keeps nogames in the tray", "quit exit close button"],
  ["When a game's window shows", "minimise hide stay launch"],
  ["Shortcut to bring up nogames", "hotkey keyboard summon ctrl alt g"],
  ["Show apps", "programs tools not games"],
  ["Game folders", "scan folder library path add folder"],
  ["Find art online", "covers banners images steamgriddb"],
  ["SteamGridDB key", "art api key"],
  ["Update nogames by itself", "auto update automatic version"],
  ["App files", "data folder cache settings file"],
  ["Quit nogames", "exit close"],
];

/** Opens Settings on a row and marks it for a moment, so the eye lands on it. */
function showSetting(label: string) {
  go("settings");
  window.setTimeout(() => {
    const row = [...document.querySelectorAll<HTMLElement>(".kv")].find((r) => r.querySelector(".kv-l")?.textContent?.trim().startsWith(label));
    if (!row) return;
    row.scrollIntoView({ block: "center", behavior: "smooth" });
    row.classList.add("kv-found");
    window.setTimeout(() => row.classList.remove("kv-found"), 2200);
  }, 260);
}

export function Palette() {
  const open = finding.use();
  return open ? <Panel /> : null;
}

function Panel() {
  const lib = useLibrary();
  const live = useRunning();
  const [q, setQ] = useState(seed);
  const [at, setAt] = useState(0);
  const [version, setVersion] = useState("");
  const list = useRef<HTMLDivElement>(null);
  const before = useRef(document.activeElement as HTMLElement | null);
  const close = () => { finding.set(false); before.current?.focus?.(); };
  useEffect(() => { void api.appInfo().then((i) => setVersion(i.version)).catch(() => {}); }, []);

  const groups = useMemo(() => {
    const games = lib?.games ?? [];
    const typed = q.trim();
    const items: Item[] = [];
    const running = (g: Game) => live.some((r) => r.id === g.id);

    // games, best first; with nothing typed, the ones played lately
    const hits = typed ? search(games, typed) : recentGames(games, 5, live).map((g, i) => ({ item: g, score: 100 - i, why: undefined as string | undefined }));
    for (const h of hits.slice(0, 7)) {
      if ("games" in h.item) {
        const grp = h.item;
        items.push({
          key: grp.key, group: "Games", label: grp.name, sub: `${grp.games.length} versions`, game: grp.games[0], verb: "open", score: h.score,
          run: () => go({ view: "game", id: grp.key }),
        });
        continue;
      }
      const g = h.item;
      const on = running(g);
      items.push({
        key: g.id, group: typed ? "Games" : "Played lately", label: displayName(g), game: g, score: h.score,
        sub: [g.launcher ?? sourceName(g.source), h.why, g.user.hidden && "hidden"].filter(Boolean).join(" · "),
        note: on ? "Playing" : !g.installed ? "Not installed" : g.status?.state === "update" ? "Update ready" : undefined,
        verb: on ? "stop" : g.installed ? "play" : "open its page",
        run: () => (on ? void stopGame(g) : g.installed ? void play(g) : openGame(g)),
        alt: () => openGame(g),
      });
    }
    if (typed && hits.length > 7) {
      items.push({
        key: "all", group: "Games", label: `Show all ${hits.length} in the library`, icon: "library", verb: "show them", score: 1,
        run: () => { query.set(typed); go("library"); },
      });
    }

    const add = (it: Omit<Item, "score">, words: string, always = false) => {
      const score = typed ? textScore(typed, [it.label, 1], [words, 0.55]) : always ? 1 : 0;
      if (score > 0) items.push({ ...it, score });
    };
    for (const [v, words] of PAGES) add({ key: `go:${v}`, group: "Go to", label: VIEW_INFO[v].label, icon: VIEW_INFO[v].icon, verb: "open", run: () => go(v) }, words, true);

    const updates = games.filter((g) => g.status?.state === "update");
    if (updates.length) {
      add({
        key: "do:update", group: "Do", label: "Update everything", note: updates.length === 1 ? "1 game" : `${updates.length} games`, icon: "update", verb: "start",
        run: () => { go("downloads"); void updateGames(updates); },
      }, "update all patch games", true);
    }
    add({ key: "do:add", group: "Do", label: "Add games", sub: "Shortcuts nogames found, a program by hand, and games you removed", icon: "plus", verb: "open", run: addGames }, "add game shortcut program removed restore put back", true);
    add({ key: "do:scan", group: "Do", label: "Look for games again", sub: "Reads every launcher and your game folders again", icon: "search", verb: "start", run: () => void rescan() }, "rescan refresh scan library reload");
    add({ key: "do:version", group: "Do", label: version ? `nogames ${version}` : "nogames version", sub: "The version you're running. Settings checks for a newer one", icon: "info", verb: "open", run: () => showSetting("Update nogames by itself") }, "version about update nogames release which");

    for (const [label, words] of SETTINGS) add({ key: `set:${label}`, group: "Settings", label, icon: "settings", verb: "open", run: () => showSetting(label) }, words);

    for (const a of lib?.accounts ?? []) {
      if (a.signedIn) continue;
      add({ key: `acct:${a.id64}`, group: "Steam accounts", label: `Sign Steam in as ${a.persona}`, sub: a.accountName, icon: "user", verb: "switch", run: () => void switchSteam(a) }, `${a.accountName} switch account steam`);
    }
    for (const s of lib?.sources ?? []) {
      const exe = s.exe;
      if (!s.found || !exe) continue;
      add({ key: `open:${s.id}`, group: "Launchers", label: `Open ${s.name}`, icon: "external", verb: "open", run: () => void api.openProgram(exe) }, `${s.name} launcher`);
    }

    // groups in the order of their best match; a game group always holds its own order
    const by = new Map<string, Item[]>();
    for (const it of items) by.set(it.group, [...(by.get(it.group) ?? []), it]);
    const out = [...by.entries()].map(([name, list]) => ({ name, list: name === "Games" || name === "Played lately" ? list : [...list].sort((a, b) => b.score - a.score) }));
    if (typed) out.sort((a, b) => Math.max(...b.list.map((i) => i.score)) - Math.max(...a.list.map((i) => i.score)));
    return out;
  }, [lib, live, q, version]);

  const flat = useMemo(() => groups.flatMap((g) => g.list), [groups]);
  useEffect(() => setAt(0), [q]);
  useEffect(() => { list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }); }, [at, flat]);
  const sel = flat[Math.min(at, flat.length - 1)];
  const fire = (it: Item | undefined, alt = false) => {
    if (!it) return;
    close();
    (alt && it.alt ? it.alt : it.run)();
  };

  let n = -1;
  return (
    <div className="pal-back" onMouseDown={close}>
      <div className="pal" role="dialog" aria-label="Search nogames" onMouseDown={(e) => e.stopPropagation()}>
        <label className="pal-in">
          <Icon name="search" />
          <input autoFocus type="text" value={q} spellCheck={false} autoComplete="off" placeholder="Search games, screens, settings, and things to do"
            role="combobox" aria-expanded="true" aria-controls="pal-list" aria-activedescendant={sel ? `pal-${sel.key}` : undefined}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") { e.preventDefault(); setAt((a) => (flat.length ? (a + 1) % flat.length : 0)); }
              else if (e.key === "ArrowUp") { e.preventDefault(); setAt((a) => (flat.length ? (a - 1 + flat.length) % flat.length : 0)); }
              else if (e.key === "Enter") { e.preventDefault(); fire(sel, e.shiftKey); }
              else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
            }} />
          <kbd className="kbd">Esc</kbd>
        </label>
        <div className="pal-list" id="pal-list" role="listbox" ref={list}>
          {groups.map((g) => (
            <section key={g.name} className="pal-g" aria-label={g.name}>
              <h3 className="pal-h">{g.name}</h3>
              {g.list.map((it) => {
                n++;
                const i = n;
                return (
                  <button key={it.key} id={`pal-${it.key}`} type="button" role="option" aria-selected={i === at} className={`pal-row${i === at ? " sel" : ""}`}
                    onMouseMove={() => { if (at !== i) setAt(i); }} onClick={(e) => fire(it, e.shiftKey)}
                    onContextMenu={it.game && it.alt ? menuHandler(() => gameMenu(it.game!)) : undefined}>
                    {it.game
                      ? <span className="pal-art"><LazyImg key={`${it.game.id}-${it.game.artRev}`} src={artUrl("icon", it.game.id, it.game.artRev)} alt="" fallback={<GameArt g={it.game} kind="icon" />} /></span>
                      : <span className="pal-ico"><Icon name={it.icon ?? "search"} /></span>}
                    <span className="pal-t">
                      <span className="pal-l">{it.label}</span>
                      {it.sub && <span className="pal-s">{it.sub}</span>}
                    </span>
                    {it.note && <span className="pal-n">{it.note}</span>}
                  </button>
                );
              })}
            </section>
          ))}
          {flat.length === 0 && <p className="pal-none">Nothing in nogames matches "{q.trim()}". Add games finds shortcuts nogames hasn't taken in yet.</p>}
        </div>
        <div className="pal-foot" aria-hidden="true">
          <span><kbd className="kbd">↑</kbd><kbd className="kbd">↓</kbd> move</span>
          {sel && <span><kbd className="kbd">Enter</kbd> {sel.verb}</span>}
          {sel?.alt && <span><kbd className="kbd">Shift</kbd><kbd className="kbd">Enter</kbd> open its page</span>}
          {version && <span className="pal-v">nogames {version}</span>}
        </div>
      </div>
    </div>
  );
}
