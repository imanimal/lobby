// Sample data for working on the look in a plain browser (npm run dev, then localhost:1430). Only the dev server
// loads this; the app itself always talks to the backend.
import type { EpicAccount, Game, GameUser, Library, Settings, Storage } from "./api";

const user = (p: Partial<GameUser> = {}): GameUser => ({
  name: null, favorite: false, hidden: false, collections: [], args: "", account: null, links: [], linksOpen: "lobby", tools: [], playDefault: "", statusHidden: "", manager: "", playPicked: false,
  playWith: null, playWithArgs: "", art: {}, trackedMinutes: 0, trackedLast: null, notes: "", artReset: 0, ...p,
});
const now = Math.floor(Date.now() / 1000);
const day = 86400;
let n = 0;
/** The actions the backend gives a game (library.rs), so the menus here show what they show in the app. `more` adds
 * ones a launcher has on top (uninstall through Epic, HoYoPlay, GOG, Riot, Battle.net). */
function actionsFor(g: Game, more: string[]): string[] {
  const a: string[] = [];
  if (g.installed) a.push("play"); else if (g.source === "steam") a.push("install");
  if (g.launcher) a.push("launcher");
  if (g.installed && g.installDir) a.push("folder");
  if (g.source === "steam") { a.push("store", "community"); if (g.installed) a.push("verify", "uninstall", "achievements"); }
  else if (g.storeUrl) a.push("store");
  if (g.installed && g.kind !== "instance") a.push("shortcut");
  if (g.id.startsWith("lnk:") || g.id.startsWith("manual:")) a.push("remove");
  return [...a, ...more.filter((x) => g.installed && !a.includes(x))];
}
const LAUNCHERS: Record<string, string> = { steam: "Steam", epic: "Epic Games", hoyoplay: "HoYoPlay", riot: "Riot Client", battlenet: "Battle.net", gryphline: "GRYPHLINK" };
const UNINSTALL: Record<string, string> = { steam: "steam", epic: "launcher", gryphline: "launcher" };
const game = (name: string, source: string, p: Partial<Game> = {}, more: string[] = []): Game => {
  const g: Game = {
    id: `${source === "shortcut" ? "lnk" : source}:${++n}`, source, kind: "game", name, installed: true, installDir: `D:\\Games\\${name}`, exe: null, size: (n * 7 + 3) * 1e9,
    lastPlayed: now - n * day * 1.7, playtime: n * 140, owners: source === "steam" ? ["76561190000000001"] : [], detail: null, launcher: LAUNCHERS[source] ?? null,
    gachamod: null, storeUrl: null, status: null, actions: [], uninstall: null, steamApp: source === "steam" ? 1000 + n : null, extras: [], steamArgs: "", user: user(), artRev: 0, ...p,
  };
  if (!g.installed) g.installDir = null;
  const actions = p.actions ?? actionsFor(g, more);
  return { ...g, actions, uninstall: actions.includes("uninstall") ? (UNINSTALL[source] ?? "program") : null };
};

