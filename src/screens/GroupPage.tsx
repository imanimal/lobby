// A group's page: versions of one game (Minecraft instances) together. Play starts the one played last; each one below
// opens its own page.
import { useMemo, useRef } from "react";
import { displayName } from "../lib/api";
import { act, useLibrary, useRunning } from "../lib/store";
import { groupOf, hours } from "../lib/games";
import { Button, Empty, Spinner, timeAgo } from "../ui/kit";
import { PlayButton } from "../ui/PlayButton";
import { Card, GroupArt, gridKeys } from "./Home";
import { groupMenu } from "./menus";
import { menuHandler } from "../ui/ContextMenu";
import { useArrival, useTilt } from "../ui/tilt";

export function GroupPage({ id }: { id: string }) {
  const lib = useLibrary();
  const live = useRunning();
  const grp = useMemo(() => groupOf((lib?.games ?? []).filter((g) => !g.user.hidden), id), [lib, id]);
  const coverRef = useRef<HTMLDivElement>(null);
  useTilt(coverRef, { x: 16, y: 12 });
  useArrival(coverRef);
  if (!grp) {
    return lib ? <div className="page"><Empty icon="search" title="Nothing here any more">Those instances may have been removed.</Empty></div>
      : <div className="page center-wait"><Spinner /> Reading the library</div>;
  }
  const last = grp.games[0]!;
  const run = grp.games.find((g) => live.some((r) => r.id === g.id));
  const time = grp.games.reduce((a, g) => a + (g.playtime ?? 0), 0);
  return (
    <div className="page gp gp-group">
      <header className="gp-hero" onContextMenu={menuHandler(() => groupMenu(grp, true))}>
        <div className="gp-hero-art" aria-hidden="true"><GroupArt grp={grp} kind="hero" /></div>
      </header>
      <div className="gp-head">
        <div className="gp-cover" ref={coverRef} onContextMenu={menuHandler(() => groupMenu(grp, true))}>
          <span className="gp-cover-art"><GroupArt grp={grp} /></span>
          <span className="shine" aria-hidden="true" />
        </div>
        <div className="gp-id">
          <div className="gp-logo"><span className="art-logo-t">{grp.name}</span></div>
          <div className="gp-bar">
            <PlayButton g={run ?? last} big autoFocus label={`Play ${displayName(run ?? last)}`} />
            {last.launcher && last.actions.includes("launcher") && <Button icon="external" onClick={() => void act(last, "launcher")}>{last.launcher}</Button>}
          </div>
          <dl className="gp-facts">
            <div><dt>Instances</dt><dd>{grp.games.length}</dd></div>
            {last.lastPlayed ? <div><dt>Last played</dt><dd>{timeAgo(last.lastPlayed)}</dd></div> : null}
            {time ? <div><dt>Play time</dt><dd>{hours(time)}</dd></div> : null}
          </dl>
        </div>
      </div>
      <section className="gp-body" aria-label="Instances">
        <h2 className="sec-h">Instances</h2>
        <div className="grid" role="list" onKeyDown={gridKeys}>
          {grp.games.map((g, i) => <Card key={g.id} g={g} i={i} />)}
        </div>
      </section>
    </div>
  );
}
