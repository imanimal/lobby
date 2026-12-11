// Play, with the other ways to start beside it (mods, other programs, another Steam account). When Play starts it
// another way than the usual one (gachamod, XXMI, Grimoire), a tag in the button says which.
//
// It's the control that matters most, so it answers every touch: it sinks under the press, springs back as it fires,
// and throws a burst of dots in the theme's signal colour from where it was pressed (none with motion off). The game
// starts on the click itself; nothing waits for the show. While nogames starts it, the button says what it's doing
// with a moving strip; while the game runs it reads Playing with the time so far.
import { useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { displayName, type Game } from "../lib/api";
import { act, go, install, launching, play, useRunning } from "../lib/store";
import { playButtonMenu, playMenu } from "../screens/menus";
import { defaultWay } from "../lib/games";
import { menuHandler, openMenu } from "./ContextMenu";
import { Button, IconButton } from "./kit";
import { burst, spring } from "./fx";

export function stepText(step: string | undefined, account?: string) {
  if (step === "switch") return account ? `Signing in as ${account}` : "Switching Steam account";
  if (step === "steam") return "Starting through Steam";
  if (step === "epic") return "Signing in to Epic";
  if (step === "update") return "Updating first, then it starts";
  return "Starting";
}

/** The press went through: the button springs back and the dots fly from where it was pressed (its icon, from the
 *  keyboard). */
export function fired(e: ReactMouseEvent<HTMLElement>, o: { n?: number; reach?: number; ring?: boolean; tone?: "play" | "soft" } = {}) {
  const b = e.currentTarget;
  spring(b);
  const at = e.detail && (e.clientX || e.clientY) ? { x: e.clientX, y: e.clientY } : (b.querySelector(".i") ?? b);
  burst(at, { n: o.n, reach: o.reach, tone: o.tone, ring: o.ring === false ? null : b });
}

/** How long the game has run: m:ss, then h:mm:ss. It ticks on the second. */
function Elapsed({ since }: { since: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    let t = 0;
    const tick = () => { setNow(Date.now()); t = window.setTimeout(tick, 1000 - ((Date.now() - since * 1000) % 1000) + 5); };
    t = window.setTimeout(tick, 1000 - ((Date.now() - since * 1000) % 1000) + 5);
    return () => window.clearTimeout(t);
  }, [since]);
  const s = Math.max(0, Math.floor(now / 1000 - since));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = String(s % 60).padStart(2, "0");
  return <span className="play-time">{h ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`}</span>;
}

export function PlayButton({ g, big, label, autoFocus }: { g: Game; big?: boolean; label?: string; autoFocus?: boolean }) {
  const more = useRef<HTMLSpanElement>(null);
  const live = useRunning().find((r) => r.id === g.id);
  const run = !!live;
  const l = launching.use();
  const starting = l?.id === g.id;
  const ways = playMenu(g).filter(Boolean);
  const way = defaultWay(g);
  const status = g.status?.state;
  if (!g.installed) {
    const busy = status === "downloading" || status === "installing" || status === "queued";
    const can = g.actions.includes("install");
    const how = g.source === "epic" ? "Install through legendary, with no Epic launcher" : "Install through Steam (it signs in to an account that owns it first)";
    return (
      <div className={`play${big ? " play-big" : ""}${busy ? " installing" : ""}`} onContextMenu={menuHandler(() => playButtonMenu(g))}>
        <Button className="play-btn" variant={can ? "primary" : "secondary"} size="lg" icon={busy ? "downloads" : "install"}
          disabled={!can && !g.launcher}
          title={busy ? (g.source === "epic" ? "Installing. Downloads shows how far it is" : "Installing. Open the launcher to see it") : status === "paused" ? "Picks the paused download up where it stopped" : can ? how : `Install it in ${g.launcher ?? "its launcher"}`}
          onClick={(e) => {
            if (busy && g.source === "epic") return go({ view: "downloads" });
            if (can) install(g);
            else void act(g, "launcher");
            if (can && !busy) fired(e, { tone: "soft", n: 12 });
          }}>
          {busy ? "Installing" : g.status?.state === "paused" ? "Resume" : "Install"}
        </Button>
      </div>
    );
  }
  return (
    <div className={`play${big ? " play-big" : ""}${run ? " running" : ""}${starting ? " starting" : ""}`} onContextMenu={menuHandler(() => playButtonMenu(g))}>
      <Button className="play-btn" variant="primary" size="lg" icon={run ? "zap" : "play"} busy={starting} autoFocus={autoFocus}
        title={run ? `${displayName(g)} is running` : starting ? stepText(l?.step, l?.account) : `Play ${displayName(g)}${way.id ? `: ${way.label}` : ""}`}
        onClick={(e) => {
          void play(g);
          if (!run) fired(e, { n: big ? 22 : 16, reach: big ? 84 : 64 });
        }}>
        {starting ? stepText(l?.step, l?.account) : run ? <>Playing <Elapsed since={live.since} /></> : label ?? "Play"}
        {!run && !starting && way.tag && <span className="play-via">{way.tag}</span>}
        {starting && <span className="play-sweep" aria-hidden="true" />}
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
