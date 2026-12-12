// The menus a game has wherever it shows (a card, the sidebar, the title bar, the game's page), the ways to start it,
// and the menus of the other things that show in more than one place (a group of versions, a Steam account, a page).
import type { MenuEntry, MenuItem } from "../ui/ContextMenu";
import { api, artUrl, displayName, LEGENDARY_URL, openUrl, type EpicAccount, type Extra, type Game, type Link, type SteamAccount } from "../lib/api";
import { act, fail, go, install, library, play, rescan, rescanning, running, setUser, stopGame, stopSwitch, switchSteam, switching } from "../lib/store";
import { openGame } from "../ui/transition";
import { cheer } from "../ui/fx";
import { defaultWay, playWays, type GameGroup } from "../lib/games";
import { toast } from "../ui/toast";
import { addGames, askRemove, askSteamPassword, askUninstall, editArt, editCollections, editLaunch } from "./dialogs";

const steamAccounts = () => library.get()?.accounts ?? [];
/** A program that belongs to a game, as a menu item: nogames already names them "Open Vortex". */
const toolLabel = (e: Extra) => (/^open /i.test(e.label) ? e.label : `Open ${e.label}`);

/** The ways to start a game (Steam's launch choices, with or without mods, its other programs), which one Play uses,
 * another Steam account, and its launch options. */
export function playMenu(g: Game): MenuEntry[] {
  const owners = steamAccounts().filter((a) => g.owners.includes(a.id64));
  const others = steamAccounts().filter((a) => !g.owners.includes(a.id64));
  const ways = playWays(g);
  const usual = defaultWay(g).id;
  return [
    ...(ways.length > 1 ? ways.filter((w) => w.id !== "ask").map((w) => ({
      label: w.label, icon: w.id === "" || w.id.startsWith("launch:") ? ("play" as const) : w.id === "mods" ? ("mods" as const) : ("zap" as const), title: w.title,
      onClick: () => void play(g, { via: w.id || "plain" }),
    })) : []),
    ways.length > 1 && {
      label: "Play button starts", icon: "sliders", items: ways.map((w) => ({ label: w.label, checked: w.id === usual, onClick: () => void setUser(g, { playDefault: w.id }) })),
    },
    ways.length === 1 && !!g.user.playWith && { label: "Play the usual way, not with your program", icon: "play", title: g.user.playWith, onClick: () => void play(g, { via: "plain" }) },
    g.source === "steam" && (owners.length > 1 || others.length > 0) && { header: "Play as" },
    ...(g.source === "steam" ? [...owners, ...others].map((a) => ({
      label: a.persona, img: a.hasAvatar ? `http://art.localhost/avatar/${a.id64}` : undefined, icon: a.hasAvatar ? undefined : ("user" as const),
      checked: g.user.account ? g.user.account === a.id64 : undefined,
      title: g.owners.includes(a.id64) ? `${a.persona} owns it` : `${a.persona} may not own it (Family Sharing works if it's shared with them)`,
      onClick: () => void play(g, { account: a.id64 }),
    })) : []),
    "-",
    { label: "Launch options…", icon: "sliders", title: launchTitle(g), onClick: () => editLaunch(g) },
  ];
}

const launchTitle = (g: Game) => [g.user.args && `Yours: ${g.user.args}`, g.steamArgs && `Set in Steam: ${g.steamArgs}`].filter(Boolean).join(". ") || "Options added when the game starts";

/** The game's mod managers: the one in use opens straight from the menu, and the others sit one step in. Picking
 *  another opens it and makes it the one the menu shows from then on. */
function managerItems(g: Game): MenuEntry[] {
  const all = g.extras.filter((e) => e.kind === "manager");
  const [first, ...rest] = all;
  if (!first) return [];
  const open = (e: Extra) => void act(g, `extra:${e.id}`);
  return [
    { label: `Open ${first.label}`, icon: "tool", title: rest.length ? "Its mod manager. Others are under Other mod managers" : "Its mod manager", onClick: () => open(first) },
    rest.length > 0 && {
      label: "Other mod managers", icon: "sliders",
      items: rest.map((e) => ({
        label: `Open ${e.label}`, title: `Opens it, and makes it the one this menu shows for ${displayName(g)}`,
        onClick: () => { open(e); void setUser(g, { manager: e.id.slice(4) }); },
      })),
    },
  ];
}

const isRunning = (g: Game) => running.get().some((r) => r.id === g.id);

