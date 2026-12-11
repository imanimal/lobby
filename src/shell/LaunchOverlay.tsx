// While Lobby starts a game: its banner fills the window, the logo settles in, and a line says what's happening and
// who is doing it (signing Steam in to another account takes a few seconds, an update first can take minutes). It
// stays until the game's own window is on screen, so the library never flashes back in between: once the game's
// program is up the art settles toward dark, and when its window shows the rest goes black, leaving the logo, while
// nogames minimises behind the game. A click hides it; the Play button still says what's happening.
import { useEffect, useState } from "react";
import { displayName } from "../lib/api";
import { gameById, launching, steamGuard, stopSwitch, updater, useGame } from "../lib/store";
import { fraction } from "../lib/status";
import { openGame } from "../ui/transition";
import { GameArt } from "../ui/GameArt";
import { stepText } from "../ui/PlayButton";
import { menuHandler } from "../ui/ContextMenu";
import { toast } from "../ui/toast";

/** A start that never reports back lets go after this long, and says so. An update first has no limit: its own
 *  progress shows. */
const GIVE_UP_MS = 90_000;

export function LaunchOverlay() {
  const l = launching.use();
  // Steam Guard's box sits under this, so this steps aside while it asks
  const guard = steamGuard.use();
  const [shown, setShown] = useState(l);
  const [leaving, setLeaving] = useState(false);
  // the launch the user clicked away: it keeps going, only the overlay goes
  const [hidden, setHidden] = useState<string | null>(null);
  useEffect(() => {
    if (l) { setShown(l); setLeaving(false); return; }
    if (!shown) return;
    // handed off: the window is minimised behind the game by now, so there is nothing left to fade
    if (shown.step === "shown") { setShown(null); return; }
    setLeaving(true);
    const t = window.setTimeout(() => { setShown(null); setLeaving(false); }, 420);
    return () => window.clearTimeout(t);
  }, [l]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (l?.id !== hidden) setHidden(null); }, [l?.id]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!l || l.step === "update") return;
    const t = window.setTimeout(() => {
      launching.set(null);
      // its program is running: only its window is late, and that isn't a failed start
      if (l.step === "running" || l.step === "shown") return;
      const g = gameById(l.id);
      if (g) toast(`${displayName(g)} hasn't started after a minute and a half, so nogames stopped waiting. ${l.step === "steam" || l.step === "switch" ? "Steam" : updater(g)} may still bring it up. If nothing shows, press Play again.`, true);
    }, GIVE_UP_MS);
    return () => window.clearTimeout(t);
  }, [l]);
  const g = useGame(shown?.id);
  if (!shown || !g || guard || hidden === shown.id) return null;
  const pct = shown.step === "update" && g.status ? fraction(g.status) : null;
  const hide = () => setHidden(shown.id);
  return (
    <div className={`launch${leaving ? " out" : ""}${shown.step === "running" ? " settle" : ""}${shown.step === "shown" ? " handoff" : ""}`} role="status" aria-live="polite" onClick={hide} title="Click to hide this. The game keeps starting"
      onContextMenu={menuHandler(() => [
        shown.step === "switch" && { label: "Stop signing in", icon: "x", onClick: () => { stopSwitch(); launching.set(null); toast("Stopped. Steam stays signed in as it was, and the game doesn't start.", "info"); } },
        { label: "Hide this", icon: "hide", title: "The game keeps starting. The Play button still says how it's going", onClick: hide },
        { label: "Open its page", icon: "info", onClick: () => { hide(); openGame(g); } },
      ])}>
      <div className="launch-art" aria-hidden="true"><GameArt g={g} kind="hero" /></div>
      <div className="launch-dim" aria-hidden="true" />
      <div className="launch-in">
        <div className="launch-logo"><GameArt g={g} kind="logo" /></div>
        <div className="launch-step"><span className="spin" aria-hidden="true" />{stepText(shown, g, true)}</div>
        <div className="launch-bar" aria-hidden="true"><span style={pct !== null ? { animation: "none", width: `${pct * 100}%` } : undefined} /></div>
      </div>
    </div>
  );
}