const games: Game[] = [
  game("Baldur's Gate 3", "steam", { user: user({ favorite: true, links: [{ title: "bg3.wiki", url: "https://bg3.wiki" }, { title: "Build planner", url: "https://example.com/planner" }] }), detail: "Larian Studios" }),
  game("Zenless Zone Zero", "hoyoplay", { gachamod: "zzz", user: user({ favorite: true, playDefault: "mods" }), extras: [{ id: "xxmi", label: "Play with XXMI", target: "XXMI Launcher.exe", args: "", kind: "play" }, { id: "mgr:mods", label: "gachamod", target: "gachamod://", args: "", kind: "manager" }, { id: "mgr:xxmi", label: "XXMI Launcher", target: "XXMI Launcher.exe", args: "", kind: "manager" }, { id: "mgr:imm", label: "Integrated Mod Manager", target: "IMM.exe", args: "", kind: "manager" }] }),
  game("Cyberpunk 2077", "steam", { status: { state: "update", done: null, total: null, note: null }, extras: [{ id: "tool:vortex.exe", label: "Open Vortex", target: "C:\\Program Files\\Black Tree Gaming Ltd\\Vortex\\Vortex.exe", args: "", kind: "tool" }] }),
  game("Deadlock", "steam", { user: user({ playDefault: "grimoire" }), extras: [{ id: "grimoire", label: "Play modded in Grimoire", target: "Grimoire.exe", args: "", kind: "play" }] }),
  game("VRChat", "steam", { steamArgs: "--no-vr-hint", user: user({ args: "--fps=144" }), extras: [{ id: "launch:0", label: "Launch in VR mode", target: "", args: "", kind: "launch", tag: "VR" }, { id: "launch:1", label: "Launch in Desktop mode", target: "VRChat.exe", args: "--no-vr", kind: "launch", tag: "Desktop" }] }),
  game("Honkai: Star Rail", "hoyoplay", { gachamod: "hsr" }),
  game("Fortnite", "epic", { status: { state: "update", done: null, total: null, note: null }, storeUrl: "https://store.epicgames.com/p/fortnite" }, ["uninstall"]),
  game("Arknights: Endfield", "gryphline", { gachamod: "ef" }, ["uninstall"]),
  game("Petit Planet", "hoyoplay", { size: 15e9, lastPlayed: now - 3 * day, status: { state: "update", done: null, total: null, note: "HoYoPlay has version 1.4 ready, a 3.1 GB download." } }, ["uninstall", "update"]),
  game("1.21.11", "modrinth", { kind: "instance", detail: "Minecraft 1.21.11 · Fabric", launcher: "Modrinth App" }),
  game("Milk Chocolate", "modrinth", { kind: "instance", detail: "Minecraft 1.21.11 · Fabric", launcher: "Modrinth App" }),
  game("Aged", "modrinth", { kind: "instance", detail: "Minecraft 1.20.1 · Fabric", launcher: "Modrinth App" }),
  game("1.20.1", "modrinth", { kind: "instance", detail: "Minecraft 1.20.1 · Forge", launcher: "Modrinth App", lastPlayed: now - 200 * day }),
  game("Elden Ring", "steam", { installed: false, size: null, actions: ["install", "store", "community"], lastPlayed: null }),
  game("Hollow Knight", "steam", { status: { state: "queued", done: 0, total: 9e8, note: "Steam starts this update once Beat Saber finishes downloading." } }),
  game("Valorant", "riot", {}, ["uninstall"]),
  game("Overwatch 2", "battlenet", { size: 48e9 }, ["uninstall"]),
  game("Grand Theft Auto V", "steam", { user: user({ collections: ["Co-op"] }) }),
  game("MechWarrior 4: Mercenaries", "manual", { lastPlayed: null, playtime: null }),
  game("The Legend of Zelda: Breath of the Wild", "shortcut", { detail: "Cemu", lastPlayed: now - 40 * day }),
  game("Final Fantasy XIV Online", "steam", { lastPlayed: now - 90 * day, status: { state: "paused", done: 2.1e9, total: 5.4e9, note: null } }),
  game("Genshin Impact", "hoyoplay", { user: user({ hidden: true }), gachamod: "gi" }, ["uninstall"]),
  game("Beat Saber", "steam", { status: { state: "downloading", done: 6.2e9, total: 14.8e9, note: null } }),
  game("Wuthering Waves", "manual", { gachamod: "ww" }),
  game("Celeste", "epic", { installed: false, size: null, lastPlayed: null, storeUrl: "https://store.epicgames.com/p/celeste" }),
  game("Hades II", "steam", { installed: false, size: null, actions: ["install", "store"], lastPlayed: null }),
  game("Wallpaper Engine", "steam", { kind: "app" }),
  game("Stardew Valley", "gog", { storeUrl: "https://www.gog.com/game/stardew_valley", status: { state: "broken", done: null, total: null, note: "GOG Galaxy found missing or damaged files. Repair it in GOG Galaxy." } }),
  game("Slime Rancher", "epic", { installed: false, size: null, actions: ["install"], lastPlayed: null }),
];

