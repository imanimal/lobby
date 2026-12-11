// Your own pictures without a dialog: drop one on a card (a file, or a picture dragged out of a browser) to make it
// the cover, or on a game page's banner or logo to change those. With the pointer on any of them, Ctrl+V does the
// same with a copied picture or its address. Undo goes back to the art Lobby found.
import { useEffect, useRef, useState, type DragEvent, type PointerEvent as ReactPointerEvent } from "react";
import { api, displayName, type Game } from "../lib/api";
import { fail, gameById } from "../lib/store";
import { toast } from "./toast";

export type ArtKind = "cover" | "hero" | "logo" | "icon";
const WORD: Record<ArtKind, string> = { cover: "cover", hero: "banner", logo: "logo", icon: "icon" };

/** The picture the pointer is on, for Ctrl+V. */
let under: { id: string; kind: ArtKind } | null = null;

export async function setArtFrom(g: Game, kind: ArtKind, from: string) {
  const lobbys = !g.user.art[kind];
  try {
    await api.setArt(g.id, kind, from);
    toast(`New ${WORD[kind]} for ${displayName(g)}.`, "info", lobbys ? { label: "Undo", run: () => api.resetArt(g.id, kind) } : undefined);
  } catch (e) {
    fail(`nogames couldn't use that picture as ${displayName(g)}'s ${WORD[kind]}.`, e, "Try a PNG, JPG, or WebP file.");
  }
}

const readFile = (f: File) => new Promise<string>((ok, bad) => {
  const r = new FileReader();
  r.onload = () => ok(String(r.result));
  r.onerror = () => bad(r.error);
  r.readAsDataURL(f);
});

const usable = (s: string | undefined | null) => {
  const t = s?.trim();
  return t && /^(https?:\/\/|data:image\/)/i.test(t) ? t : null;
};

/** The picture in a drop or a paste: a file first, then a picture's address (dragging out of a browser gives that). */
async function pictureIn(dt: DataTransfer): Promise<string | null> {
  const file = [...dt.files].find((f) => f.type.startsWith("image/"))
    ?? [...dt.items].find((i) => i.kind === "file" && i.type.startsWith("image/"))?.getAsFile();
  if (file) return readFile(file);
  const html = dt.getData("text/html");
  const src = html && /<img[^>]+src=["']([^"']+)["']/i.exec(html)?.[1];
  const list = dt.getData("text/uri-list").split(/\r?\n/).find((l) => l && !l.startsWith("#"));
  return usable(src) ?? usable(list) ?? usable(dt.getData("text/plain"));
}

const carriesPicture = (dt: DataTransfer | null) => !!dt && [...dt.types].some((t) => t === "Files" || t === "text/uri-list" || t === "text/html");

/** Props that make an element take dropped and pasted pictures for one of a game's pictures. `over` is true while a
 *  picture is held over it. */
export function useArtDrop(g: Game, kind: ArtKind) {
  const [over, setOver] = useState(false);
  const depth = useRef(0);
  useEffect(() => () => { if (under?.id === g.id && under.kind === kind) under = null; }, [g.id, kind]);
  return {
    over,
    props: {
      onPointerEnter: () => { under = { id: g.id, kind }; },
      onPointerLeave: (e: ReactPointerEvent) => { if (under?.id === g.id && under.kind === kind && !(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) under = null; },
      onDragEnter: (e: DragEvent) => { if (!carriesPicture(e.dataTransfer)) return; e.preventDefault(); depth.current++; setOver(true); },
      onDragOver: (e: DragEvent) => { if (!carriesPicture(e.dataTransfer)) return; e.preventDefault(); e.stopPropagation(); e.dataTransfer.dropEffect = "copy"; },
      onDragLeave: () => { if (--depth.current <= 0) { depth.current = 0; setOver(false); } },
      onDrop: (e: DragEvent) => {
        e.preventDefault(); e.stopPropagation();
        depth.current = 0; setOver(false);
        document.documentElement.removeAttribute("data-dragging");
        void pictureIn(e.dataTransfer).then((from) => {
          if (from) void setArtFrom(g, kind, from);
          else toast("That isn't a picture. Drop an image file, or a picture from a web page.", true);
        });
      },
    },
  };
}

/** Window-wide: a picture held over the window marks every place that takes one, a drop anywhere else does nothing
 *  (the web view would open the file in place of Lobby), and Ctrl+V gives a copied picture to the one under the
 *  pointer. */
export function listenForPictures(): () => void {
  const r = document.documentElement;
  let depth = 0;
  const enter = (e: globalThis.DragEvent) => { if (carriesPicture(e.dataTransfer)) { depth++; r.setAttribute("data-dragging", ""); } };
  const leave = () => { if (--depth <= 0) { depth = 0; r.removeAttribute("data-dragging"); } };
  // anywhere that doesn't take a picture says so, and a drop there does nothing
  const stop = (e: globalThis.DragEvent) => {
    e.preventDefault();
    if (e.type === "dragover" && e.dataTransfer) e.dataTransfer.dropEffect = "none";
    else { depth = 0; r.removeAttribute("data-dragging"); }
  };
  const paste = (e: ClipboardEvent) => {
    const t = e.target as HTMLElement | null;
    if (!under || !e.clipboardData || (t && (t.isContentEditable || /^(INPUT|TEXTAREA)$/.test(t.tagName)))) return;
    const g = gameById(under.id);
    if (!g) return;
    const kind = under.kind;
    const dt = e.clipboardData;
    const has = [...dt.items].some((i) => i.type.startsWith("image/")) || !!usable(dt.getData("text/plain"));
    if (!has) return;
    e.preventDefault();
    void pictureIn(dt).then((from) => { if (from) void setArtFrom(g, kind, from); });
  };
  window.addEventListener("dragenter", enter);
  window.addEventListener("dragleave", leave);
  window.addEventListener("dragover", stop);
  window.addEventListener("drop", stop);
  window.addEventListener("paste", paste);
  return () => {
    window.removeEventListener("dragenter", enter);
    window.removeEventListener("dragleave", leave);
    window.removeEventListener("dragover", stop);
    window.removeEventListener("drop", stop);
    window.removeEventListener("paste", paste);
  };
}
