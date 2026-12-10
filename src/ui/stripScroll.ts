// A sideways strip with its scrollbar hidden: the wheel scrolls it and the mouse can drag it (touch pans by itself).
import { useEffect, type RefObject } from "react";

export function useStripScroll(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    // the wheel moves the strip until it reaches its end, then the page carries on scrolling
    const wheel = (e: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      const end = el.scrollWidth - el.clientWidth - 1;
      if ((e.deltaY > 0 && el.scrollLeft >= end) || (e.deltaY < 0 && el.scrollLeft <= 0)) return;
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    };
    let id = -1, startX = 0, startLeft = 0, dragged = false;
    const down = (e: PointerEvent) => {
      if (e.pointerType !== "mouse" || e.button !== 0) return;
      id = e.pointerId; startX = e.clientX; startLeft = el.scrollLeft; dragged = false;
    };
    const move = (e: PointerEvent) => {
      if (e.pointerId !== id) return;
      const dx = e.clientX - startX;
      if (!dragged && Math.abs(dx) < 5) return;
      if (!dragged) { dragged = true; el.setPointerCapture(id); }
      el.scrollLeft = startLeft - dx;
    };
    const up = (e: PointerEvent) => { if (e.pointerId === id) id = -1; };
    // a drag ends in a click on whatever is under the pointer: that one doesn't count
    const click = (e: MouseEvent) => { if (dragged) { e.preventDefault(); e.stopPropagation(); dragged = false; } };
    el.addEventListener("wheel", wheel, { passive: false });
    el.addEventListener("pointerdown", down);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
    el.addEventListener("click", click, true);
    return () => {
      el.removeEventListener("wheel", wheel);
      el.removeEventListener("pointerdown", down);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.removeEventListener("click", click, true);
    };
  }, [ref]);
}