const library: Library = {
  games,
  accounts: [
    { id64: "76561190000000001", accountName: "main_acct", persona: "Main", remembered: true, saved: "sign-in", signedIn: true, lastLogin: now - 3600, hasAvatar: false, games: 9 },
    { id64: "76561190000000002", accountName: "alt_acct", persona: "Alt", remembered: false, saved: "password", signedIn: false, lastLogin: now - 12 * day, hasAvatar: false, games: 4 },
  ],
  sources: [
    { id: "steam", name: "Steam", found: true, games: 9, exe: "steam.exe" }, { id: "epic", name: "Epic Games", found: true, games: 1, exe: "com.epicgames.launcher://library" },
    { id: "hoyoplay", name: "HoYoPlay", found: true, games: 2, exe: null }, { id: "battlenet", name: "Battle.net", found: false, games: 0, exe: null },
    { id: "gachamod", name: "gachamod", found: true, games: 4, exe: "gachamod://" },
  ],
  collections: ["Co-op", "Gacha"],
};

let settings: Settings = {
  theme: "dot", scheme: "dark", accent: "", startWithWindows: true, startHidden: true, closeToTray: true, onLaunch: "minimize", onLaunchRule: 1, summonKey: "Ctrl+Alt+G", steamApiKey: "",
  steamgriddbKey: "", autoUpdate: true, gameFolders: ["D:\\Games"], motion: "system", cardSize: "m", showApps: false, fetchArt: true, firstRunDone: true,
  movingBackground: true, epicDir: "", layout: 2,
};

let epicAccount: EpicAccount = { signedIn: true, name: "Player", busy: null, games: [games[6]!.id], owned: 12, version: "0.21.1" };

const storage: Storage = {
  drives: [
    { root: "C:\\", label: "Windows", total: 1e12, free: 1.8e11, removable: false, games: 2.4e11, gameIds: games.slice(0, 5).map((g) => g.id) },
    { root: "D:\\", label: "Games", total: 2e12, free: 1.2e11, removable: false, games: 1.6e12, gameIds: games.slice(5).map((g) => g.id) },
  ],
  extras: [
    { id: "a", label: "Shader cache: Cyberpunk 2077", group: "Steam shader caches", path: "C:\\x\\a", bytes: 2.1e9, game: games[2]!.id, clearable: true },
    { id: "b", label: "Workshop items: Beat Saber", group: "Steam Workshop", path: "C:\\x\\b", bytes: 6.4e9, game: games[11]!.id, clearable: false },
    { id: "c", label: "Steam web cache", group: "Launcher caches", path: "C:\\x\\c", bytes: 4.2e8, game: null, clearable: true },
  ],
};

/** What the backend's "status" events would do: a game's state changes, then its download creeps along. */
function moveStatus(id: string, states: NonNullable<Game["status"]>[]) {
  void import("./store").then(({ library }) => {
    const set = (status: Game["status"]) => library.set((lib) => lib && { ...lib, games: lib.games.map((g) => (g.id === id ? { ...g, status } : g)) });
    states.forEach((s, i) => window.setTimeout(() => set(s), 400 + i * 1200));
    const last = states[states.length - 1];
    if (last?.total) {
      let done = 0;
      const t = window.setInterval(() => {
        done = Math.min(last.total!, done + last.total! / 12);
        set({ ...last, done });
        if (done >= last.total!) { window.clearInterval(t); set(null); }
      }, 1000);
    }
  });
}