/** The Play button's menu, from its arrow or a right-click: every way to start the game laid out first, then all that
 * a card's menu has (favourites, collections, art, folder, uninstall), so nothing hides behind a second button. */
export function playButtonMenu(g: Game): MenuEntry[] {
  if (!g.installed || isRunning(g)) return gameMenu(g);
  const way = defaultWay(g);
  return [
    { label: way.id ? `Play: ${way.label}` : "Play", icon: "play", keys: "Enter", onClick: () => void play(g) },
    ...playMenu(g),
    "-",
    ...gameMenu(g, false),
  ];
}

/** A paused download picks up where it stopped, so it says so. */
export const installLabel = (g: Game) => (g.status?.state === "paused" ? "Resume download" : "Install");

/** Uninstall, said the way it happens for this game (`Game.uninstall`). nogames asks first only where nothing else will. */
function uninstallItem(g: Game): MenuItem {
  const run = () => void act(g, "uninstall");
  const base = { icon: "trash", danger: true } as const;
  switch (g.uninstall) {
    case "steam": return { ...base, label: "Uninstall", title: "Steam asks before it removes anything", onClick: run };
    case "program": return { ...base, label: "Uninstall", title: `Opens ${g.launcher ? `${g.launcher}'s` : "its"} uninstaller, which asks first`, onClick: run };
    case "launcher": return { ...base, label: `Uninstall in ${g.launcher ?? "its launcher"}`, title: `Opens ${g.launcher ?? "its launcher"}, which removes it`, onClick: run };
    case "folder": return { ...base, label: "Uninstall", title: "It has no uninstaller, so this opens its folder for you to delete", onClick: run };
    default: return { ...base, label: "Uninstall…", title: g.uninstall === "recycle" ? "Asks first, then moves its folder to the Recycle Bin" : "Asks first, then legendary deletes its files", onClick: () => askUninstall(g) };
  }
}

export function gameMenu(g: Game, start = true): MenuEntry[] {
  const has = (a: string) => g.actions.includes(a);
  const tools = g.extras.filter((e) => e.kind === "tool");
  const ways = playMenu(g).filter(Boolean);
  const live = isRunning(g);
  return [
    start && live && { label: "Stop", icon: "x", title: "Asks it to close, as its own X button does, so it can save first", onClick: () => void stopGame(g) },
    start && live && { label: "End task", icon: "x", danger: true, title: "Ends its programs outright. Anything it hasn't saved is lost", onClick: () => void stopGame(g, true) },
    start && !live && (g.installed
      ? { label: "Play", icon: "play", keys: "Enter", onClick: () => void play(g) }
      : has("install") && { label: installLabel(g), icon: "install", onClick: () => install(g) }),
    start && !live && ways.length > 0 && g.installed && { label: "Start options", icon: "sliders", items: ways },
    { label: "Open page", icon: "info", onClick: () => openGame(g) },
    !!g.launcher && has("launcher") && { label: `Open in ${g.launcher}`, icon: "external", onClick: () => void act(g, "launcher") },
    g.user.links.length > 0 && { label: "Open its pages", icon: "web", title: g.user.links.map((l) => l.title || l.url).join(", "), onClick: () => void act(g, "links") },
    ...managerItems(g),
    ...tools.map((e) => ({ label: toolLabel(e), icon: "tool" as const, onClick: () => void act(g, `extra:${e.id}`) })),
    "-",
    {
      label: g.user.favorite ? "Take out of favourites" : "Add to favourites", icon: "star",
      onClick: () => { void setUser(g, { favorite: !g.user.favorite }); if (!g.user.favorite) cheer(g.id, "fav"); },
    },
    { label: "Collections", icon: "layers", onClick: () => editCollections(g) },
    { label: "Change art", icon: "image", onClick: () => editArt(g) },
    { label: g.user.hidden ? "Show in the library" : "Hide from the library", icon: g.user.hidden ? "eye" : "hide", onClick: () => void setUser(g, { hidden: !g.user.hidden }) },
    "-",
    {
      label: "Manage", icon: "sliders", items: [
        has("folder") && { label: "Open install folder", icon: "folder", title: g.installDir ?? undefined, onClick: () => void act(g, "folder") },
        has("store") && { label: "Store page", icon: "web", onClick: () => void act(g, "store") },
        has("community") && { label: "Community hub", icon: "user", onClick: () => void act(g, "community") },
        has("achievements") && { label: "Achievements", icon: "trophy", onClick: () => void act(g, "achievements") },
        has("verify") && { label: "Verify files", icon: "check", title: "Steam checks the files and downloads any that are missing or damaged", onClick: () => void act(g, "verify") },
        has("shortcut") && { label: "Desktop shortcut", icon: "link", title: g.source === "steam" ? "Starts the game through nogames, so the right Steam account signs in first" : "Starts the game through nogames", onClick: () => void act(g, "shortcut") },
        has("uninstall") && "-",
        has("uninstall") && uninstallItem(g),
        has("remove") && { label: "Remove from nogames", icon: "x", danger: true, title: "Takes it off the list. Nothing on disk changes", onClick: () => askRemove(g) },
      ],
    },
  ];
}

export const gameTitle = (g: Game) => displayName(g);

/** Copies `text` and says so. */
export function copyItem(label: string, text: string): MenuItem {
  return {
    label, icon: "copy", title: text,
    onClick: () => void navigator.clipboard.writeText(text).then(() => toast("Copied.", "info"), () => toast("Couldn't reach the clipboard.", true)),
  };
}

/** Versions of one game (Minecraft instances): open the group, play the one played last, or any one's own menu. */
export function groupMenu(grp: GameGroup, here = false): MenuEntry[] {
  const last = grp.games[0]!;
  return [
    { label: `Play ${displayName(last)}`, icon: "play", onClick: () => void play(last) },
    !here && { label: `Open ${grp.name}`, icon: "info", onClick: () => openGame({ id: grp.key }) },
    !!last.launcher && last.actions.includes("launcher") && { label: `Open ${last.launcher}`, icon: "external", onClick: () => void act(last, "launcher") },
    { header: "Instances" },
    ...grp.games.map((g) => ({ label: displayName(g), icon: "play" as const, items: gameMenu(g) })),
  ];
}

/** Whether Steam signs in to it without asking for the password. */
export const signsInAlone = (a: SteamAccount) => a.remembered || a.saved === "password" || a.saved === "sign-in";

/** How nogames or Steam signs in to it, for its line on the Accounts page. */
export function signInState(a: SteamAccount) {
  if (a.saved === "password") return "password saved";
  if (a.saved === "sign-in") return "sign-in kept";
  return a.remembered ? "Steam remembers it" : "needs its password";
}

async function forgetSignIn(a: SteamAccount) {
  try {
    await api.steamSignInForget(a.id64);
    toast(`nogames forgot the ${a.saved === "password" ? "password" : "sign-in"} for ${a.persona}.`, "info");
  } catch (e) { fail(`nogames still has the ${a.saved === "password" ? "password" : "sign-in"} for ${a.persona}.`, e); }
}

/** A saved Steam account: sign Steam in to it, the password and sign-in nogames keeps for it, its profile, and its
 * names. */
export function accountMenu(a: SteamAccount): MenuEntry[] {
  const kept = a.saved === "password" || a.saved === "sign-in";
  return [
    switching.get() === a.id64 ? { label: "Stop signing in", icon: "x", onClick: stopSwitch } : {
      label: a.signedIn ? "Signed in now" : `Sign Steam in as ${a.persona}`, img: a.hasAvatar ? artUrl("avatar", a.id64) : undefined, icon: a.hasAvatar ? undefined : "user",
      disabled: a.signedIn, title: signsInAlone(a) ? "Restarts Steam signed in to this account" : "Steam asks for this one's password. Save it here to skip that",
      onClick: () => void switchSteam(a),
    },
    {
      label: a.saved === "password" ? "Change its saved password…" : "Save its password…", icon: "key",
      title: "nogames keeps it in Windows Credential Manager and signs Steam back in with it after Steam signs this account out",
      onClick: () => askSteamPassword(a),
    },
    kept && {
      label: a.saved === "password" ? "Forget its password" : "Forget its sign-in", icon: "trash", danger: true,
      title: "Takes what nogames keeps for this account out of Windows Credential Manager. Steam's own saved sign-in stays",
      onClick: () => void forgetSignIn(a),
    },
    a.saved === "off" && {
      label: "Keep its sign-in in nogames", icon: "lock",
      title: "nogames copies Steam's sign-in for this account again, so it can sign Steam back in later",
      onClick: () => void api.steamSignInKeep(a.id64).then(
        () => toast(`nogames keeps the sign-in for ${a.persona} again.`, "info"),
        (e) => fail(`nogames couldn't keep the sign-in for ${a.persona}.`, e)),
    },
    "-",
    { label: "Steam profile", icon: "web", onClick: () => void openUrl(`https://steamcommunity.com/profiles/${a.id64}`) },
    "-",
    copyItem("Copy account name", a.accountName),
    copyItem("Copy Steam ID", a.id64),
  ];
}

/** The Epic account legendary signed in to: look for updates, the Epic launcher for buying, its name, sign out.
 * `signOut` and `check` are the screen's own, so their busy state shows. */
export function epicMenu(e: EpicAccount, signOut: () => void, check: () => void): MenuEntry[] {
  return [
    { label: "Look for updates now", icon: "refresh", disabled: !!e.busy, title: e.busy ? "legendary is busy with something else. Try again once it's done" : undefined, onClick: check },
    { label: "Open the Epic launcher", icon: "external", title: "To buy or install games", onClick: () => void openUrl("com.epicgames.launcher://store") },
    { label: "About legendary", icon: "web", title: LEGENDARY_URL, onClick: () => void openUrl(LEGENDARY_URL) },
    !!e.name && copyItem("Copy account name", e.name),
    "-",
    { label: "Sign out", icon: "power", danger: true, title: "legendary forgets the account. Your games stay installed", onClick: signOut },
  ];
}

/** The two ways to sign in to Epic, before there's an account. */
export function epicSignInMenu(web: () => void, launcher: () => void): MenuEntry[] {
  return [
    { label: "Sign in to Epic", icon: "web", title: "Epic's own sign-in page opens in a window", onClick: web },
    { label: "Use the Epic launcher's sign-in", icon: "key", title: "Nothing to type, but the Epic launcher is signed out afterwards", onClick: launcher },
    "-",
    { label: "About legendary", icon: "external", title: LEGENDARY_URL, onClick: () => void openUrl(LEGENDARY_URL) },
  ];
}

/** A page that opens with a game: open it, copy it, move it, or take it off. */
export function linkMenu(g: Game, i: number): MenuEntry[] {
  const links = g.user.links;
  const l = links[i]!;
  const save = (next: Link[]) => void setUser(g, { links: next });
  const move = (d: number) => { const n = [...links]; const [x] = n.splice(i, 1); n.splice(i + d, 0, x!); save(n); };
  return [
    { label: "Open in your browser", icon: "external", title: l.url, onClick: () => void openUrl(l.url) },
    copyItem("Copy address", l.url),
    "-",
    { label: "Move up", icon: "up", disabled: i === 0, onClick: () => move(-1) },
    { label: "Move down", icon: "down", disabled: i === links.length - 1, onClick: () => move(1) },
    "-",
    { label: "Remove", icon: "trash", danger: true, onClick: () => save(links.filter((_, j) => j !== i)) },
  ];
}

/** Another way to start a game or a program that belongs to it, as listed on its page. */
export function extraMenu(g: Game, id: string): MenuEntry[] {
  if (id === "mods") return [{ label: "Play with mods", icon: "mods", onClick: () => void play(g, { via: "mods" }) }, ...asDefault(g, "mods")];
  const e = g.extras.find((x) => x.id === id);
  if (!e) return [];
  const line = `${e.target.includes(" ") ? `"${e.target}"` : e.target} ${e.args}`.trim();
  if (e.kind === "tool") {
    return [
      { label: toolLabel(e), icon: "tool", onClick: () => void act(g, `extra:${e.id}`) },
      /[\\/]/.test(e.target) && { label: "Open its folder", icon: "folder", onClick: () => void api.openPath(e.target.replace(/[\\/][^\\/]*$/, "")).then(() => toast(`Opened ${e.label.replace(/^open /i, "")}'s folder.`, "info"), (x) => fail("That folder didn't open.", x)) },
      copyItem("Copy its path", e.target),
    ];
  }
  return [
    { label: `Start: ${e.label}`, icon: "play", onClick: () => void play(g, { via: e.id }) },
    ...asDefault(g, e.id),
    !!e.target && copyItem("Copy command line", line),
    "-",
    { label: "Launch options…", icon: "sliders", title: launchTitle(g), onClick: () => editLaunch(g) },
  ];
}

const asDefault = (g: Game, id: string): MenuEntry[] => [
  { label: "Play button starts this", checked: defaultWay(g).id === id, onClick: () => void setUser(g, { playDefault: defaultWay(g).id === id ? "" : id }) },
];

/** The library button at the top of the sidebar. */
export const libraryMenu = (): MenuEntry[] => [
  { label: "Every game", icon: "library", onClick: () => go("library") },
  { label: "Add games", icon: "plus", onClick: addGames },
  { label: rescanning.get() ? "Looking for games now" : "Look for games again", icon: "refresh", disabled: rescanning.get(), onClick: () => void rescan() },
];
