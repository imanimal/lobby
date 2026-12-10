// Double-click to play. A click on a game (its card, banner, or sidebar row) opens its page at once, so the second
// click of a double-click lands on that page and never reaches the card. So the first click arms a play instead:
// the next press near the same spot within the double-click time starts the game, and that press does nothing else
// (it doesn't also press whatever the new page put under the pointer).
import type { Game } from "../lib/api";
import { play } from "../lib/store";
import { burst } from "./fx";

/** Windows' double-click time and a little more room than its 4px box, since the page under the pointer moves. */
const TIME = 500;
const NEAR = 10;

let armed: { g: Game; t: number; x: number; y: number } | null = null;

/** Call from a game's click handler. A click from the keyboard (detail 0) arms nothing. */
export function armPlay(g: Game, e: { clientX: number; clientY: number; detail: number }) {
  armed = e.detail === 1 ? { g, t: performance.now(), x: e.clientX, y: e.clientY } : null;
}

/** The rest of a press that started a game: its mouse events, click, and double-click go nowhere. */
function swallow() {
  const types = ["mousedown", "mouseup", "click", "dblclick", "auxclick"] as const;
  const stop = (e: Event) => { e.preventDefault(); e.stopImmediatePropagation(); };
  let done = false;
  const end = () => {
    if (done) return;
    done = true;
    for (const t of types) window.removeEventListener(t, stop, true);
    window.removeEventListener("click", after, true);
  };
  // the double-click comes right after the click, in the same task
  const after = () => window.setTimeout(end, 0);
  for (const t of types) window.addEventListener(t, stop, true);
  window.addEventListener("click", after, true);
  window.setTimeout(end, 1000);
}

/** Watches for the second press. Returns the way to stop. */
export function listenForDoublePlay(): () => void {
  const down = (e: PointerEvent) => {
    const a = armed;
    if (!a) return;
    armed = null;
    if (e.button !== 0 || !e.isPrimary || performance.now() - a.t > TIME || Math.hypot(e.clientX - a.x, e.clientY - a.y) > NEAR) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    swallow();
    void play(a.g);
    burst({ x: e.clientX, y: e.clientY }, { n: 14, reach: 56 });
  };
  window.addEventListener("pointerdown", down, true);
  return () => window.removeEventListener("pointerdown", down, true);
}
