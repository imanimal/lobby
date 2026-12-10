// Right-click menus, everywhere. A component passes its items with `onContextMenu={menuHandler(() => items)}`; a thing
// that appears on many screens (a mod, a character, a creator, a profile, a game) gets its items from one builder
// registered by the area that owns it (`registerMenu`), so the same thing has the same menu wherever it shows.
// Anything without its own menu still gets a useful one from the shell (App.tsx: copy and paste in fields, back,
// search, undo). Shift+F10, the Menu key and the controller's right stick press open the focused thing's menu.
// Owner: skeleton.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent as ReactMouseEvent, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "./Icon";
import { LazyImg } from "./LazyImg";

export interface MenuItem {
  label: string;
  icon?: IconName;
  /** A key that does the same, shown on the right ("Ctrl+Z", "Del"). */
  keys?: string;
  /** A hover tip. */
  title?: string;
  danger?: boolean;
  disabled?: boolean;
  /** A check mark: true on, false off (room kept), undefined none. */
  checked?: boolean;
  onClick?: () => void;
  /** A submenu. */
  items?: MenuEntry[];
  /** Picture at the start instead of an icon (a portrait, an avatar). */
  img?: string | null;
}
/** "-" draws a line; `{ header }` a small title; falsy entries are skipped (so `cond && item` works). */
export type MenuEntry = MenuItem | "-" | { header: string } | null | false | undefined;

// ── shared builders for things that show on many screens ──

export interface MenuSubjects {
  /** A game card. */
  game: { id: string };
}
type Builder<K extends keyof MenuSubjects> = (d: MenuSubjects[K]) => MenuEntry[];
const builders: { [K in keyof MenuSubjects]?: Builder<K> } = {};

/** Register the menu builder for a kind of thing (each area for its own). */
export function registerMenu<K extends keyof MenuSubjects>(kind: K, build: Builder<K>) { (builders as Record<string, unknown>)[kind] = build; }
/** The registered items for a thing (empty when nothing is registered). */
export function menuFor<K extends keyof MenuSubjects>(kind: K, d: MenuSubjects[K]): MenuEntry[] {
  const b = builders[kind] as Builder<K> | undefined;
  return b ? b(d) : [];
}

// ── opening ──

interface Open { x: number; y: number; items: MenuEntry[]; key: number; from: Element | null; onClose?: () => void }
let open: Open | null = null;
let seq = 0;
const subs = new Set<() => void>();
const emit = () => subs.forEach((f) => f());

const visible = (items: MenuEntry[]) => items.some((i) => i && i !== "-" && !("header" in i));

// A left press on the button that opened the menu closes it. The click that ends that press would open it again,
// so that button opens nothing until the press is over: a second click on a menu button closes its menu.
let shut: Element | null = null;
const unshut = () => { shut = null; };
function holdShut(el: Element) {
  shut = el;
  // the click comes right after mouseup, in the same task
  window.addEventListener("mouseup", () => window.setTimeout(unshut), { capture: true, once: true });
  window.addEventListener("keydown", unshut, { capture: true, once: true });
}

/** Show a menu at a point, or by an element (keyboard). Nothing shows when every entry is empty. `onClose` runs
 *  when it closes, picked or not (before the picked item's own onClick). */
export function openMenu(at: { x: number; y: number } | Element, items: MenuEntry[], onClose?: () => void) {
  if (!visible(items)) return;
  const from = at instanceof Element ? at : document.activeElement;
  if (from && from === shut) { shut = null; return; }
  open?.onClose?.();
  let x: number, y: number;
  if (at instanceof Element) { const r = at.getBoundingClientRect(); x = r.left + Math.min(24, r.width / 2); y = r.top + Math.min(r.height, 28); }
  else { x = at.x; y = at.y; }
  open = { x, y, items, key: ++seq, from, onClose };
  emit();
}
export function closeMenu() {
  if (!open) return;
  const { from: f, onClose } = open;
  open = null;
  emit();
  if (f instanceof HTMLElement && f.isConnected) f.focus({ preventScroll: true });
  onClose?.();
}
export const menuIsOpen = () => !!open;

