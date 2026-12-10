// The menus a game has wherever it shows (a card, the sidebar, the title bar, the game's page), and the ways to start it.
import type { MenuEntry } from "../ui/ContextMenu";
import { displayName, type Game } from "../lib/api";
import { act, go, library, play, setUser } from "../lib/store";
import { askRemove, editArt, editCollections } from "./dialogs";

const steamAccounts = () => library.get()?.accounts ?? [];

/** The ways to start a game: with or without mods, its extra programs, another Steam account. */
export function playMenu(g: Game): MenuEntry[] {
  const owners = steamAccounts().filter((a) => g.owners.includes(a.id64));
  const others = steamAccounts().filter((a) => !g.owners.includes(a.id64));
  const plays = g.extras.filter((e) => e.kind === "play");
  return [
    !!g.gachamod && { label: g.user.modsDefault ? "Play with mods (usual)" : "Play with mods", icon: "mods", title: "Starts it through gachamod with your mods on", onClick: () => void play(g, { via: "mods" }) },
    !!g.gachamod && { label: g.user.modsDefault ? "Play without mods" : "Play without mods (usual)", icon: "play", onClick: () => void play(g, { via: "plain" }) },
    !!g.user.playWith && { label: "Play the usual way, not with your program", icon: "play", title: g.user.playWith, onClick: () => void play(g, { via: "plain" }) },
    ...plays.map((e) => ({ label: e.label, icon: "zap" as const, title: `${e.target} ${e.args}`.trim(), onClick: () => void play(g, { via: e.id }) })),
    g.source === "steam" && (owners.length > 1 || others.length > 0) && { header: "Play as" },
    ...(g.source === "steam" ? [...owners, ...others].map((a) => ({
      label: a.persona, img: a.hasAvatar ? `http://art.localhost/avatar/${a.id64}` : undefined, icon: a.hasAvatar ? undefined : ("user" as const),
      checked: g.user.account ? g.user.account === a.id64 : undefined,
      title: g.owners.includes(a.id64) ? `${a.persona} owns it` : `${a.persona} may not own it (Family Sharing works if it's shared with them)`,
      onClick: () => void play(g, { account: a.id64 }),
    })) : []),
  ];
}

export function gameMenu(g: Game): MenuEntry[] {
  const has = (a: string) => g.actions.includes(a);
  const tools = g.extras.filter((e) => e.kind === "tool");
  const ways = playMenu(g).filter(Boolean);
  return [
    g.installed
      ? { label: "Play", icon: "play", keys: "Enter", onClick: () => void play(g) }
      : has("install") && { label: "Install", icon: "install", onClick: () => void act(g, "install") },
    ways.length > 0 && g.installed && { label: "Start another way", icon: "play", items: ways },
    { label: "Open page", icon: "info", onClick: () => go({ view: "game", id: g.id }) },
    !!g.launcher && has("launcher") && { label: `Open in ${g.launcher}`, icon: "external", onClick: () => void act(g, "launcher") },
    g.user.links.length > 0 && { label: "Open its pages", icon: "web", title: g.user.links.map((l) => l.title || l.url).join(", "), onClick: () => void act(g, "links") },
    ...tools.map((e) => ({ label: `Open ${e.label}`, icon: "tool" as const, onClick: () => void act(g, `extra:${e.id}`) })),
    "-",
    { label: g.user.favorite ? "Take out of favourites" : "Add to favourites", icon: "star", onClick: () => void setUser(g, { favorite: !g.user.favorite }) },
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
        has("shortcut") && { label: "Desktop shortcut", icon: "link", title: "Starts the game through Lobby, so the right Steam account signs in first", onClick: () => void act(g, "shortcut") },
        has("uninstall") && "-",
        has("uninstall") && { label: "Uninstall", icon: "trash", danger: true, title: "Steam asks before it removes anything", onClick: () => void act(g, "uninstall") },
        has("remove") && { label: "Remove from Lobby", icon: "x", danger: true, title: "Takes it off the list. Nothing on disk changes", onClick: () => askRemove(g) },
      ],
    },
  ];
}

export const gameTitle = (g: Game) => displayName(g);
