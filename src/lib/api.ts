// The backend's types and commands (src-tauri/src/commands.rs), and its events.
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { call, inTauri } from "./tauri";
import type { ApiError } from "./api/types";

export type { ApiError };

/** Another way to start a game ("play"), one of Steam's launch choices ("launch": VR, desktop, safe mode), or a
 * program that belongs to it ("tool"). `tag` names a launch choice on the Play button. */
/** A game the user took off the list. */
export interface Removed { id: string; name: string; target: string; kind: string }
export interface Extra { id: string; label: string; target: string; args: string; kind: "play" | "launch" | "tool" | string; tag?: string }
export interface Status { state: "downloading" | "installing" | "update" | "queued" | "paused" | "verifying" | "uninstalling" | "broken" | string; done?: number | null; total?: number | null; part?: number | null; note?: string | null }
export interface Link { title: string; url: string }
export interface GameUser {
  name: string | null;
  favorite: boolean;
  hidden: boolean;
  collections: string[];
  args: string;
  account: string | null;
  links: Link[];
  linksOpen: "lobby" | "browser" | "off" | "";
  tools: string[];
  /** How Play starts it: "" the usual way, "mods" (gachamod), or the id of a play extra. */
  playDefault: string;
  /** The mod manager this game's menu opens, when the user picked one (a loader's id: "mods" is gachamod). */
  manager: string;
  /** A status the user hid ("state|note"). The game shows no status while its status is still that one. */
  statusHidden: string;
  /** The user picked `playDefault` themselves. Until then the library fills in the mod manager used last. */
  playPicked: boolean;
  playWith: string | null;
  playWithArgs: string;
  art: Record<string, string>;
  trackedMinutes: number;
  trackedLast: number | null;
  notes: string;
  artReset: number;
}
export interface Game {
  id: string;
  source: string;
  kind: "game" | "app" | "instance" | string;
  name: string;
  installed: boolean;
  installDir: string | null;
  exe: string | null;
  size: number | null;
  lastPlayed: number | null;
  /** Minutes. */
  playtime: number | null;
  owners: string[];
  detail: string | null;
  launcher: string | null;
  gachamod: string | null;
  storeUrl: string | null;
  status: Status | null;
  actions: string[];
  /** What Uninstall does: "steam" (Steam asks first), "program" (its uninstaller, which asks), "launcher" (opens the
   * launcher, which removes it), "legendary" (nogames deletes its files), "recycle" (its folder goes to the Recycle
   * Bin), "folder" (opens the folder: it has no uninstaller). The last three ask in nogames first. */
  uninstall: string | null;
  steamApp: number | null;
  extras: Extra[];
  /** Launch options set in Steam itself (Properties), for the account that usually starts it. */
  steamArgs: string;
  user: GameUser;
  artRev: number;
}
/** `remembered`: Steam can sign in to it by itself. `saved`: what nogames keeps for it in Windows Credential Manager
 * ("off": the user took it out, so nogames doesn't copy Steam's sign-in for it). */
export interface SteamAccount { id64: string; accountName: string; persona: string; remembered: boolean; saved: "password" | "sign-in" | "off" | ""; signedIn: boolean; lastLogin: number | null; hasAvatar: boolean; games: number }
/** Steam Guard wants something before a sign-in goes through (the "steam-guard" event; null once it's over).
 * `kinds`: "email" (a code Steam emailed), "code" (from the Steam app), "approve" (in the Steam app), "email-link". */
