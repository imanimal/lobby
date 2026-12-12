// Finding games by what's typed. It looks at the name (and the one nogames found it as, when it was renamed), a
// group's name ("Minecraft" finds the Modrinth instances), the details line ("Minecraft 1.21.11 · Fabric"),
// collections, the launcher, and where it came from. Initials work ("hsr", "bg3", "gta", "botw", "mw4" for
// MechWarrior 4, "ff14" for Final Fantasy XIV), and so do small typos ("minecarft", "valornt"). Hidden games and apps
// are found too. Best first: the whole name, then the name's start, a word's start, the initials, then the other
// fields; ties go to games in the library over hidden ones, installed ones, then the one played last.
import { displayName, sourceName, type Game } from "./api";
import { groupKey, groupName, groupOf, type GameGroup } from "./games";

export interface Hit {
  item: Game | GameGroup;
  score: number;
  /** What matched, when it wasn't the name (the details line, a collection, the launcher). */
  why?: string;
}

const ROMAN: Record<string, string> = {
  ii: "2", iii: "3", iv: "4", v: "5", vi: "6", vii: "7", viii: "8", ix: "9", x: "10", xi: "11", xii: "12", xiii: "13", xiv: "14", xv: "15", xvi: "16",
};

/** Accents off and apostrophes out, so "Baldur's" is one word and "Pokémon" is "pokemon". */
const fold = (s: string) => s.normalize("NFKD").replace(/[̀-ͯ]/g, "").replace(/['’`]/g, "");
const norm = (s: string) => fold(s).toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();

interface Field { norm: string; compact: string; words: string[]; initials: string[]; weight: number; why?: string }

function field(text: string, weight: number, why?: string): Field {
  const f = fold(text);
  const n = norm(text);
  const words = n.split(" ").filter(Boolean);
  // "MechWarrior" is also "Mech Warrior", for its initials and for a word that starts inside it
  const parts = f.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase().replace(/[^a-z0-9]+/g, " ").trim().split(" ").filter(Boolean);
  const last = words[words.length - 1];
  // a roman numeral counts as its number too ("V" at the end of a name, "XIV" anywhere)
  const roman = (w: string) => (ROMAN[w] && (w.length > 1 || w === last) ? ROMAN[w] : undefined);
  const all = new Set([...words, ...parts]);
  for (const w of words) { const r = roman(w); if (r) all.add(r); }
  // a numeral in the initials as its first letter, as its number, or whole: "fff", "ff14", and "ffxiv" for Final Fantasy XIV
  const ini = (list: string[], numerals: "letter" | "number" | "whole") =>
    list.map((w) => (/^\d+$/.test(w) ? w : !roman(w) || numerals === "letter" ? w[0] : numerals === "number" ? roman(w) : w)).join("");
  const initials = (["letter", "number", "whole"] as const).flatMap((m) => [ini(words, m), ini(parts, m)]);
  return { norm: n, compact: n.replace(/ /g, ""), words: [...all], initials: [...new Set(initials)], weight, why };
}

/** Edits from a to b (a swap of two letters counts as one). */
function distance(a: string, b: string): number {
  const d: number[][] = Array.from({ length: a.length + 1 }, (_, i) => [i, ...Array<number>(b.length).fill(0)]);
  for (let j = 1; j <= b.length; j++) d[0]![j] = j;
  for (let i = 1; i <= a.length; i++) {
    for (let j = 1; j <= b.length; j++) {
      const cost = a[i - 1] === b[j - 1] ? 0 : 1;
      let v = Math.min(d[i - 1]![j]! + 1, d[i]![j - 1]! + 1, d[i - 1]![j - 1]! + cost);
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) v = Math.min(v, d[i - 2]![j - 2]! + 1);
      d[i]![j] = v;
    }
  }
  return d[a.length]![b.length]!;
}

/** A word typed with a slip or two: the same first letter, then one edit (two in long words) from the word's start. */
function nearly(t: string, w: string): boolean {
  if (t.length < 4 || w[0] !== t[0]) return false;
  const most = t.length >= 7 ? 2 : 1;
  for (const len of [t.length - 1, t.length, t.length + 1]) {
    if (len <= 0 || len > w.length) continue;
    if (distance(t, w.slice(0, len)) <= most) return true;
  }
  return false;
}

/** How well one typed word matches a field; 0 is no match. */
function wordScore(f: Field, t: string): number {
  if (f.words.includes(t)) return 820;
  if (f.words.some((w) => w.startsWith(t))) return 780;
  if (f.initials.some((a) => a.startsWith(t))) return 740;
  if (t.length >= 3 && f.initials.some((a) => a.includes(t))) return 700;
  if (t.length >= 3 && f.compact.includes(t)) return 600;
  if (f.words.some((w) => nearly(t, w))) return 380;
  return 0;
}

/** How well the whole query matches a field; 0 is no match. */
function wholeScore(f: Field, q: string, qc: string): number {
  if (f.norm === q || f.compact === qc) return 1000;
  if (f.norm.startsWith(q) || f.compact.startsWith(qc)) return 900;
  if (f.initials.includes(qc)) return 860;
  return 0;
}

function fieldsOf(g: Game): Field[] {
  const name = displayName(g);
  const key = groupKey(g);
  return [
    field(name, 1),
    g.name !== name ? field(g.name, 0.9, g.name) : null,
    key ? field(groupName(key), 0.7, g.detail ?? groupName(key)) : null,
    g.detail ? field(g.detail, 0.6, g.detail) : null,
    ...g.user.collections.map((c) => field(c, 0.55, `In ${c}`)),
    g.launcher ? field(g.launcher, 0.45, g.launcher) : null,
    field(sourceName(g.source), 0.45, sourceName(g.source)),
    g.user.hidden ? field("hidden", 0.4, "Hidden") : null,
    g.user.favorite ? field("favourite favorite", 0.4) : null,
  ].filter((f): f is Field => !!f);
}

function match(fields: Field[], q: string): { score: number; why?: string } {
  const qn = norm(q);
  if (!qn) return { score: 0 };
  const qc = qn.replace(/ /g, "");
  let best = 0, why: string | undefined;
  for (const f of fields) {
    const s = wholeScore(f, qn, qc) * f.weight;
    if (s > best) { best = s; why = f.why; }
  }
  // every typed word has to match somewhere, each where it matches best; the weakest one sets the score
  const tokens = qn.split(" ");
  let weakest = Infinity, weakWhy: string | undefined;
  for (const t of tokens) {
    let top = 0, topWhy: string | undefined;
    for (const f of fields) {
      const s = wordScore(f, t) * f.weight;
      if (s > top) { top = s; topWhy = f.why; }
    }
    if (top < weakest) { weakest = top; weakWhy = topWhy; }
    if (!top) break;
  }
  if (weakest > best) { best = weakest; why = weakWhy; }
  return { score: best, why };
}

/** How well `q` matches some text that isn't a game: each piece with its weight (a name at 1, extra words lower). */
export function textScore(q: string, ...texts: Array<[string, number]>): number {
  return match(texts.map(([t, w]) => field(t, w)), q).score;
}

/** Letters in order, close together: the last try when nothing else matched ("bldrs" for Baldur's Gate). */
function inOrder(name: string, q: string): boolean {
  const n = norm(name).replace(/ /g, ""), s = norm(q).replace(/ /g, "");
  if (s.length < 3) return false;
  let i = 0, start = -1, end = -1;
  for (let k = 0; k < n.length && i < s.length; k++) if (n[k] === s[i]) { if (start < 0) start = k; end = k; i++; }
  return i === s.length && end - start < s.length * 3;
}

const rank = (a: Hit, b: Hit) => {
  const ga = "games" in a.item ? a.item.games[0]! : a.item, gb = "games" in b.item ? b.item.games[0]! : b.item;
  return b.score - a.score || Number(a.item === ga && ga.user.hidden) - Number(b.item === gb && gb.user.hidden)
    || Number(gb.installed) - Number(ga.installed) || (gb.lastPlayed ?? 0) - (ga.lastPlayed ?? 0);
};

/** Everything that matches `q`, best first. Versions of one game (Minecraft instances) also come as their group when
 *  its name matches, ahead of the instances themselves. */
export function search(games: Game[], q: string): Hit[] {
  if (!norm(q)) return [];
  const hits: Hit[] = [];
  for (const g of games) {
    const m = match(fieldsOf(g), q);
    if (m.score > 0) hits.push({ item: g, score: m.score, why: m.why });
  }
  const shown = games.filter((g) => !g.user.hidden);
  const keys = new Set(shown.map(groupKey).filter((k): k is string => !!k));
  for (const k of keys) {
    const grp = groupOf(shown, k);
    if (!grp || grp.games.length < 2) continue;
    const m = match([field(grp.name, 1), field(sourceName(grp.games[0]!.source), 0.45)], q);
    if (m.score > 0) hits.push({ item: grp, score: m.score + 1 });
  }
  if (!hits.length) {
    for (const g of games) if (inOrder(displayName(g), q)) hits.push({ item: g, score: 50 });
  }
  return hits.sort(rank);
}
