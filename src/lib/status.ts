// What a game's download or update state says, in the same words on its card, its row in Downloads, its page, and
// the Play button. The backend's `note` wins when there is one; otherwise a sentence names who is doing the work.
import { displayName, type EpicAccount, type Game, type Status } from "./api";
import { epicManages, updater } from "./store";
import { formatBytes } from "../ui/kit";

/** How far it is: "6.2 GB of 14.8 GB, 41%", "41%", or "" when nobody said. */
export function amountText(st: Status): string {
  const pct = st.total ? (st.done ?? 0) / st.total : st.part ?? null;
  if (pct === null) return "";
  const p = `${Math.floor(Math.max(0, Math.min(1, pct)) * 100)}%`;
  return st.total ? `${formatBytes(st.done ?? 0)} of ${formatBytes(st.total)}, ${p}` : p;
}

/** 0..1, or null when nobody said how far it is. */
export const fraction = (st: Status) => (st.total ? Math.min(1, (st.done ?? 0) / st.total) : st.part ?? null);

/** A full sentence about the state, without the numbers (`amountText` has those). */
export function statusText(g: Game, e?: EpicAccount | null): string {
  const st = g.status;
  if (!st) return "";
  if (st.note?.trim()) return st.note.trim();
  const who = updater(g, e ?? undefined);
  switch (st.state) {
    case "downloading": return `${who} is downloading it.`;
    case "installing": return `${who} is installing it.`;
    case "verifying": return `${who} is checking its files.`;
    case "uninstalling": return `${who} is removing it.`;
    case "queued": return `${who} starts it after the download in front of it.`;
    case "paused": return `The download is paused in ${who}. Resume it there.`;
    case "broken": return g.actions.includes("verify") ? "Its files are missing or damaged. Verify the files to fix them." : `Its files are missing or damaged. Repair it in ${who}.`;
    case "update":
      if (g.source === "steam") return "An update is ready. Update now restarts Steam in the tray, with no window, and Steam updates it.";
      if (epicManages(g, e ?? undefined)) return "An update is ready. legendary downloads it in the background, with no Epic launcher.";
      if (g.actions.includes("update")) return `An update is ready. nogames asks ${who} to download it, with no window.`;
      return `An update is ready. Only ${who} can run it, so Update opens ${who}.`;
    default: return `${who} says it's ${st.state}.`;
  }
}

/** A few words for a card, where a sentence doesn't fit. Still says who, or how far. */
export function shortStatus(g: Game, e?: EpicAccount | null): string | null {
  const st = g.status;
  if (!st) return null;
  const who = updater(g, e ?? undefined);
  const pct = fraction(st);
  const p = pct === null ? "" : ` ${Math.floor(pct * 100)}%`;
  switch (st.state) {
    case "downloading": return `Downloading${p}`;
    case "installing": return `Installing${p}`;
    case "verifying": return `Checking files${p}`;
    case "uninstalling": return "Uninstalling";
    case "queued": return `Next in ${who}`;
    case "paused": return `Paused in ${who}`;
    case "update": return "Update ready";
    case "broken": return "Needs repair";
    default: return null;
  }
}

/** While an update nogames asked for hasn't moved yet. */
export function pendingText(g: Game, e?: EpicAccount | null): string {
  if (g.source === "steam") return "Steam is restarting in the tray to update it. That takes a few seconds.";
  if (epicManages(g, e ?? undefined)) return "Handing it to legendary, which asks Epic for the update.";
  if (g.actions.includes("update")) return `Asking ${updater(g, e ?? undefined)} to update it.`;
  return `Opening ${g.launcher ?? "its launcher"}, where the update runs.`;
}

/** The status as one line for a tooltip: "Cyberpunk 2077: Steam is downloading it. 6.2 GB of 14.8 GB, 41%". */
export function statusTitle(g: Game, e?: EpicAccount | null): string {
  if (!g.status) return "";
  const n = amountText(g.status);
  return `${displayName(g)}: ${statusText(g, e)}${n ? ` ${n}.` : ""}`;
}
