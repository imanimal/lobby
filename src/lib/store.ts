// The window's state: the library, what runs, settings, the page you're on and its history. Each piece is a cell
// that components read with its `use()`; the backend's events keep them current (no polling).
import { useSyncExternalStore } from "react";
import { api, displayName, on, sourceName, type ApiError, type EpicAccount, type Game, type Launching, type Library, type Running, type Settings, type StatusChange, type SteamAccount, type SteamGuard, type UpdateInfo } from "./api";
import { applyTheme } from "./theme";
import { toast } from "../ui/toast";

export function cell<T>(initial: T) {
  let v = initial;
  const subs = new Set<() => void>();
  const sub = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };
  return {
    get: () => v,
    set: (n: T | ((old: T) => T)) => {
      const next = typeof n === "function" ? (n as (old: T) => T)(v) : n;
      if (Object.is(next, v)) return;
      v = next;
      subs.forEach((f) => f());
    },
    sub,
    use: () => useSyncExternalStore(sub, () => v),
  };
}

/** A small value kept in localStorage (a filter, a folded section). */
export function pref<T>(key: string, initial: T) {
  let start = initial;
  try { const raw = localStorage.getItem(`lobby.${key}`); if (raw !== null) start = JSON.parse(raw) as T; } catch { /* private window */ }
  const c = cell<T>(start);
  c.sub(() => { try { localStorage.setItem(`lobby.${key}`, JSON.stringify(c.get())); } catch { /* full or blocked */ } });
  return c;
}

export const library = cell<Library | null>(null);
export const running = cell<Running[]>([]);
export const settings = cell<Settings | null>(null);
export const launching = cell<Launching | null>(null);
export const update = cell<UpdateInfo | null>(null);
/** A full scan the user asked for is running. */
export const rescanning = cell(false);
export const epic = cell<EpicAccount | null>(null);
/** The Steam account a switch is signing in to, while it runs. */
export const switching = cell<string | null>(null);
/** What Steam Guard wants for the sign-in that's waiting on it. */
export const steamGuard = cell<SteamGuard | null>(null);

export const useLibrary = library.use;
export const useEpic = epic.use;
/** legendary updates and starts this game (signed in to Epic, and legendary has it). */
export const epicManages = (g: Game, e = epic.get()) => g.source === "epic" && !!e?.signedIn && e.games.includes(g.id);
export const useRunning = running.use;
export const useSettings = settings.use;

export function useGame(id: string | undefined): Game | null {
  const lib = useLibrary();
  return (id && lib?.games.find((g) => g.id === id)) || null;
}
export const gameById = (id: string) => library.get()?.games.find((g) => g.id === id) ?? null;
export const isRunning = (id: string) => running.get().some((r) => r.id === id);

// ── pages ──

export type View = "library" | "game" | "downloads" | "storage" | "accounts" | "settings";
export interface Route { view: View; id?: string; tab?: string }
const hist = cell<{ stack: Route[]; at: number }>({ stack: [{ view: "library" }], at: 0 });
export const useRoute = () => { const h = hist.use(); return h.stack[h.at]; };
export const currentRoute = () => { const h = hist.get(); return h.stack[h.at]; };
export const previousRoute = (): Route | undefined => { const h = hist.get(); return h.stack[h.at - 1]; };
export const useNav = () => { const h = hist.use(); return { back: h.at > 0, forward: h.at < h.stack.length - 1 }; };
const same = (a: Route, b: Route) => a.view === b.view && a.id === b.id && a.tab === b.tab;

export function go(r: Route | View) {
  const route = typeof r === "string" ? { view: r } : r;
  hist.set((h) => {
    if (same(h.stack[h.at], route)) return h;
    const stack = [...h.stack.slice(0, h.at + 1), route].slice(-60);
    return { stack, at: stack.length - 1 };
  });
}
/** Changes the open page's tab without a new step in the history. */
export function setTab(tab: string) {
  hist.set((h) => ({ ...h, stack: h.stack.map((r, i) => (i === h.at ? { ...r, tab } : r)) }));
}
export const back = () => hist.set((h) => (h.at > 0 ? { ...h, at: h.at - 1 } : h));

/** Home and game pages sit under everything else; Downloads, Storage, Accounts, and Settings open over them. */
export const isBase = (r: Route) => r.view === "library" || r.view === "game";
const baseOf = (h: { stack: Route[]; at: number }): Route => {
  for (let i = h.at; i >= 0; i--) if (isBase(h.stack[i]!)) return h.stack[i]!;
  return { view: "library" };
};
/** The page under whatever is open over it. */
export const useBase = () => baseOf(hist.use());
/** Closes the page that's open over home or a game: back a step when that's where it came from. */
export function closeLayer() {
  hist.set((h) => {
    if (isBase(h.stack[h.at]!)) return h;
    const prev = h.stack[h.at - 1];
    if (prev && isBase(prev)) return { ...h, at: h.at - 1 };
    const stack = [...h.stack.slice(0, h.at + 1), baseOf(h)].slice(-60);
    return { stack, at: stack.length - 1 };
  });
}
export const forward = () => hist.set((h) => (h.at < h.stack.length - 1 ? { ...h, at: h.at + 1 } : h));