export interface SteamGuard { id64: string; persona: string; kinds: string[]; wrong: boolean }
export interface SourceInfo { id: string; name: string; found: boolean; games: number; exe: string | null }
export interface Library { games: Game[]; accounts: SteamAccount[]; sources: SourceInfo[]; collections: string[] }
export interface Running { id: string; since: number }
export interface Candidate { id: string; name: string; target: string; args: string; dir: string; icon: string; from: string; kind: string; suggested: boolean }
export interface BookmarkFolder { browser: string; path: string; links: Link[] }
export interface Settings {
  theme: "lobby" | "zzz" | "dot" | "pocket" | string;
  scheme: "dark" | "light" | "system" | string;
  accent: string;
  startWithWindows: boolean;
  startHidden: boolean;
  closeToTray: boolean;
  onLaunch: "hide" | "minimize" | "stay" | string;
  onLaunchRule: number;
  summonKey: string;
  steamApiKey: string;
  steamgriddbKey: string;
  autoUpdate: boolean;
  gameFolders: string[];
  motion: "system" | "full" | "reduced" | string;
  cardSize: "s" | "m" | "l" | string;
  showApps: boolean;
  fetchArt: boolean;
  firstRunDone: boolean;
  /** The Lobby theme's moving background; off, the same colours stand still. */
  movingBackground: boolean;
  /** Where Epic games install through legendary. Empty: a folder on the drive with the most free space. */
  epicDir: string;
  layout: number;
}
export interface DriveUse { root: string; label: string; total: number; free: number; removable: boolean; games: number; gameIds: string[] }
export interface ExtraData { id: string; label: string; group: string; path: string; bytes: number; game: string | null; clearable: boolean }
export interface Storage { drives: DriveUse[]; extras: ExtraData[] }
export interface BrowserTab { label: string; url: string; title: string; loading: boolean }
export interface BrowserState { game: string; gameName: string; tabs: BrowserTab[]; active: number }
export interface AppInfo { version: string; dataDir: string; startedHidden: boolean }
export interface UpdateInfo { version: string; notes: string | null }
export interface PlayHow { via?: string; account?: string | null }
/** `launcher`: the game's launcher is starting in the background first. `retry`: the launcher was stuck, so nogames
 * restarted it and is trying again. */
export interface Launching { id: string; step: "start" | "switch" | "steam" | "epic" | "update" | "running" | "shown" | "launcher" | "retry" | "done"; account?: string }
/** The Epic account legendary signed in to. `busy`: "download" (getting legendary), "web" (Epic's sign-in window is
 * open), "signin", "adopt" (taking in the Epic launcher's games), "check" (looking for updates). `games`: library ids
 * of the Epic games legendary updates and starts. */
export interface EpicAccount { signedIn: boolean; name: string | null; busy: string | null; games: string[]; owned: number; version: string }
/** What installing an Epic game takes: the folder it goes in, and its sizes from Epic. */
export interface EpicInstallInfo { dir: string; download: number | null; disk: number | null }
/** One game's new download or update state (the "status" event). */
export interface StatusChange { id: string; status: Status | null }

export const errorText = (e: unknown) => (e as ApiError)?.brief ?? String(e);
/** legendary, which updates and starts Epic games once you sign in to Epic in nogames. */
export const LEGENDARY_URL = "https://github.com/legendary-gl/legendary";