export async function demoCall(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  await new Promise((r) => setTimeout(r, 120));
  switch (cmd) {
    case "library_get": return library;
    case "removed_get": return [{ id: "manual:901", name: "Old Emulator", target: "D:\\Tools\\emu.exe", kind: "game" }];
    case "game_restore": return null;
    case "game_stop": {
      const id = args?.id as string;
      void import("./store").then(({ running }) => window.setTimeout(() => running.set((r) => r.filter((x) => x.id !== id)), args?.force ? 200 : 1500));
      return args?.force ? "It was ended." : "Asked it to close. If it stays open, End task closes it for sure.";
    }
    case "running_get": return [{ id: games[1]!.id, since: now - 1800 }];
    case "game_play": {
      // the launcher takes it, then the game runs, as the app's events would say. A launcher game starts its launcher
      // first, and the launcher gets stuck once, so nogames restarts it
      const id = args?.id as string;
      const steps: Array<"steam" | "launcher" | "retry"> = games.find((g) => g.id === id)?.source === "steam" ? ["steam"] : ["launcher", "retry"];
      void import("./store").then(({ launching, running }) => {
        steps.forEach((step, i) => window.setTimeout(() => { if (launching.get()?.id === id) launching.set({ id, step }); }, 700 + i * 1600));
        // its program comes up, then its window a few seconds later, then nogames lets go
        const up = 2200 + (steps.length - 1) * 1600;
        window.setTimeout(() => {
          if (launching.get()?.id === id) launching.set({ id, step: "running" });
          running.set((r) => [...r.filter((x) => x.id !== id), { id, since: Math.floor(Date.now() / 1000) }]);
        }, up);
        window.setTimeout(() => { if (launching.get()?.id === id) launching.set({ id, step: "shown" }); }, up + 3500);
        window.setTimeout(() => { if (launching.get()?.id === id) launching.set(null); }, up + 3500 + 900);
      });
      return null;
    }
    case "game_action": {
      // Battle.net's launcher is gone in the sample, so opening it fails with Windows' own words
      const g = games.find((x) => x.id === args?.id);
      if (g?.source === "battlenet" && args?.action === "launcher") throw { brief: "The system cannot find the file specified. (os error 2)" };
      if (args?.action === "update" && g) moveStatus(g.id, [{ state: "downloading", done: 0, total: 3.1e9, note: "HoYoPlay is downloading version 1.4 in the background." }]);
      return null;
    }
    case "steam_update": {
      const ids = (args?.ids as string[]) ?? [];
      await new Promise((r) => setTimeout(r, 1800));
      ids.forEach((id) => moveStatus(id, [{ state: "downloading", done: 0, total: 4.2e9, note: "Steam is downloading the update in the tray." }]));
      return `Steam restarted in the tray and is updating ${ids.length === 1 ? games.find((g) => g.id === ids[0])?.name ?? "it" : `${ids.length} games`}.`;
    }
    case "settings_get": return settings;
    case "settings_set": settings = { ...settings, ...(args?.patch as Partial<Settings>) }; return settings;
    case "storage_get": return storage;
    case "candidates_get": return [
      { id: "lnk:1", name: "Some Indie Game", target: "C:\\Games\\Indie\\game.exe", args: "", dir: "", icon: "", from: "Desktop", kind: "game", suggested: true },
      { id: "lnk:2", name: "OBS Studio", target: "C:\\Program Files\\obs\\obs64.exe", args: "", dir: "", icon: "", from: "Start menu", kind: "app", suggested: false },
    ];
    case "bookmarks_get": return [{ browser: "Firefox", path: "Games/BG3 builds", links: [{ title: "Paladin", url: "https://example.com/p" }] }];
    case "app_info": return { version: "0.1.0", dataDir: "C:\\data", startedHidden: false };
    case "browser_state": return { game: games[0]!.id, gameName: games[0]!.name, tabs: [{ label: "t1", url: "https://bg3.wiki", title: "bg3.wiki", loading: false }], active: 0 };
    case "update_check": return null;
    case "epic_account": return epicAccount;
    case "epic_sign_in_import": epicAccount = { ...epicAccount, signedIn: true, name: "Player", games: [games[6]!.id] }; return epicAccount;
    case "epic_sign_out": epicAccount = { ...epicAccount, signedIn: false, name: null, games: [] }; return epicAccount;
    case "epic_check": return "Your Epic games are up to date.";
    case "steam_switch": return true;
    case "steam_password_save": return "nogames saved the password for Alt.";
    case "epic_update": {
      const ids = (args?.ids as string[]) ?? [];
      ids.forEach((id) => moveStatus(id, [{ state: "queued", note: "legendary is asking Epic for the update." }, { state: "downloading", done: 0, total: 1.6e9, note: "legendary is downloading the update." }]));
      return `legendary is updating ${ids.length === 1 ? "1 Epic game" : `${ids.length} Epic games`}.`;
    }
    case "epic_install_info": return { dir: "D:\\Epic Games", download: 2_400_000_000, disk: 5_100_000_000 };
    case "epic_install": return "Installing it in D:\\Epic Games.";
    case "disk_free": return 412_000_000_000;
    default: return null;
  }
}