// ── actions everyone uses ──

/** The Epic game whose Install dialog is open (it asks Epic for the size and lets you pick the folder). */
export const installing = cell<string | null>(null);

/** Install: Steam's own dialog for a Steam game, nogames' dialog for an Epic game legendary installs. */
export function install(g: Game) {
  if (g.source === "epic") installing.set(g.id);
  else void act(g, "install");
}

/** Closes a running game. Stop asks it to close, as its own X button does; End task (`force`) ends it outright. */
export async function stopGame(g: Game, force = false) {
  try { toast(await api.stopGame(g.id, force), "info"); }
  catch (e) { fail(`${displayName(g)} didn't close.`, e, force ? undefined : "End task, under the arrow beside the button, closes it for sure."); }
}

/** The game whose "which one?" box is open: it has several builds (PC and VR) and Play is set to ask. */
export const choosing = cell<string | null>(null);

export async function play(g: Game, how?: Parameters<typeof api.play>[1]) {
  if (g.installed && !how && g.user.playDefault === "ask" && g.extras.some((e) => e.kind === "self")) {
    choosing.set(g.id);
    return;
  }
  if (!g.installed) {
    if (g.actions.includes("install")) return install(g);
    toast(`${displayName(g)} isn't installed, and nogames can't install it from here. Install it in ${g.launcher ?? "its launcher"}.`, true);
    return;
  }
  launching.set({ id: g.id, step: "start" });
  try {
    await api.play(g.id, how);
  } catch (e) {
    launching.set(null);
    fail(`${displayName(g)} didn't start.`, e);
  }
}

/** A failure as a toast: what happened, then the backend's own sentence when it is one. A raw error (Windows' words,
 *  a code) goes behind the toast's expand instead, with what to do next in its place. */
