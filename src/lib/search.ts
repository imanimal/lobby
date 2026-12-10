// Matching a few typed letters to game names.

/** How well `q` matches `name`: word starts beat letters inside words; 0 is no match. */
export function score(name: string, q: string): number {
  const n = name.toLowerCase();
  const s = q.toLowerCase().trim();
  if (!s) return 1;
  if (n.startsWith(s)) return 100;
  const words = n.split(/[^a-z0-9]+/).filter(Boolean);
  if (words.some((w) => w.startsWith(s))) return 80;
  // initials: "bg3" finds Baldur's Gate 3, "hsr" Honkai: Star Rail
  const initials = words.map((w) => (/^\d+$/.test(w) ? w : w[0])).join("");
  if (initials.startsWith(s)) return 70;
  if (n.includes(s)) return 50;
  // letters in order
  let i = 0;
  for (const c of n) if (c === s[i]) i++;
  return i === s.length ? 10 : 0;
}
