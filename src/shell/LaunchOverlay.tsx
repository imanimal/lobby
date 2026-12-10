// While Lobby starts a game: its banner fills the window, the logo settles in, and a line says what's happening
// (signing Steam in to another account takes a few seconds). It goes once the launcher has the game.
import { useEffect, useState } from "react";
import { displayName } from "../lib/api";
import { gameById, launching, steamGuard, stopSwitch } from "../lib/store";
import { openGame } from "../ui/transition";
import { GameArt } from "../ui/GameArt";
import { stepText } from "../ui/PlayButton";
import { menuHandler } from "../ui/ContextMenu";

export function LaunchOverlay() {
  const l = launching.use();
  // Steam Guard's box sits under this, so this steps aside while it asks
  const guard = steamGuard.use();
  const [shown, setShown] = useState(l);
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    if (l) { setShown(l); setLeaving(false); return; }
    if (!shown) return;
    setLeaving(true);
    const t = window.setTimeout(() => { setShown(null); setLeaving(false); }, 420);
    return () => window.clearTimeout(t);
  }, [l]); // eslint-disable-line react-hooks/exhaustive-deps
  // a launch that never reports back (the launcher hung) lets go after a while
  useEffect(() => {
    if (!l) return;
    const t = window.setTimeout(() => launching.set(null), 90_000);
    return () => window.clearTimeout(t);
  }, [l]);
  const g = shown ? gameById(shown.id) : null;
  if (!shown || !g || guard) return null;
  return (
    <div className={`launch${leaving ? " out" : ""}`} role="status" aria-live="polite" onClick={() => launching.set(null)}
      onContextMenu={menuHandler(() => [
        shown.step === "switch" && { label: "Stop signing in", icon: "x", onClick: () => { stopSwitch(); launching.set(null); } },
        { label: "Hide this", icon: "hide", onClick: () => launching.set(null) },
        { label: "Open its page", icon: "info", onClick: () => { launching.set(null); openGame(g); } },
      ])}>
      <div className="launch-art" aria-hidden="true"><GameArt g={g} kind="hero" /></div>
      <div className="launch-in">
        <div className="launch-logo"><GameArt g={g} kind="logo" /></div>
        <div className="launch-step"><span className="spin" aria-hidden="true" />{stepText(shown.step, shown.account)} {displayName(g)}</div>
        <div className="launch-bar" aria-hidden="true"><span /></div>
      </div>
    </div>
  );
}