/** onContextMenu handler that opens these items. Stops the event so the shell's default menu stays away. */
export function menuHandler(build: () => MenuEntry[]) {
  return (e: ReactMouseEvent) => {
    const items = build();
    if (!visible(items)) return;
    e.preventDefault();
    e.stopPropagation();
    openMenu(e.nativeEvent instanceof MouseEvent && (e.clientX || e.clientY) ? { x: e.clientX, y: e.clientY } : (e.currentTarget as Element), items);
  };
}

/** Open the focused element's menu (Shift+F10, the Menu key, the controller). */
export function menuForFocus() {
  const el = document.activeElement as HTMLElement | null;
  const target = el && el !== document.body ? el : document.querySelector(".app .view") as HTMLElement | null;
  if (!target) return;
  const r = target.getBoundingClientRect();
  target.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + Math.min(24, r.width / 2), clientY: r.top + Math.min(r.height, 28), button: 2 }));
}

// ── the menu ──

const menuHost = () => document.querySelector(".app") ?? document.body;

export function ContextMenuHost() {
  const cur = useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f); }; }, () => open);
  if (!cur) return null;
  return createPortal(<Panel key={cur.key} items={cur.items} x={cur.x} y={cur.y} depth={0} onClose={closeMenu} />, menuHost());
}

