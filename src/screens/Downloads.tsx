// Downloads: what every launcher is downloading, updating or checking, live from their own files. Each launcher
// downloads on its own, so games from different launchers download at the same time.
import { displayName, sourceName, type Game } from "../lib/api";
import { act, epicManages, setUser, updateGames, updatesHere, useActing, useEpic, useLibrary, useUpdating } from "../lib/store";
import { amountText, fraction, pendingText, statusText } from "../lib/status";
import { openGame } from "../ui/transition";
import { Button, Empty, Panel, Progress } from "../ui/kit";
import { GameArt } from "../ui/GameArt";
import { openMenu } from "../ui/ContextMenu";
import { gameMenu } from "./menus";

const ACTIVE = ["downloading", "installing", "verifying", "uninstalling"];
const WAITING = ["queued", "paused"];
export const activeDownloads = (games: Game[]) => games.filter((g) => g.status && ACTIVE.includes(g.status.state));

export function Downloads() {
  const lib = useLibrary();
  const games = lib?.games ?? [];
  const active = activeDownloads(games);
  const waiting = games.filter((g) => g.status && WAITING.includes(g.status.state));
  const updates = games.filter((g) => g.status?.state === "update");
  const broken = games.filter((g) => g.status?.state === "broken");
  const epic = useEpic();
  const pending = useUpdating();
  const left = updates.filter((g) => !pending.has(g.id));
  const busy = updates.length > 0 && left.length === 0;
  const away = [...new Set(updates.filter((g) => !updatesHere(g, epic)).map((g) => g.launcher ?? sourceName(g.source)))];
  const how = [
    updates.some((g) => g.source === "steam") && "Steam restarts in the tray, with no window, and updates its games as soon as it starts.",
    !epic?.signedIn && updates.some((g) => g.source === "epic") && "Sign in to Epic on the Accounts page to update Epic games without the Epic launcher.",
    away.length > 0 && `nogames can't update ${away.join(" or ")} games by itself yet, so Update all opens ${away.length === 1 ? "it" : "them"}.`,
  ].filter(Boolean).join(" ");
  // "Needs repair" notices the user hid, which show no status any more: one press brings them back
  const hidden = games.filter((g) => g.user.statusHidden && !g.status);
  const nothing = !active.length && !waiting.length && !updates.length && !broken.length;
  return (
    <div className="page">
      <p className="page-sub">Live from Steam, Epic, and the other launchers. Each launcher downloads its own games, so different launchers run side by side.</p>
      {nothing && <Empty icon="check" title="Nothing downloading">Installs and updates from any launcher show here while they run.</Empty>}
      {active.length > 0 && <Panel title="Now" icon="downloads" count={active.length}><List games={active} /></Panel>}
      {updates.length > 0 && (
        <Panel title="Updates ready" icon="update" count={updates.length}
          actions={<Button variant="primary" size="sm" icon="update" busy={busy} onClick={() => void updateGames(left)}
            title={busy ? "Every update here has started. Each row says where it is" : away.length ? `Updates in the background where nogames can, and opens ${away.join(" and ")} for the rest` : "Every game updates in the background, with no launcher window"}>
            {busy ? "Updating" : left.length < updates.length ? `Update the other ${left.length}` : "Update all"}</Button>}>
          <List games={updates} />
          {how && <p className="hint">{how}</p>}
        </Panel>
      )}
      {waiting.length > 0 && <Panel title="Paused or next in line" icon="clock" count={waiting.length}><List games={waiting} /></Panel>}
      {broken.length > 0 && <Panel title="Needs repair" icon="warn" count={broken.length}><List games={broken} /></Panel>}
      {hidden.length > 0 && (
        <p className="hint">
          {hidden.length === 1 ? "1 repair notice is hidden." : `${hidden.length} repair notices are hidden.`}{" "}
          <button type="button" className="linkish" onClick={() => hidden.forEach((g) => void setUser(g, { statusHidden: "" }))}>Show {hidden.length === 1 ? "it" : "them"}</button>
        </p>
      )}
    </div>
  );
}

function List({ games }: { games: Game[] }) {
  return <ul className="dl-list">{games.map((g) => <Row key={g.id} g={g} />)}</ul>;
}

function Row({ g }: { g: Game }) {
  const epic = useEpic();
  const pending = useUpdating().has(g.id);
  const st = g.status!;
  // Steam's verify runs from here; other launchers repair in their own window
  const fix = st.state === "broken" && g.actions.includes("verify");
  // the button this row has, and the action it runs
  const here = st.state === "update" && updatesHere(g, epic);
  const action = fix ? "verify" : st.state === "update" ? "update" : "launcher";
  const acting = useActing(g.id, action);
  const pct = fraction(st);
  const n = amountText(st);
  const line = pending ? pendingText(g, epic) : statusText(g, epic);
  const working = pending || ACTIVE.includes(st.state);
  return (
    <li className={`dl-row st-${st.state}`} onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
      <button type="button" className="dl-art" onClick={() => openGame(g)} title={`Open ${displayName(g)}`}><GameArt g={g} kind="header" /></button>
      <div className="dl-main">
        <div className="dl-top">
          <span className="dl-t">{displayName(g)}</span>
          <span className="dl-s">{sourceName(g.source)}</span>
          {n && <span className="dl-n">{n}</span>}
        </div>
        {pct !== null && !pending ? <Progress value={pct} label={n} /> : working ? <Progress value={null} label={line} /> : null}
        <span className="hint" role="status">{line}</span>
      </div>
      {here
        ? <Button size="sm" icon="update" busy={pending} onClick={() => void updateGames([g])}>{pending ? "Updating" : "Update now"}</Button>
        // nogames runs this one: there's no launcher to open for it
        : ((epicManages(g, epic) || g.actions.includes("update")) && st.state !== "broken") || (!fix && !g.actions.includes("launcher")) ? null
          : <Button size="sm" icon={fix ? "check" : "external"} busy={acting} onClick={() => void act(g, action)}
            title={fix ? "Steam checks the files and downloads any that are missing or damaged" : `${g.launcher ?? "Its launcher"} opens on this game`}>
            {fix ? "Verify files" : `Open in ${g.launcher ?? "launcher"}`}
          </Button>}
      {st.state === "broken" && (
        <Button size="sm" variant="ghost" icon="hide" title="Takes this notice off the list until something about it changes. A line at the bottom brings it back"
          onClick={() => void setUser(g, { statusHidden: `${st.state}|${st.note ?? ""}` })}>Hide</Button>
      )}
    </li>
  );
}
