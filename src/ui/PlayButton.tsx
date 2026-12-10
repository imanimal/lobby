// Play, with the other ways to start beside it (mods, other programs, another Steam account). When Play starts it
// another way than the usual one (gachamod, XXMI, Grimoire), a tag in the button says which. While the game runs it
// says so; while nogames starts it, it says what it's doing.
import { useRef } from "react";
import { displayName, type Game } from "../lib/api";
import { act, launching, play, useRunning } from "../lib/store";
import { playButtonMenu, playMenu } from "../screens/menus";
import { defaultWay } from "../lib/games";
import { menuHandler, openMenu } from "./ContextMenu";
import { Button, IconButton } from "./kit";

export function stepText(step: string | undefined, account?: string) {
  if (step === "switch") return account ? `Signing in as ${account}` : "Switching Steam account";
  if (step === "steam") return "Starting through Steam";
  if (step === "epic") return "Signing in to Epic";
  return "Starting";
}

export function PlayButton({ g, big, label, autoFocus }: { g: Game; big?: boolean; label?: string; autoFocus?: boolean }) {
  const more = useRef<HTMLSpanElement>(null);
  const run = useRunning().some((r) => r.id === g.id);
  const l = launching.use();
  const starting = l?.id === g.id;
  const ways = playMenu(g).filter(Boolean);
  const way = defaultWay(g);
  const status = g.status?.state;
  if (!g.installed) {
    const busy = status === "downloading" || status === "installing" || status === "queued";
    return (
      <div className={`play${big ? " play-big" : ""}`} onContextMenu={menuHandler(() => playButtonMenu(g))}>
        <Button className="play-btn" variant={g.actions.includes("install") ? "primary" : "secondary"} size="lg" icon={busy ? "downloads" : "install"}
          disabled={!g.actions.includes("install") && !g.launcher}
          title={busy ? "Installing. Open the launcher to see it" : g.actions.includes("install") ? "Install through Steam (it signs in to an account that owns it first)" : `Install it in ${g.launcher ?? "its launcher"}`}
          onClick={() => void act(g, g.actions.includes("install") ? "install" : "launcher")}>
          {busy ? "Installing" : "Install"}
        </Button>
      </div>
    );
  }
  return (
    <div className={`play${big ? " play-big" : ""}${run ? " running" : ""}${starting ? " starting" : ""}`} onContextMenu={menuHandler(() => playButtonMenu(g))}>
      <Button className="play-btn" variant="primary" size="lg" icon={run ? "zap" : "play"} busy={starting} autoFocus={autoFocus}
        title={run ? `${displayName(g)} is running` : starting ? stepText(l?.step, l?.account) : `Play ${displayName(g)}${way.id ? `: ${way.label}` : ""}`}
        onClick={() => void play(g)}>
        {starting ? stepText(l?.step, l?.account) : run ? "Playing" : label ?? "Play"}
        {!run && !starting && way.tag && <span className="play-via">{way.tag}</span>}
      </Button>
      {ways.length > 0 && (
        <span ref={more} className="play-more-w">
          <IconButton className="play-more" icon="caretDown" variant="primary" size="lg" label="Start options"
            onClick={() => { const r = more.current!.getBoundingClientRect(); openMenu({ x: r.left, y: r.bottom + 4 }, ways); }} />
        </span>
      )}
    </div>
  );
}
