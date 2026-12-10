// Opening a game grows its cover into the game's page: the picture flies to its place there while the rest fades
// across (the browser's view transitions). Going back flies it home to its card. With motion off it just switches.
// Everything that opens a game's page comes through openGame, so they all fade the same way.
import { flushSync } from "react-dom";
import { back, currentRoute, go, previousRoute } from "../lib/store";

type Transition = { finished: Promise<void> };
const doc = document as Document & { startViewTransition?: (update: () => void) => Transition };
const calm = () => /^(reduced|0)$/.test(document.documentElement.getAttribute("data-motion") ?? "");

let flying: Promise<void> | null = null;
/** While a cover flies into a game's page: done once it has landed. A page's cover settles after that instead of
 *  making its own entrance. */
export const landing = () => flying;

function morph(update: () => void, from: Element | null | undefined, to: () => Element | null | undefined) {
  if (!doc.startViewTransition || calm()) { update(); return; }
  const a = from as HTMLElement | null | undefined;
  if (a) a.style.viewTransitionName = "cover";
  let b: HTMLElement | null = null;
  let landed = () => {};
  if (a) flying = new Promise<void>((r) => { landed = r; });
  const t = doc.startViewTransition(() => {
    if (a) a.style.viewTransitionName = "";
    flushSync(update);
    b = (to() as HTMLElement | null | undefined) ?? null;
    if (b && a) b.style.viewTransitionName = "cover";
  });
  void t.finished.finally(() => {
    if (b) b.style.viewTransitionName = "";
    flying = null;
    landed();
  });
}

/** Opens a game's page (or a group's); `from` is the picture that grows into it. */
export function openGame(g: { id: string }, from?: Element | null) {
  morph(() => go({ view: "game", id: g.id }), from, () => document.querySelector(".gp-cover-art"));
}

/** Back a step; from a game's page its cover flies back to the card it came from. */
export function goBack() {
  const r = currentRoute();
  if (r.view !== "game" || !r.id) { back(); return; }
  const id = CSS.escape(r.id);
  morph(back, document.querySelector(".gp-cover-art"),
    () => document.querySelector(`.spot[data-id="${id}"] .spot-cover-art`) ?? document.querySelector(`.gcard[data-id="${id}"] .card-art`));
}

/** Back to the library: a step back when that's where the page came from, so the cover flies home to its card. */
export function goHome() {
  if (previousRoute()?.view === "library") goBack();
  else go("library");
}