export const api = {
  library: () => call<Library>("library_get"),
  refresh: () => call<void>("library_refresh"),
  running: () => call<Running[]>("running_get"),
  candidates: () => call<Candidate[]>("candidates_get"),
  addCandidates: (ids: string[], skip: string[]) => call<void>("candidates_add", { ids, skip }),
  addGame: (target: string, name?: string, kind?: string, args?: string) => call<string>("game_add", { target, name, kind, args }),
  removeGame: (id: string) => call<void>("game_remove", { id }),
  /** Games taken off the list, newest first, and putting one back as it was. */
  removed: () => call<Removed[]>("removed_get"),
  restoreGame: (id: string) => call<void>("game_restore", { id }),
  /** Closes a running game: asks it to close, or ends it outright (`force`). Says what it did. */
  stopGame: (id: string, force: boolean) => call<string>("game_stop", { id, force }),
  play: (id: string, how?: PlayHow) => call<void>("game_play", { id, how }),
  action: (id: string, action: string) => call<void>("game_action", { id, action }),
  setGame: (id: string, patch: Partial<GameUser>) => call<void>("game_set", { id, patch }),
  setCollections: (list: string[]) => call<void>("collections_set", { list }),
  setArt: (id: string, kind: string, from: string) => call<void>("game_art_set", { id, kind, from }),
  resetArt: (id: string, kind?: string) => call<void>("game_art_reset", { id, kind }),
  /** False when it was stopped or Steam was closed first. */
  steamSwitch: (id64: string) => call<boolean>("steam_switch", { id64 }),
  steamSwitchStop: () => call<void>("steam_switch_stop"),
  steamGuardCode: (code: string) => call<void>("steam_guard_code", { code }),
  /** Checks the password with Steam and keeps it. Says what it did. */
  steamPasswordSave: (id64: string, password: string) => call<string>("steam_password_save", { id64, password }),
  steamSignInForget: (id64: string) => call<void>("steam_sign_in_forget", { id64 }),
  steamSignInKeep: (id64: string) => call<void>("steam_sign_in_keep", { id64 }),
  steamOwned: () => call<number>("steam_owned_fetch"),
  settings: () => call<Settings>("settings_get"),
  setSettings: (patch: Partial<Settings>) => call<Settings>("settings_set", { patch }),
  storage: () => call<Storage>("storage_get"),
  clearStorage: (path: string) => call<number>("storage_clear", { path }),
  /** Restarts Steam in the tray with these games set to update right away. Says what it did. */
  steamUpdate: (ids: string[]) => call<string>("steam_update", { ids }),
  epicAccount: () => call<EpicAccount>("epic_account"),
  /** Takes over the Epic launcher's sign-in, which signs the launcher out. */
  epicSignInImport: () => call<EpicAccount>("epic_sign_in_import"),
  /** Opens Epic's sign-in page; the account arrives in an "epic" event. */
  epicSignInWeb: () => call<void>("epic_sign_in_web"),
  epicSignOut: () => call<EpicAccount>("epic_sign_out"),
  /** Takes in new installs and looks for updates. Says what it found. */
  epicCheck: () => call<string>("epic_check"),
  /** Updates Epic games through legendary, one at a time. Says what it did. */
  epicUpdate: (ids: string[]) => call<string>("epic_update", { ids }),
  /** Asks Epic how big the game is; takes a few seconds. */
  epicInstallInfo: (id: string) => call<EpicInstallInfo>("epic_install_info", { id }),
  epicInstall: (id: string, dir: string) => call<string>("epic_install", { id, dir }),
  diskFree: (path: string) => call<number>("disk_free", { path }),
  openPath: (path: string) => call<void>("open_path", { path }),
  openProgram: (target: string) => call<void>("open_program", { target }),
  bookmarks: () => call<BookmarkFolder[]>("bookmarks_get"),
  browserOpen: (id: string) => call<void>("browser_open", { id }),
  browserState: () => call<BrowserState>("browser_state"),
  browserTab: (index: number) => call<void>("browser_tab", { index }),
  browserClose: (index: number) => call<void>("browser_close_tab", { index }),
  browserNav: (what: "back" | "forward" | "reload" | "external") => call<void>("browser_nav", { what }),
  browserAdd: (url: string) => call<void>("browser_add", { url }),
  appInfo: () => call<AppInfo>("app_info"),
  updateCheck: () => call<UpdateInfo | null>("update_check"),
  updateInstall: () => call<void>("update_install"),
  quit: () => call<void>("quit"),
  mainWindow: (what: "hide" | "minimize" | "show") => call<void>("main_window", { what }),
};

export function openUrl(url: string) {
  if (!inTauri) { window.open(url, "_blank", "noopener"); return Promise.resolve(); }
  return call<void>("open_url", { url });
}

/** Listens to a backend event; returns the way to stop. */
export function on<T>(event: string, f: (payload: T) => void): () => void {
  if (!inTauri) return () => {};
  let stop: UnlistenFn | null = null;
  let gone = false;
  void listen<T>(event, (e) => f(e.payload)).then((u) => { if (gone) u(); else stop = u; });
  return () => { gone = true; stop?.(); };
}

/** The address of a game's art ("cover", "hero", "logo", "header", "icon") or an account's avatar. */
export function artUrl(kind: string, id: string, rev = 0): string {
  return `http://art.localhost/${kind}/${encodeURIComponent(id)}${rev ? `?v=${rev}` : ""}`;
}

export const SOURCE_NAMES: Record<string, string> = {
  steam: "Steam", epic: "Epic Games", hoyoplay: "HoYoPlay", gryphline: "GRYPHLINK", riot: "Riot Client", battlenet: "Battle.net",
  ubisoft: "Ubisoft Connect", gog: "GOG", modrinth: "Modrinth", manual: "Added by you", shortcut: "Shortcut", steamshortcut: "Added to Steam",
};
export const sourceName = (s: string) => SOURCE_NAMES[s] ?? s;
export const displayName = (g: Game) => (g.user.name?.trim() ? g.user.name : g.name);
