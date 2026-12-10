// Sample data for working on the look in a plain browser (npm run dev, then localhost:1430). Only the dev server
// loads this; the app itself always talks to the backend.
import type { EpicAccount, Game, GameUser, Library, Settings, Storage } from "./api";

const user = (p: Partial<GameUser> = {}): GameUser => ({
  name: null, favorite: false, hidden: false, collections: [], args: "", account: null, links: [], linksOpen: "lobby", tools: [], playDefault: "",
  playWith: null, playWithArgs: "", art: {}, trackedMinutes: 0, trackedLast: null, notes: "", artReset: 0, ...p,
});
const now = Math.floor(Date.now() / 1000);
const day = 86400;
let n = 0;
const game = (name: string, source: string, p: Partial<Game> = {}): Game => ({
  id: `${source}:${++n}`, source, kind: "game", name, installed: true, installDir: `D:\\Games\\${name}`, exe: null, size: (n * 7 + 3) * 1e9, lastPlayed: now - n * day * 1.7,
  playtime: n * 140, owners: source === "steam" ? ["76561190000000001"] : [], detail: null, launcher: { steam: "Steam", epic: "Epic Games", hoyoplay: "HoYoPlay" }[source] ?? null,
  gachamod: null, storeUrl: null, status: null, actions: ["play", "launcher", "folder", "store", "remove"], steamApp: source === "steam" ? 1000 + n : null, extras: [], steamArgs: "", user: user(), artRev: 0, ...p,
});

const games: Game[] = [
  game("Baldur's Gate 3", "steam", { user: user({ favorite: true, links: [{ title: "bg3.wiki", url: "https://bg3.wiki" }, { title: "Build planner", url: "https://example.com/planner" }] }), detail: "Larian Studios" }),
  game("Zenless Zone Zero", "hoyoplay", { gachamod: "zzz", user: user({ favorite: true, playDefault: "mods" }), extras: [{ id: "xxmi", label: "Play with XXMI", target: "XXMI Launcher.exe", args: "", kind: "play" }] }),
  game("Cyberpunk 2077", "steam", { status: { state: "update", done: null, total: null, note: null }, extras: [{ id: "vortex", label: "Vortex", target: "vortex.exe", args: "", kind: "tool" }] }),
  game("Deadlock", "steam", { user: user({ playDefault: "grimoire" }), extras: [{ id: "grimoire", label: "Play modded in Grimoire", target: "Grimoire.exe", args: "", kind: "play" }] }),
  game("VRChat", "steam", { steamArgs: "--no-vr-hint", user: user({ args: "--fps=144" }), extras: [{ id: "launch:0", label: "Launch in VR mode", target: "", args: "", kind: "launch", tag: "VR" }, { id: "launch:1", label: "Launch in Desktop mode", target: "VRChat.exe", args: "--no-vr", kind: "launch", tag: "Desktop" }] }),
  game("Honkai: Star Rail", "hoyoplay", { gachamod: "hsr" }),
  game("Fortnite", "epic", { status: { state: "update", done: null, total: null, note: null } }),
  game("Arknights: Endfield", "gryphline", { gachamod: "ef" }),
  game("1.21.11", "modrinth", { kind: "instance", detail: "Minecraft 1.21.11 · Fabric", launcher: "Modrinth App" }),
  game("Milk Chocolate", "modrinth", { kind: "instance", detail: "Minecraft 1.21.11 · Fabric", launcher: "Modrinth App" }),
  game("Aged", "modrinth", { kind: "instance", detail: "Minecraft 1.20.1 · Fabric", launcher: "Modrinth App" }),
  game("1.20.1", "modrinth", { kind: "instance", detail: "Minecraft 1.20.1 · Forge", launcher: "Modrinth App", lastPlayed: now - 200 * day }),
  game("Elden Ring", "steam", { installed: false, size: null, actions: ["install", "store", "community"], lastPlayed: null }),
  game("Hollow Knight", "steam", { status: { state: "queued", done: 0, total: 9e8, note: null } }),
  game("Valorant", "riot", { launcher: "Riot Client" }),
  game("Beat Saber", "steam", { status: { state: "downloading", done: 6.2e9, total: 14.8e9, note: null } }),
  game("Wuthering Waves", "manual", { gachamod: "ww" }),
  game("Hades II", "steam", { installed: false, size: null, actions: ["install", "store"], lastPlayed: null }),
  game("Wallpaper Engine", "steam", { kind: "app" }),
  game("Stardew Valley", "gog", { status: { state: "broken", done: null, total: null, note: "Files are missing or damaged. Verify the files to fix it." } }),  game("Slime Rancher", "epic", { installed: false, size: null, actions: ["install"], lastPlayed: null }),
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
  theme: "dot", scheme: "dark", accent: "", startWithWindows: true, startHidden: true, closeToTray: true, onLaunch: "hide", summonKey: "Ctrl+Alt+G", steamApiKey: "",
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

export async function demoCall(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  await new Promise((r) => setTimeout(r, 120));
  switch (cmd) {
    case "library_get": return library;
    case "running_get": return [{ id: games[1]!.id, since: now - 1800 }];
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
    case "epic_update": return "Updating 1 Epic game through legendary.";
    case "epic_install_info": return { dir: "D:\\Epic Games", download: 2_400_000_000, disk: 5_100_000_000 };
    case "epic_install": return "Installing it in D:\\Epic Games.";
    case "disk_free": return 412_000_000_000;
    default: return null;
  }
}
