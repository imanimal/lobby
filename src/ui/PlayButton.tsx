// Play, with the other ways to start beside it (mods, other programs, another Steam account). When Play starts it
// another way than the usual one (gachamod, XXMI, Grimoire), a tag in the button says which.
//
// It's the control that matters most, so it answers every touch: it sinks under the press, springs back as it fires,
// and throws a burst of dots in the theme's signal colour from where it was pressed (none with motion off). The game
// starts on the click itself; nothing waits for the show. While nogames starts it, the button says what it's doing
// with a moving strip; while the game runs it reads Playing with the time so far.
import { useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from "react";
import { displayName, type Game, type Launching } from "../lib/api";
import { act, go, install, launching, play, stopGame, updater, useActing, useRunning } from "../lib/store";
import { amountText, statusTitle, statusText } from "../lib/status";
import { playButtonMenu } from "../screens/menus";
import { defaultWay } from "../lib/games";
import { menuHandler, openMenu } from "./ContextMenu";
import { Button, IconButton } from "./kit";
import { burst, spring } from "./fx";

/** What starting a game is doing now (the backend's "launching" steps). `long` is a sentence that names the game and
 *  who is at work, for the overlay and the button's tooltip; the short one fits on the button. */
export function stepText(l: Pick<Launching, "step" | "account"> | null | undefined, g: Game, long = false) {
  const name = displayName(g);
  const launcher = g.launcher ?? "Its launcher";
  const n = g.status ? amountText(g.status) : "";
  switch (l?.step) {
    case "switch": {
      const who = l.account ?? "another account";
      return long ? `Steam is signing in as ${who}. ${name} starts as soon as it's in.` : `Signing in as ${who}`;
    }
    case "steam": return long ? `Steam is starting ${name}.` : "Steam is starting it";
    case "running": case "shown": return long ? `${name} is opening.` : "Opening";
    case "epic": return long ? `legendary is signing ${name} in to Epic and starting it.` : "legendary is starting it";
    case "update": {
      const what = g.status ? statusText(g) : `${updater(g)} is updating it.`;
      return long ? `${name} needs an update first, and starts once it's done. ${what}${n ? ` ${n}.` : ""}` : `Updating first${n ? `, ${n.split(", ").pop()}` : ""}`;
    }
    case "launcher": return long ? `${launcher} is starting in the background. ${name} starts once it's up.` : `Starting ${g.launcher ?? "its launcher"}`;
    case "retry": return long ? `${launcher} was stuck, so nogames restarted it and is trying again.` : `Restarted ${g.launcher ?? "its launcher"}, trying again`;
    default: return long ? `nogames is starting ${name}.` : "Starting";
  }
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
  const [stopping, setStopping] = useState(false);
  const l = launching.use();
  // once its program is up the button counts the time played; the launch screen covers the rest
  const starting = l?.id === g.id && l.step !== "running" && l.step !== "shown";
  const way = defaultWay(g);
  const status = g.status?.state;
  const opening = useActing(g.id, "launcher");
  if (!g.installed) {
    const busy = status === "downloading" || status === "installing" || status === "queued";
    const can = g.actions.includes("install");
    const how = g.source === "epic" ? "Install through legendary, with no Epic launcher" : "Install through Steam (it signs in to an account that owns it first)";
    const pct = g.status ? amountText(g.status).split(", ").pop() : "";
    return (
      <div className={`play${big ? " play-big" : ""}${busy ? " installing" : ""}`} onContextMenu={menuHandler(() => playButtonMenu(g))}>
        <Button className="play-btn" variant={can ? "primary" : "secondary"} size="lg" icon={busy ? "downloads" : "install"}
          disabled={!can && !g.launcher} busy={opening}
          title={busy ? `${statusTitle(g)} Downloads shows the rest` : status === "paused" ? `${statusText(g)} Resume picks it up where it stopped` : can ? how : g.launcher ? `nogames can't install it, so this opens ${g.launcher}` : "nogames can't install it, and it has no launcher to open"}
          onClick={(e) => {
            if (busy) return go({ view: "downloads" });
            if (can) install(g);
            else void act(g, "launcher");
            if (can) fired(e, { tone: "soft", n: 12 });
          }}>
          {busy ? (status === "queued" ? `Next in ${updater(g)}` : `Installing${pct ? ` ${pct}` : ""}`) : status === "paused" ? "Resume" : "Install"}
        </Button>
      </div>
    );
  }
  const title = run ? `${displayName(g)} is running. Stop asks it to close, as its own X button does. End task is under the arrow` : starting ? stepText(l, g, true)
    : `Play ${displayName(g)}${way.id ? `: ${way.label}` : ""}${g.status ? `. ${statusText(g)}` : ""}`;
  return (
    <div className={`play${big ? " play-big" : ""}${run ? " running" : ""}${starting ? " starting" : ""}`} onContextMenu={menuHandler(() => playButtonMenu(g))}>
      <Button className="play-btn" variant="primary" size="lg" icon={run ? "zap" : "play"} autoFocus={autoFocus}
        title={title}
        busy={starting || stopping}
        onClick={(e) => {
          // a running game's button stops it; starting it twice is never what the press meant
          if (run) { setStopping(true); void stopGame(g).finally(() => setStopping(false)); return; }
          void play(g);
          fired(e, { n: big ? 22 : 16, reach: big ? 84 : 64 });
        }}>
        {starting ? stepText(l, g) : run ? <>Stop <Elapsed since={live.since} /></> : label ?? "Play"}
        {!run && !starting && way.tag && <span className="play-via">{way.tag}</span>}
        {starting && <span className="play-sweep" aria-hidden="true" />}
      </Button>
      <span ref={more} className="play-more-w">
        <IconButton className="play-more" icon="caretDown" variant="primary" size="lg" label="Ways to start it, and everything else"
          onClick={() => { const r = more.current!.getBoundingClientRect(); openMenu({ x: r.left, y: r.bottom + 4 }, playButtonMenu(g)); }} />
      </span>
    </div>
  );
}
