// Downloads: what every launcher is downloading, updating or checking, live from their own files. Each launcher
// downloads on its own, so games from different launchers download at the same time.
import { displayName, sourceName, type Game } from "../lib/api";
import { act, go, useLibrary } from "../lib/store";
import { Button, Empty, PageHeader, Panel, Progress, formatBytes } from "../ui/kit";
import { GameArt } from "../ui/GameArt";
import { openMenu } from "../ui/ContextMenu";
import { gameMenu } from "./menus";

const ACTIVE = ["downloading", "installing", "verifying", "uninstalling"];
const WAITING = ["queued", "paused"];
export const activeDownloads = (games: Game[]) => games.filter((g) => g.status && ACTIVE.includes(g.status.state));

const WORDS: Record<string, string> = {
  downloading: "Downloading", installing: "Installing", verifying: "Checking files", uninstalling: "Uninstalling", queued: "Queued", paused: "Paused",
  update: "Update ready", broken: "Files missing or damaged",
};

export function Downloads() {
  const lib = useLibrary();
  const games = lib?.games ?? [];
  const active = activeDownloads(games);
  const waiting = games.filter((g) => g.status && WAITING.includes(g.status.state));
  const updates = games.filter((g) => g.status?.state === "update");
  const broken = games.filter((g) => g.status?.state === "broken");
  // one launcher opens once, however many of its games wait
  const updateAll = () => {
    const seen = new Set<string>();
    for (const g of updates) {
      const key = g.source === "steam" ? "steam" : g.launcher ?? g.id;
      if (seen.has(key)) continue;
      seen.add(key);
      void act(g, "update");
    }
  };
  const nothing = !active.length && !waiting.length && !updates.length && !broken.length;
  return (
    <div className="page">
      <PageHeader title="Downloads" icon="downloads" sub="Live from Steam, Epic, and the other launchers. Each launcher downloads its own games, so different launchers run side by side." />
      {nothing && <Empty icon="check" title="Nothing downloading">Installs and updates from any launcher show here while they run.</Empty>}
      {active.length > 0 && <Panel title="Now" icon="downloads" count={active.length}><List games={active} /></Panel>}
      {updates.length > 0 && (
        <Panel title="Updates ready" icon="update" count={updates.length}
          actions={<Button variant="primary" size="sm" icon="update" onClick={updateAll} title="Opens each launcher that has updates waiting">Update all</Button>}>
          <List games={updates} />
          <p className="hint">Steam updates a game by itself when it's next played, or straight away from its Downloads page.</p>
        </Panel>
      )}
      {waiting.length > 0 && <Panel title="Waiting" icon="clock" count={waiting.length}><List games={waiting} /></Panel>}
      {broken.length > 0 && <Panel title="Needs repair" icon="warn" count={broken.length}><List games={broken} /></Panel>}
    </div>
  );
}

function List({ games }: { games: Game[] }) {
  return (
    <ul className="dl-list">
      {games.map((g) => {
        const st = g.status!;
        const pct = st.total ? (st.done ?? 0) / st.total : null;
        const fix = st.state === "broken";
        return (
          <li key={g.id} className={`dl-row st-${st.state}`} onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
            <button type="button" className="dl-art" onClick={() => go({ view: "game", id: g.id })} title={`Open ${displayName(g)}`}><GameArt g={g} kind="header" /></button>
            <div className="dl-main">
              <div className="dl-top">
                <span className="dl-t">{displayName(g)}</span>
                <span className="dl-s">{WORDS[st.state] ?? st.state} · {sourceName(g.source)}</span>
                {pct !== null && <span className="dl-n">{formatBytes(st.done ?? 0)} of {formatBytes(st.total ?? 0)} · {Math.floor(pct * 100)}%</span>}
              </div>
              {pct !== null ? <Progress value={pct} label={`${formatBytes(st.done ?? 0)} of ${formatBytes(st.total ?? 0)}`} />
                : ACTIVE.includes(st.state) ? <Progress value={null} /> : null}
              {st.note && <span className="hint">{st.note}</span>}
            </div>
            <Button size="sm" icon={fix ? "check" : "external"} onClick={() => void act(g, fix ? "verify" : "update")}>
              {fix ? "Verify files" : `Open in ${g.launcher ?? "launcher"}`}
            </Button>
          </li>
        );
      })}
    </ul>
  );
}
