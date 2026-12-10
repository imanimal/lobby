// Text helpers. Lobby is English only; these keep the kit's calls readable and fill in {name} slots.
export function t(text: string, vars?: Record<string, string | number>): string {
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}
/** Singular or plural by `n`, with {n} filled in. */
export function tn(n: number, one: string, many: string, vars?: Record<string, string | number>): string {
  return t(n === 1 ? one : many, { n, ...vars });
}
export const tb = (text: string) => text;
export const english = (text: string) => text;
