// Downloads: what every launcher is downloading, updating or checking, live from their own files. Each launcher
// downloads on its own, so games from different launchers download at the same time.
import { useState } from "react";
import { displayName, sourceName, type Game } from "../lib/api";
import { act, epicManages, updateGames, updatesHere, useEpic, useLibrary } from "../lib/store";
import { openGame } from "../ui/transition";
import { Button, Empty, Panel, Progress, formatBytes } from "../ui/kit";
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
  const [busy, setBusy] = useState(false);
  const epic = useEpic();
  const updateAll = async () => {
    setBusy(true);
    await updateGames(updates);
    setBusy(false);
  };
  const away = [...new Set(updates.filter((g) => !updatesHere(g, epic)).map((g) => g.launcher ?? sourceName(g.source)))];
  const how = [
    updates.some((g) => g.source === "steam") && "Steam restarts in the tray, with no window, and updates its games as soon as it starts.",
    !epic?.signedIn && updates.some((g) => g.source === "epic") && "Sign in to Epic on the Accounts page to update Epic games without the Epic launcher.",
    away.length > 0 && `nogames can't update ${away.join(" or ")} games by itself yet, so Update all opens ${away.length === 1 ? "it" : "them"}.`,
  ].filter(Boolean).join(" ");
  const nothing = !active.length && !waiting.length && !updates.length && !broken.length;
  return (
    <div className="page">
      <p className="page-sub">Live from Steam, Epic, and the other launchers. Each launcher downloads its own games, so different launchers run side by side.</p>
      {nothing && <Empty icon="check" title="Nothing downloading">Installs and updates from any launcher show here while they run.</Empty>}
      {active.length > 0 && <Panel title="Now" icon="downloads" count={active.length}><List games={active} /></Panel>}
      {updates.length > 0 && (
        <Panel title="Updates ready" icon="update" count={updates.length}
          actions={<Button variant="primary" size="sm" icon="update" busy={busy} onClick={() => void updateAll()}
            title="Every game updates in the background, with no launcher window">Update all</Button>}>
          <List games={updates} />
          {how && <p className="hint">{how}</p>}
        </Panel>
      )}
      {waiting.length > 0 && <Panel title="Waiting" icon="clock" count={waiting.length}><List games={waiting} /></Panel>}
      {broken.length > 0 && <Panel title="Needs repair" icon="warn" count={broken.length}><List games={broken} /></Panel>}
    </div>
  );
}

function List({ games }: { games: Game[] }) {
  const [busy, setBusy] = useState("");
  const epic = useEpic();
  return (
    <ul className="dl-list">
      {games.map((g) => {
        const st = g.status!;
        const pct = st.total ? (st.done ?? 0) / st.total : st.part ?? null;
        const fix = st.state === "broken";
        return (
          <li key={g.id} className={`dl-row st-${st.state}`} onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
            <button type="button" className="dl-art" onClick={() => openGame(g)} title={`Open ${displayName(g)}`}><GameArt g={g} kind="header" /></button>
            <div className="dl-main">
              <div className="dl-top">
                <span className="dl-t">{displayName(g)}</span>
                <span className="dl-s">{WORDS[st.state] ?? st.state} · {sourceName(g.source)}</span>
                {pct !== null && <span className="dl-n">{st.total ? `${formatBytes(st.done ?? 0)} of ${formatBytes(st.total)} · ` : ""}{Math.floor(pct * 100)}%</span>}
              </div>
              {pct !== null ? <Progress value={pct} label={st.total ? `${formatBytes(st.done ?? 0)} of ${formatBytes(st.total)}` : `${Math.floor(pct * 100)}%`} />
                : ACTIVE.includes(st.state) ? <Progress value={null} /> : null}
              {st.note && <span className="hint">{st.note}</span>}
            </div>
            {st.state === "update" && updatesHere(g, epic)
              ? <Button size="sm" icon="update" busy={busy === g.id} onClick={() => { setBusy(g.id); void updateGames([g]).finally(() => setBusy("")); }}>Update now</Button>
              // nogames runs this one: there's no launcher to open for it
              : (epicManages(g, epic) || g.actions.includes("update")) && !fix ? null
                  : <Button size="sm" icon={fix ? "check" : "external"} onClick={() => void act(g, fix ? "verify" : st.state === "update" ? "update" : "launcher")}>
                    {fix ? "Verify files" : `Open in ${g.launcher ?? "launcher"}`}
                  </Button>}
          </li>
        );
      })}
    </ul>
  );
}
