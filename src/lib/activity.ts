// What the app is waiting on right now, for the kit's Waiting: after ten seconds it says what could be holding it.
import { useEffect, useState, useSyncExternalStore } from "react";

export const STUCK_MS = 10_000;
export interface Running { what: string; hold: string }
let running: Running[] = [];
const subs = new Set<() => void>();

/** Note a background job while `job` runs. */
export async function track<T>(what: string, hold: string, job: () => Promise<T>): Promise<T> {
  const r = { what, hold };
  running = [...running, r]; subs.forEach((f) => f());
  try { return await job(); } finally { running = running.filter((x) => x !== r); subs.forEach((f) => f()); }
}
export function useActivity(): Running[] {
  return useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f); }; }, () => running);
}
export function seconds(s: number): string { return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; }
/** Whole seconds since `since`, ticking once a second while the wait shows. */
export function useElapsed(since: number): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => { const id = window.setInterval(() => setNow(Date.now()), 1000); return () => window.clearInterval(id); }, []);
  return Math.max(0, Math.floor((now - since) / 1000));
}