export function fail(what: string, e: unknown, next = "Try again. If it keeps happening, the details are under the arrow.") {
  const x = e as Partial<ApiError> | null;
  const brief = (x && typeof x === "object" && typeof x.brief === "string" ? x.brief : String(e ?? "")).trim();
  const plain = brief.length > 0 && brief.length < 220 && /^[A-Z"].*[.!?]$/s.test(brief) && !/os error|error code|0x[0-9a-f]{4,}|panicked|Unknown action|\bErr\(|\{/i.test(brief);
  const detail = [plain ? "" : brief, x && typeof x === "object" && typeof x.detail === "string" ? x.detail : ""].filter(Boolean).join("\n") || undefined;
  toast(`${what} ${plain ? brief : next}`, true, undefined, undefined, { detail });
}

/** The actions running now, as "id|action", so the control that started one shows it busy. */
const acting = cell<ReadonlySet<string>>(new Set());
export const useActing = (id: string, action: string) => acting.use().has(`${id}|${action}`);

const toolName = (g: Game, action: string) => {
  const e = g.extras.find((x) => x.id === action.slice(6));
  return e ? e.label.replace(/^open /i, "") : "that program";
};

/** What an action did, said once it went through: most of them open something outside nogames, which can take a
 *  moment to show, so the toast says it's on its way. Null where an event or the page already shows it. */
function doneText(g: Game, action: string): string | null {
  const name = displayName(g);
  const l = g.launcher ?? "Its launcher";
  if (action.startsWith("extra:")) return `${toolName(g, action)} is opening.`;
  switch (action) {
    case "install": return `Steam is opening its install window for ${name}. If another account owns it, Steam signs in to that one first.`;
    case "verify": return `Steam is checking ${name}'s files. Its window shows how far it is.`;
    case "update":
      if (g.source === "steam") return null; // Steam's own notice says what it did
      return epicManages(g) || g.actions.includes("update") ? `${updater(g)} is updating ${name} in the background. Downloads shows how far it is.`
        : `${l} is opening. Start the update there.`;
    case "launcher": return g.source === "steam" ? `Steam is opening ${name}'s page.` : `${l} is opening.`;
    case "uninstall":
      switch (g.uninstall) {
        case "steam": return `Steam is opening its uninstall window for ${name}. It asks before it removes anything.`;
        case "program": return `${name}'s uninstaller is opening. It asks before it removes anything.`;
        case "launcher": return `${l} is opening. Uninstall ${name} there.`;
        case "folder": return `${name}'s folder is open. It has no uninstaller, so delete the folder to remove it.`;
        case "recycle": return `${name} is in the Recycle Bin. You can get it back from there.`;
        case "legendary": return `legendary is removing ${name}.`;
        default: return null;
      }
    case "folder": return `Opened ${name}'s folder.`;
    case "store": return `${name}'s store page is opening in your browser.`;
    case "community": return `${name}'s community hub is opening in your browser.`;
    case "achievements": return `${name}'s achievements are opening in your browser.`;
    case "shortcut": return `A shortcut to ${name} is on the desktop.`;
    case "links": {
      const n = g.user.links.length;
      const where = g.user.linksOpen === "browser" ? "your browser" : "the built-in browser";
      return `${n === 1 ? "Its page is" : `Its ${n} pages are`} opening in ${where}.`;
    }
    default: return null;
  }
}

/** What went wrong, said before the backend's reason. */
function failText(g: Game, action: string): string {
  const name = displayName(g);
  if (action.startsWith("extra:")) return `${toolName(g, action)} didn't open.`;
  const what: Record<string, string> = {
    install: `Steam couldn't start installing ${name}.`, verify: `Steam couldn't check ${name}'s files.`, update: `${name} didn't update.`,
    launcher: `${g.launcher ?? "Its launcher"} didn't open.`, uninstall: `${name} wasn't uninstalled.`, folder: `${name}'s folder didn't open.`,
    store: "The store page didn't open.", community: "The community hub didn't open.", achievements: "The achievements page didn't open.",
    shortcut: "The desktop shortcut wasn't made.", links: "Its pages didn't open.",
  };
  return what[action] ?? `That didn't work for ${name}.`;
}

/** Runs one of a game's actions: the control that started it shows busy meanwhile, and a toast says what happened.
 *  True when it went through. */
export async function act(g: Game, action: string): Promise<boolean> {
  const key = `${g.id}|${action}`;
  acting.set((s) => new Set(s).add(key));
  try {
    await api.action(g.id, action);
    const said = doneText(g, action);
    if (said) toast(said, "info");
    return true;
  } catch (e) {
    fail(failText(g, action), e);
    return false;
  } finally {
    acting.set((s) => { const n = new Set(s); n.delete(key); return n; });
  }
}

/** Whether nogames runs this game's update itself, with no launcher window: Steam's (Steam restarts in the tray),
 * Epic's through legendary, and the launchers whose own update service nogames can ask. */
export const updatesHere = (g: Game, e = epic.get()) => g.source === "steam" || epicManages(g, e) || g.actions.includes("update");

/** Who runs this game's downloads and updates: Steam, legendary, or its launcher. */
export const updater = (g: Game, e = epic.get()) => (g.source === "steam" ? "Steam" : epicManages(g, e) ? "legendary" : g.launcher ?? sourceName(g.source));

/** Games whose update was asked for and hasn't moved yet (Steam restarting, legendary starting up). Their rows say so
 *  until the backend's status for them changes or the request ends. */
export const updating = cell<ReadonlySet<string>>(new Set());
export const useUpdating = () => updating.use();
const unmark = (ids: string[]) => updating.set((s) => { const n = new Set(s); ids.forEach((i) => n.delete(i)); return n; });

/** Updates these games in one go. A launcher nogames can't ask opens once, however many of its games wait. */
export async function updateGames(games: Game[]) {
  const steam = games.filter((g) => g.source === "steam");
  const epicOnes = games.filter((g) => epicManages(g));
  updating.set((s) => { const n = new Set(s); games.forEach((g) => n.add(g.id)); return n; });
  const opened = new Set<string>();
  const jobs: Array<Promise<unknown>> = [];
  for (const g of games) {
    if (g.source === "steam" || epicManages(g)) continue;
    if (!g.actions.includes("update")) {
      const key = g.launcher ?? g.id;
      if (opened.has(key)) { unmark([g.id]); continue; }
      opened.add(key);
    }
    jobs.push(act(g, "update").finally(() => unmark([g.id])));
  }
  const run = async (who: string, list: Game[], p: Promise<string>) => {
    try { toast(await p, "info"); } catch (e) { fail(`${who} didn't update ${list.length === 1 ? displayName(list[0]!) : `${list.length} games`}.`, e); }
    unmark(list.map((g) => g.id));
  };
  if (epicOnes.length) jobs.push(run("legendary", epicOnes, api.epicUpdate(epicOnes.map((g) => g.id))));
  if (steam.length) jobs.push(run("Steam", steam, api.steamUpdate(steam.map((g) => g.id))));
  await Promise.all(jobs);
}

export async function setUser(g: Game, patch: Partial<Game["user"]>) {
  // shown at once; the library event that follows has the saved copy
  const before = gameById(g.id)?.user;
  library.set((lib) => lib && { ...lib, games: lib.games.map((x) => (x.id === g.id ? { ...x, user: { ...x.user, ...patch } } : x)) });
  try { await api.setGame(g.id, patch); } catch (e) {
    if (before) library.set((lib) => lib && { ...lib, games: lib.games.map((x) => (x.id === g.id ? { ...x, user: before } : x)) });
    fail(`nogames couldn't save that change to ${displayName(g)}, so it's back how it was.`, e);
  }
}

export async function saveSettings(patch: Partial<Settings>) {
  const before = settings.get();
  if (before) { const next = { ...before, ...patch }; settings.set(next); applyTheme(next); }
  try {
    const s = await api.setSettings(patch);
    settings.set(s);
    applyTheme(s);
  } catch (e) {
    if (before) { settings.set(before); applyTheme(before); }
    fail("nogames couldn't save that setting, so it's back how it was.", e);
  }
}

/** Signs Steam in to an account. Stop, or closing Steam's sign-in box, ends it at once. */
export async function switchSteam(a: SteamAccount) {
  switching.set(a.id64);
  try {
    if (await api.steamSwitch(a.id64)) toast(`Steam is signed in as ${a.persona}.`, "info");
    // false: stopped here (the row already changed back), or Steam's sign-in box was closed
    else if (switching.get() === a.id64) toast(`Steam didn't sign in as ${a.persona}, since its sign-in box was closed. Steam stays as it was.`, "info");
  } catch (e) { fail(`Steam didn't sign in as ${a.persona}.`, e); }
  // a newer switch took over this one
  switching.set((id) => (id === a.id64 ? null : id));
}

/** Stops the switch that's running. Its waits end at once. */
export function stopSwitch() {
  switching.set(null);
  void api.steamSwitchStop().catch(() => {});
}

export async function rescan() {
  rescanning.set(true);
  try { await api.refresh(); } catch (e) { rescanning.set(false); fail("nogames couldn't look for games again.", e); }
}

/** A notice that says something failed (the backend sends successes the same way). */
const BAD_NOTICE = /\b(didn't|couldn't|can't|isn't|wasn't|won't|failed|not found|no longer)\b/i;

// ── start ──

let started = false;
export function start() {
  if (started) return;
  started = true;
  on<Library>("library", (l) => {
    library.set(l);
    if (rescanning.get()) {
      rescanning.set(false);
      const n = l.games.filter((g) => g.installed).length;
      toast(`Read every launcher again. ${n} ${n === 1 ? "game is" : "games are"} installed.`, "info");
    }
  });
  on<Running[]>("running", (r) => running.set(r));
  on<Launching>("launching", (l) => {
    const now = launching.get();
    // the tail of one launch (its window showing, its end) never replaces or clears a newer one
    const tail = l.step === "done" || l.step === "running" || l.step === "shown";
    if (tail && now && now.id !== l.id) return;
    launching.set(l.step === "done" ? null : l);
  });
  // a sentence, or { text, bad } once the backend says which kind it is
  on<string | { text: string; bad?: boolean }>("notice", (n) => {
    const text = typeof n === "string" ? n : n.text;
    const bad = typeof n === "string" ? BAD_NOTICE.test(n) : !!n.bad;
    toast(text, bad ? true : "info");
  });
  on<SteamGuard | null>("steam-guard", (g) => steamGuard.set(g));
  on<UpdateInfo>("update", (u) => update.set(u));
  on<EpicAccount>("epic", (e) => {
    if (e.signedIn && epic.get()?.signedIn === false) toast(`Signed in to Epic as ${e.name}.`, "info");
    epic.set(e);
  });
  // one game's download or update moved on (legendary's progress), without the whole library again
  on<StatusChange>("status", ({ id, status }) => {
    library.set((lib) => lib && { ...lib, games: lib.games.map((g) => (g.id === id ? { ...g, status } : g)) });
    // the update it asked for has started (or ended): the status says the rest
    if (status?.state !== "update") unmark([id]);
  });
  void api.epicAccount().then((e) => epic.set(e)).catch(() => {});
  void api.settings().then((s) => { settings.set(s); applyTheme(s); }).catch((e) => fail("nogames couldn't read its settings, so it's using the usual ones.", e));
  void api.library().then((l) => { if (!library.get() || l.games.length) library.set(l); }).catch((e) => fail("nogames couldn't read the library yet. It shows up once the first scan ends.", e));
  void api.running().then((r) => running.set(r)).catch(() => {});
}
