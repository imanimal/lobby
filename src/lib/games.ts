// Small facts about games that several screens show.
import { displayName, sourceName, type Game } from "./api";

export interface PlayWay { id: string; label: string; tag: string; title?: string }

/** The ways a game can start: the usual way, Steam's launch choices (VR or desktop, safe mode), then gachamod and
 * the other ways nogames found (XXMI, Grimoire, a mod loader, a second shortcut). Play uses `user.playDefault` while
 * the game still has that way. */
export function playWays(g: Game): PlayWay[] {
  const choices = g.extras.filter((e) => e.kind === "launch");
  const extras = g.extras.filter((e) => e.kind === "play");
  const modded = !!g.gachamod || extras.length > 0;
  // a game with several builds in its folder (PC and VR): the one its own shortcut starts
  const own = g.extras.find((e) => e.kind === "self");
  return [
    choices.length
      ? { id: "", label: "Let Steam pick", tag: "", title: "Steam starts the one you chose there, or asks which" }
      : { id: "", label: own?.label ?? (modded ? "Without mods" : "The usual way"), tag: own?.tag ?? "", title: own?.target },
    ...choices.map((e) => ({
      id: e.id, label: e.label, tag: e.tag || "Other",
      title: e.tag === "VR" ? "Steam starts its VR mode, with only the launch options set in Steam" : `Starts ${`${e.target} ${e.args}`.trim()} from the game's folder, with Steam signed in`,
    })),
    ...(g.gachamod ? [{ id: "mods", label: "With mods (gachamod)", tag: "Mods", title: "gachamod starts it with your mods on" }] : []),
    ...extras.map((e) => ({
      id: e.id, label: e.label, title: `${e.target} ${e.args}`.trim(),
      tag: e.tag || (e.id.startsWith("loader:") ? "Loader" : "Other"),
    })),
    ...(own ? [{ id: "ask", label: "Ask each time", tag: "Asks", title: "Play asks which one to start, as Steam does for a game with a VR mode" }] : []),
  ];
}

/** The way Play starts the game now. */
export function defaultWay(g: Game): PlayWay {
  const ways = playWays(g);
  return ways.find((w) => w.id === g.user.playDefault) ?? ways[0]!;
}

/** Installed games, any running now first, then the one played last. */
export function recentGames(games: Game[], n: number, live: ReadonlyArray<{ id: string }> = []) {
  const on = (g: Game) => (live.some((r) => r.id === g.id) ? 1 : 0);
  return games.filter((g) => g.installed && (g.lastPlayed || on(g)) && !g.user.hidden)
    .sort((a, b) => on(b) - on(a) || (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0)).slice(0, n);
}

export const hours = (mins: number | null | undefined) => (!mins ? "" : mins < 60 ? `${mins} min` : `${(mins / 60).toFixed(mins < 600 ? 1 : 0)} h`);

// ── groups: versions of one game (Minecraft instances) show as one card that opens a page with each of them ──

export interface GameGroup { key: string; name: string; games: Game[] }
const GROUP_NAMES: Record<string, string> = { modrinth: "Minecraft" };

export const groupKey = (g: Game) => (g.kind === "instance" ? `group:${g.source}` : null);
export const isGroupKey = (id: string | undefined) => !!id?.startsWith("group:");
export const groupName = (key: string) => GROUP_NAMES[key.slice(6)] ?? sourceName(key.slice(6));
export const byName = (a: Game, b: Game) => displayName(a).localeCompare(displayName(b));

/** A group's games, the one played last first. */
export function groupOf(games: Game[], key: string): GameGroup | null {
  const list = games.filter((g) => groupKey(g) === key).sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0) || byName(a, b));
  return list.length ? { key, name: groupName(key), games: list } : null;
}

/** The list with each group's games folded into one entry where the first of them was. A group of one stays a game. */
export function folded(list: Game[]): Array<Game | GameGroup> {
  const n = new Map<string, number>();
  for (const g of list) { const k = groupKey(g); if (k) n.set(k, (n.get(k) ?? 0) + 1); }
  const out: Array<Game | GameGroup> = [];
  const done = new Set<string>();
  for (const g of list) {
    const k = groupKey(g);
    if (!k || (n.get(k) ?? 0) < 2) { out.push(g); continue; }
    if (done.has(k)) continue;
    done.add(k);
    out.push(groupOf(list, k)!);
  }
  return out;
}
export const isGroup = (x: Game | GameGroup): x is GameGroup => "games" in x;
