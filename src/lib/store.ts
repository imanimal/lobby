// The window's state: the library, what runs, settings, the page you're on and its history. Each piece is a cell
// that components read with its `use()`; the backend's events keep them current (no polling).
import { useSyncExternalStore } from "react";
import { api, displayName, errorText, on, type EpicAccount, type Game, type Launching, type Library, type Running, type Settings, type StatusChange, type SteamAccount, type SteamGuard, type UpdateInfo } from "./api";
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

export async function play(g: Game, how?: Parameters<typeof api.play>[1]) {
  if (!g.installed) {
    if (g.actions.includes("install")) return install(g);
    toast(`${displayName(g)} isn't installed.`, true);
    return;
  }
  launching.set({ id: g.id, step: "start" });
  try {
    await api.play(g.id, how);
  } catch (e) {
    launching.set(null);
    toast(errorText(e), true);
  }
}

export async function act(g: Game, action: string) {
  try { await api.action(g.id, action); } catch (e) { toast(errorText(e), true); }
}

/** Whether nogames runs this game's update itself, with no launcher window: Steam's (Steam restarts in the tray),
 * Epic's through legendary, and the launchers whose own update service nogames can ask. */
export const updatesHere = (g: Game, e = epic.get()) => g.source === "steam" || epicManages(g, e) || g.actions.includes("update");

/** Updates these games in one go. A launcher nogames can't ask opens once, however many of its games wait. */
export async function updateGames(games: Game[]) {
  const steam = games.filter((g) => g.source === "steam");
  const epicOnes = games.filter((g) => epicManages(g));
  const opened = new Set<string>();
  for (const g of games) {
    if (g.source === "steam" || epicManages(g)) continue;
    if (!g.actions.includes("update")) {
      const key = g.launcher ?? g.id;
      if (opened.has(key)) continue;
      opened.add(key);
    }
    void act(g, "update");
  }
  const say = async (p: Promise<string>) => { try { toast(await p, "info"); } catch (e) { toast(errorText(e), true); } };
  await Promise.all([
    epicOnes.length ? say(api.epicUpdate(epicOnes.map((g) => g.id))) : null,
    steam.length ? say(api.steamUpdate(steam.map((g) => g.id))) : null,
  ]);
}

export async function setUser(g: Game, patch: Partial<Game["user"]>) {
  // shown at once; the library event that follows has the saved copy
  library.set((lib) => lib && { ...lib, games: lib.games.map((x) => (x.id === g.id ? { ...x, user: { ...x.user, ...patch } } : x)) });
  try { await api.setGame(g.id, patch); } catch (e) { toast(errorText(e), true); }
}

export async function saveSettings(patch: Partial<Settings>) {
  const before = settings.get();
  if (before) { const next = { ...before, ...patch }; settings.set(next); applyTheme(next); }
  try {
    const s = await api.setSettings(patch);
    settings.set(s);
    applyTheme(s);
  } catch (e) {
    toast(errorText(e), true);
    if (before) { settings.set(before); applyTheme(before); }
  }
}

/** Signs Steam in to an account. Stop, or closing Steam's sign-in box, ends it at once. */
export async function switchSteam(a: SteamAccount) {
  switching.set(a.id64);
  try {
    if (await api.steamSwitch(a.id64)) toast(`Steam is signed in as ${a.persona}.`, "info");
  } catch (e) { toast(errorText(e), true); }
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
  try { await api.refresh(); } catch (e) { rescanning.set(false); toast(errorText(e), true); }
}

// ── start ──

let started = false;
export function start() {
  if (started) return;
  started = true;
  on<Library>("library", (l) => { library.set(l); rescanning.set(false); });
  on<Running[]>("running", (r) => running.set(r));
  on<Launching>("launching", (l) => {
    launching.set(l.step === "done" ? null : l);
  });
  on<string>("notice", (text) => toast(text, true));
  on<SteamGuard | null>("steam-guard", (g) => steamGuard.set(g));
  on<UpdateInfo>("update", (u) => update.set(u));
  on<EpicAccount>("epic", (e) => {
    if (e.signedIn && epic.get()?.signedIn === false) toast(`Signed in to Epic as ${e.name}.`, "info");
    epic.set(e);
  });
  // one game's download or update moved on (legendary's progress), without the whole library again
  on<StatusChange>("status", ({ id, status }) => {
    library.set((lib) => lib && { ...lib, games: lib.games.map((g) => (g.id === id ? { ...g, status } : g)) });
  });
  void api.epicAccount().then((e) => epic.set(e)).catch(() => {});
  void api.settings().then((s) => { settings.set(s); applyTheme(s); }).catch((e) => toast(errorText(e), true));
  void api.library().then((l) => { if (!library.get() || l.games.length) library.set(l); }).catch((e) => toast(errorText(e), true));
  void api.running().then((r) => running.set(r)).catch(() => {});
}