// Each submenu is drawn beside its menu in the host, not inside it: a menu that scrolls (a long one near the bottom of
// the window) would clip a submenu drawn inside it, and a theme that blurs or moves the menu would place the submenu
// against the menu instead of the window. So a submenu always opens whole and on screen.
function Panel({ items, x, y, depth, onClose, onBack, flipLeft, byKey, panelRef }: { items: MenuEntry[]; x: number; y: number; depth: number; onClose: () => void; onBack?: () => void; flipLeft?: number; /** opened with the keyboard or controller: focus its first item */ byKey?: boolean; panelRef?: RefObject<HTMLDivElement | null> }) {
  const own = useRef<HTMLDivElement>(null);
  const ref = panelRef ?? own;
  const subRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);
  const [sub, setSub] = useState<{ index: number; x: number; y: number; left: number; byKey: boolean } | null>(null);
  const hoverTimer = useRef(0);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const w = el.offsetWidth, h = el.offsetHeight, vw = window.innerWidth, vh = window.innerHeight, pad = 6;
    let left = x, top = y;
    if (left + w > vw - pad) left = flipLeft !== undefined ? Math.max(pad, flipLeft - w) : Math.max(pad, vw - w - pad);
    if (top + h > vh - pad) top = depth ? Math.max(pad, vh - h - pad) : Math.max(pad, y - h);
    setPos({ left, top });
  }, [x, y, depth, flipLeft]);

  useEffect(() => {
    if (depth) return;
    const down = (e: MouseEvent) => {
      const t = e.target as Element | null;
      if (t?.closest?.(".ctx")) return;
      const from = open?.from;
      if (e.button === 0 && from && from !== document.body && from.contains(t)) holdShut(from);
      onClose();
    };
    const away = () => onClose();
    // the page scrolling away from the menu closes it; a long menu scrolling inside itself doesn't
    const scrolled = (e: Event) => { if (!(e.target instanceof Element && e.target.closest(".ctx"))) onClose(); };
    document.addEventListener("mousedown", down, true);
    window.addEventListener("blur", away);
    window.addEventListener("resize", away);
    document.addEventListener("scroll", scrolled, true);
    return () => { document.removeEventListener("mousedown", down, true); window.removeEventListener("blur", away); window.removeEventListener("resize", away); document.removeEventListener("scroll", scrolled, true); };
  }, [depth, onClose]);

  // The menu itself takes focus with nothing picked, so a key shown on an item does it (Enter opens Details, not
  // the first item) and the arrows start the picking. A submenu opened with Right, Enter or A, and a controller, whose
  // A presses what's focused, land on the first item. A submenu the pointer opened leaves the focus where it was, so
  // nothing in it looks picked before the pointer gets there.
  useEffect(() => {
    if (!pos) return;
    const first = ref.current?.querySelector<HTMLElement>(".menu-i:not(:disabled)");
    if ((depth && byKey) || document.documentElement.classList.contains("pad")) first?.focus({ preventScroll: true });
    else if (!depth) ref.current?.focus({ preventScroll: true });
  }, [pos === null]); // eslint-disable-line react-hooks/exhaustive-deps

  // a submenu with nothing in it isn't shown at all (a game with no extra actions has no Manage)
  const list = items.filter((i): i is MenuItem | "-" | { header: string } => !!i && (i === "-" || "header" in i || !i.items || visible(i.items)))
    .filter((i, n, a) => i !== "-" || (n > 0 && n < a.length - 1 && a[n - 1] !== "-"));

  const openSub = (index: number, el: HTMLElement, byKey = false) => {
    const r = el.getBoundingClientRect();
    setSub({ index, x: r.right - 4, y: r.top - 6, left: r.left + 4, byKey });
  };

  const onKey = (e: ReactKeyboardEvent) => {
    const btns = [...(ref.current?.querySelectorAll<HTMLElement>(":scope > .menu > .menu-i:not(:disabled)") ?? [])];
    // keys from an open submenu bubble up through this one: they are the submenu's
    if (e.target !== ref.current && !btns.includes(e.target as HTMLElement)) return;
    const i = btns.indexOf(document.activeElement as HTMLElement);
    const move = (to: number) => { e.preventDefault(); e.stopPropagation(); btns[(to + btns.length) % btns.length]?.focus(); };
    // a key shown on an item does that item. Enter and Space press the picked item once there is one
    const picked = i >= 0 && (e.key === "Enter" || e.key === " ");
    const hit = picked ? undefined : list.find((it): it is MenuItem => !!it && it !== "-" && !("header" in it) && !!it.keys && !it.disabled && !it.items && sameKeys(it.keys, e));
    if (hit) { e.preventDefault(); e.stopPropagation(); closeMenu(); hit.onClick?.(); return; }
    if (e.key === "ArrowDown") move(i + 1);
    else if (e.key === "ArrowUp") move(i < 0 ? btns.length - 1 : i - 1);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(btns.length - 1);
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); (onBack ?? onClose)(); }
    else if (e.key === "ArrowLeft" && onBack) { e.preventDefault(); e.stopPropagation(); onBack(); }
    else if (e.key === "ArrowRight") {
      const el = document.activeElement as HTMLElement | null;
      const idx = Number(el?.dataset.idx ?? -1);
      const it = list[idx];
      if (el && it && it !== "-" && !("header" in it) && it.items) { e.preventDefault(); e.stopPropagation(); openSub(idx, el, true); }
    } else if (e.key.length === 1 && /\S/.test(e.key) && !e.ctrlKey && !e.altKey) {
      // type a letter to jump to the next item starting with it
      const k = e.key.toLowerCase();
      const start = Math.max(0, i + 1);
      const order = [...btns.slice(start), ...btns.slice(0, start)];
      const hit = order.find((b) => (b.textContent ?? "").trim().toLowerCase().startsWith(k));
      if (hit) { e.preventDefault(); hit.focus(); }
    }
  };

  const subItem = sub && list[sub.index];
  return (
    <>
    <div ref={ref} className="popover ctx" role="menu" tabIndex={-1} onKeyDown={onKey} onContextMenu={(e) => { e.preventDefault(); e.stopPropagation(); }}
      onScroll={() => setSub(null)}
      style={{ left: pos?.left ?? -9999, top: pos?.top ?? 0, visibility: pos ? "visible" : "hidden", zIndex: 95 + depth }}>
      <div className="menu">
        {list.map((it, n) => {
          if (it === "-") return <hr key={`-${n}`} />;
          if ("header" in it) return <div key={`h${n}`} className="menu-h">{it.header}</div>;
          const hasSub = !!it.items && visible(it.items);
          const check = it.checked !== undefined ? <span className="menu-c" aria-hidden="true">{it.checked && <Icon name="check" />}</span> : null;
          // the check takes the icon's place; an item with its own icon or picture shows it after the label instead,
          // so every icon stays in one column
          const lead = it.img ? <LazyImg className="menu-img" src={it.img} alt="" /> : it.icon ? <Icon name={it.icon} /> : check ?? <span className="menu-ni" aria-hidden="true" />;
          const trail = (it.img || it.icon) ? check : null;
          return (
            <button key={`${it.label}-${n}`} type="button" role={it.checked !== undefined ? "menuitemcheckbox" : "menuitem"} data-idx={n} className={`menu-i${it.danger ? " danger" : ""}${it.checked !== undefined ? " has-check" : ""}${sub?.index === n ? " on" : ""}`}
              disabled={it.disabled || (!!it.items && !hasSub)} title={it.title} aria-haspopup={hasSub ? "menu" : undefined} aria-checked={it.checked}
              onMouseEnter={(e) => {
                window.clearTimeout(hoverTimer.current);
                const el = e.currentTarget;
                hoverTimer.current = window.setTimeout(() => {
                  if (hasSub && sub?.index === n) return;
                  // the submenu about to close or change may hold the focus: hand it back so this menu's keys and Escape still work
                  if (subRef.current?.contains(document.activeElement)) ref.current?.focus({ preventScroll: true });
                  if (hasSub) openSub(n, el); else setSub(null);
                }, hasSub ? 90 : 160);
              }}
              onMouseLeave={() => window.clearTimeout(hoverTimer.current)}
              onClick={(e) => {
                // Enter, Space or A on it is a click with no mouse press (detail 0)
                if (hasSub) { openSub(n, e.currentTarget, e.detail === 0); return; }
                closeMenu();
                it.onClick?.();
              }}>
              {lead}
              <span className="menu-t">{it.label}</span>
              {trail}
              {it.keys && <kbd className="menu-k">{it.keys}</kbd>}
              {hasSub && <Icon name="chevron" className="menu-sub" />}
            </button>
          );
        })}
      </div>
    </div>
    {sub && subItem && subItem !== "-" && !("header" in subItem) && subItem.items && createPortal(
      <Panel key={`${sub.index}${sub.byKey ? "k" : ""}`} items={subItem.items} x={sub.x} y={sub.y} depth={depth + 1} flipLeft={sub.left} byKey={sub.byKey} onClose={onClose} panelRef={subRef}
        onBack={() => { const i = sub.index; setSub(null); window.setTimeout(() => ref.current?.querySelector<HTMLElement>(`[data-idx="${i}"]`)?.focus(), 0); }} />,
      menuHost(),
    )}
    </>
  );
}

