// A picture that leans toward the pointer and catches a little light, then settles back when the pointer leaves: the
// library's cards, the spotlight's cover on home, and the cover on a game's page share this one. It sets --rx and --ry
// (degrees) and --gx and --gy (where the light sits, in %) on the element, and data-lean while the pointer is on it;
// each theme's CSS turns those into a transform and a shine. The box is measured once as the pointer comes in (a
// leaning box would measure differently each frame) and again after a scroll. Touch doesn't lean, and nothing leans
// with motion off.
import { useEffect, useLayoutEffect, type RefObject } from "react";
import { landing } from "./transition";
import { oneShot } from "./motion";

/** A page's cover arriving: when it flew in from a card it settles with a small wobble once it has landed; opened any
 *  other way it swings in on its own. */
export function useArrival(ref: RefObject<HTMLElement | null>) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const p = landing();
    if (p) void p.then(() => oneShot(el, "settle"));
    else oneShot(el, "arrive");
  }, [ref]);
}

const calm = () => /^(reduced|0)$/.test(document.documentElement.getAttribute("data-motion") ?? "");
const clamp = (v: number) => Math.max(0, Math.min(1, v));

/** `x` and `y`: how far it leans at the edges, in degrees. */
export function useTilt(ref: RefObject<HTMLElement | null>, { x = 10, y = 8 }: { x?: number; y?: number } = {}) {
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    let frame = 0;
    let box: DOMRect | null = null;
    const forget = () => { box = null; };
    const move = (e: PointerEvent) => {
      if (e.pointerType === "touch" || calm()) return;
      box ??= el.getBoundingClientRect();
      const b = box;
      const px = clamp((e.clientX - b.left) / b.width), py = clamp((e.clientY - b.top) / b.height);
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        el.style.setProperty("--rx", `${((0.5 - py) * y).toFixed(2)}deg`);
        el.style.setProperty("--ry", `${((px - 0.5) * x).toFixed(2)}deg`);
        el.style.setProperty("--gx", `${(px * 100).toFixed(1)}%`);
        el.style.setProperty("--gy", `${(py * 100).toFixed(1)}%`);
        el.dataset.lean = "";
      });
    };
    const enter = () => { box = null; window.addEventListener("scroll", forget, { capture: true, passive: true }); };
    const leave = () => {
      box = null;
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", forget, { capture: true });
      for (const p of ["--rx", "--ry", "--gx", "--gy"]) el.style.removeProperty(p);
      delete el.dataset.lean;
    };
    el.addEventListener("pointerenter", enter);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    return () => {
      leave();
      el.removeEventListener("pointerenter", enter);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
    };
  }, [ref, x, y]);
}
