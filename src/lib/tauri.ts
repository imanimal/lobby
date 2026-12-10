// Tauri bridge: whether the page runs in the app, calls with error capture, and window actions.
import { invoke } from "@tauri-apps/api/core";
import type { ApiError } from "./api/types";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Done = { ok: true } | { ok: false; error: ApiError };
const doneSubs = new Set<(d: Done) => void>();
/** Every backend call's outcome (the toasts show failed ones nobody caught). */
export function onCallDone(f: (d: Done) => void): () => void { doneSubs.add(f); return () => { doneSubs.delete(f); }; }

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri && import.meta.env.DEV) return (await import("./demo")).demoCall(cmd, args) as Promise<T>;
  try {
    const r = await invoke<T>(cmd, args);
    return r;
  } catch (e) {
    const error: ApiError = typeof e === "string" ? { brief: e } : (e as ApiError)?.brief ? (e as ApiError) : { brief: String(e) };
    throw error;
  }
}

/** Minimise, maximise or close the window this page is in. */
export async function windowAction(a: "minimize" | "toggleMaximize" | "close") {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const w = getCurrentWindow();
  if (a === "minimize") await w.minimize();
  else if (a === "toggleMaximize") await w.toggleMaximize();
  else await w.close();
}
