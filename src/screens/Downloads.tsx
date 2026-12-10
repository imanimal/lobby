// Downloads: what every launcher is downloading, updating or checking, live from their own files. Each launcher
// downloads on its own, so games from different launchers download at the same time.
import { useState } from "react";
import { api, displayName, errorText, sourceName, type Game } from "../lib/api";
import { act, go, useLibrary } from "../lib/store";
import { Button, Empty, Panel, Progress, formatBytes } from "../ui/kit";
import { GameArt } from "../ui/GameArt";
import { openMenu } from "../ui/ContextMenu";
import { toast } from "../ui/toast";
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
  // Steam's games update in the background with no Steam window; every other launcher opens once, however many of its
  // games wait
  const updateAll = async () => {
    const seen = new Set<string>();
    for (const g of updates) {
      const key = g.launcher ?? g.id;
      if (g.source === "steam" || seen.has(key)) continue;
      seen.add(key);
      void act(g, "update");
    }
    await steamUpdate(updates.filter((g) => g.source === "steam"), setBusy);
  };
  const nothing = !active.length && !waiting.length && !updates.length && !broken.length;
  return (
    <div className="page">
      <p className="page-sub">Live from Steam, Epic, and the other launchers. Each launcher downloads its own games, so different launchers run side by side.</p>
      {nothing && <Empty icon="check" title="Nothing downloading">Installs and updates from any launcher show here while they run.</Empty>}
      {active.length > 0 && <Panel title="Now" icon="downloads" count={active.length}><List games={active} /></Panel>}
      {updates.length > 0 && (
        <Panel title="Updates ready" icon="update" count={updates.length}
          actions={<Button variant="primary" size="sm" icon="update" busy={busy} onClick={() => void updateAll()}
            title="Steam restarts in the tray and updates its games with no window. Other launchers open to update theirs.">Update all</Button>}>
          <List games={updates} />
          <p className="hint">Updating restarts Steam in the tray, with no window, and sets these games to update as soon as it starts.</p>
        </Panel>
      )}
      {waiting.length > 0 && <Panel title="Waiting" icon="clock" count={waiting.length}><List games={waiting} /></Panel>}
      {broken.length > 0 && <Panel title="Needs repair" icon="warn" count={broken.length}><List games={broken} /></Panel>}
    </div>
  );
}

async function steamUpdate(games: Game[], setBusy: (b: boolean) => void) {
  if (!games.length) return;
  setBusy(true);
  try { toast(await api.steamUpdate(games.map((g) => g.id)), "info"); } catch (e) { toast(errorText(e), true); }
  setBusy(false);
}

function List({ games }: { games: Game[] }) {
  const [busy, setBusy] = useState("");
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
            {st.state === "update" && g.source === "steam"
              ? <Button size="sm" icon="update" busy={busy === g.id} onClick={() => void steamUpdate([g], (b) => setBusy(b ? g.id : ""))}>Update now</Button>
              : <Button size="sm" icon={fix ? "check" : "external"} onClick={() => void act(g, fix ? "verify" : "update")}>
                {fix ? "Verify files" : `Open in ${g.launcher ?? "launcher"}`}
              </Button>}
          </li>
        );
      })}
    </ul>
  );
}