/** A key name as items write it ("Del", "Shift+Space", "Ctrl+K", "F2", "?") and as a key press gives it, the same
 *  way: lower case, modifiers in one order. */
const KEY_NAMES: Record<string, string> = { " ": "space", delete: "del", escape: "esc", arrowup: "up", arrowdown: "down", arrowleft: "left", arrowright: "right" };
function sameKeys(keys: string, e: ReactKeyboardEvent): boolean {
  const parts = keys.toLowerCase().split("+").map((p) => p.trim());
  const key = parts.pop() ?? "";
  const want = [parts.includes("ctrl"), parts.includes("alt"), parts.includes("shift"), KEY_NAMES[key] ?? key].join("+");
  const k = e.key.toLowerCase();
  // "?" already needs Shift: a symbol's Shift is part of the symbol
  const symbol = e.key.length === 1 && !/[\p{L}\p{N} ]/u.test(e.key);
  return want === [e.ctrlKey || e.metaKey, e.altKey, e.shiftKey && !symbol, KEY_NAMES[k] ?? k].join("+");
}

/** A small wrapper that gives its child area a menu (for places that aren't a single element). */
export function WithMenu({ items, children, className }: { items: () => MenuEntry[]; children: ReactNode; className?: string }) {
  return <div className={className} onContextMenu={menuHandler(items)}>{children}</div>;
}
