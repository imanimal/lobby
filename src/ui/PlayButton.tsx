// Play, with the other ways to start beside it (mods, other programs, another Steam account). While the game runs
// it says so; while Lobby starts it, it says what it's doing.
import { useRef } from "react";
import { displayName, type Game } from "../lib/api";
import { act, launching, play, useRunning } from "../lib/store";
import { playMenu } from "../screens/menus";
import { openMenu } from "./ContextMenu";
import { Button, IconButton } from "./kit";

export function stepText(step: string | undefined, account?: string) {
  if (step === "switch") return account ? `Signing in as ${account}` : "Switching Steam account";
  if (step === "steam") return "Starting through Steam";
  return "Starting";
}

export function PlayButton({ g, big, label }: { g: Game; big?: boolean; label?: string }) {
  const more = useRef<HTMLSpanElement>(null);
  const run = useRunning().some((r) => r.id === g.id);
  const l = launching.use();
  const starting = l?.id === g.id;
  const ways = playMenu(g).filter(Boolean);
  const status = g.status?.state;
  if (!g.installed) {
    const busy = status === "downloading" || status === "installing" || status === "queued";
    return (
      <div className={`play${big ? " play-big" : ""}`}>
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
    <div className={`play${big ? " play-big" : ""}${run ? " running" : ""}${starting ? " starting" : ""}`}>
      <Button className="play-btn" variant="primary" size="lg" icon={run ? "zap" : "play"} busy={starting}
        title={run ? `${displayName(g)} is running` : starting ? stepText(l?.step, l?.account) : `Play ${displayName(g)}`}
        onClick={() => void play(g)}>
        {starting ? stepText(l?.step, l?.account) : run ? "Playing" : label ?? "Play"}
      </Button>
      {ways.length > 0 && (
        <span ref={more} className="play-more-w">
          <IconButton className="play-more" icon="caretDown" variant="primary" size="lg" label="More ways to start"
            onClick={() => { const r = more.current!.getBoundingClientRect(); openMenu({ x: r.left, y: r.bottom + 4 }, ways); }} />
        </span>
      )}
    </div>
  );
}
