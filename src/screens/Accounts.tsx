// Accounts: Steam accounts saved on this PC (switch with one click; Play switches by itself), and the launchers Lobby
// reads games from.
import { useState } from "react";
import { api, artUrl, errorText, openUrl, type SourceInfo } from "../lib/api";
import { menuHandler } from "../ui/ContextMenu";
import { accountMenu, copyItem } from "./menus";
import { rescan, saveSettings, useLibrary, useSettings } from "../lib/store";
import { Badge, Button, Empty, Panel, TextField, timeAgo } from "../ui/kit";
import { Icon } from "../ui/Icon";
import { toast } from "../ui/toast";

export function Accounts() {
  const lib = useLibrary();
  const s = useSettings();
  const [busy, setBusy] = useState<string | null>(null);
  const [key, setKey] = useState(s?.steamApiKey ?? "");
  const [fetching, setFetching] = useState(false);
  const accounts = lib?.accounts ?? [];
  const switchTo = async (id64: string) => {
    setBusy(id64);
    try { await api.steamSwitch(id64); } catch (e) { toast(errorText(e), true); }
    setBusy(null);
  };
  const fetchOwned = async () => {
    setFetching(true);
    try {
      if (key.trim() !== s?.steamApiKey) await saveSettings({ steamApiKey: key.trim() });
      const n = await api.steamOwned();
      toast(`Read ${n} owned games. Ones you haven't installed show as Not installed.`, "info");
    } catch (e) { toast(errorText(e), true); }
    setFetching(false);
  };
  return (
    <div className="page">
      <p className="page-sub">Steam accounts on this PC, and the launchers nogames reads.</p>
      <Panel title="Steam" icon="controller" count={accounts.length}>
        {accounts.length === 0 ? <Empty icon="user" title="No Steam accounts">Sign in to Steam once and tick Remember me. nogames reads the accounts Steam saved.</Empty> : (
          <div className="acct-grid">
            {accounts.map((a) => (
              <div key={a.id64} className={`acct${a.signedIn ? " on" : ""}`} onContextMenu={menuHandler(() => accountMenu(a, (x) => void switchTo(x.id64)))}>
                <span className="acct-av">{a.hasAvatar ? <img src={artUrl("avatar", a.id64)} alt="" /> : <Icon name="user" />}</span>
                <span className="acct-text">
                  <span className="acct-t">{a.persona}</span>
                  <span className="acct-s">{a.accountName} · {a.games} games{a.lastLogin ? ` · signed in ${timeAgo(a.lastLogin)}` : ""}</span>
                </span>
                {a.signedIn ? <Badge tone="ok">Signed in</Badge>
                  : <Button size="sm" busy={busy === a.id64} disabled={!!busy} onClick={() => void switchTo(a.id64)}
                    title={a.remembered ? `Restart Steam signed in as ${a.persona}` : "Steam doesn't remember this one's password. Steam will ask for it once"}>Switch</Button>}
              </div>
            ))}
          </div>
        )}
        <p className="hint">Play signs in to an account that owns the game by itself. Switching restarts Steam, which takes a few seconds.</p>
      </Panel>
      <Panel title="Games you own but haven't installed" icon="library">
        <p className="hint">Steam keeps no list of these on your PC. A Steam web API key lets nogames read them for every account above. The key stays on this PC.</p>
        <form className="row-form" onSubmit={(e) => { e.preventDefault(); void fetchOwned(); }}>
          <TextField value={key} onChange={setKey} placeholder="Steam web API key" mono type="password" />
          <Button type="submit" variant="primary" busy={fetching} disabled={!key.trim()}>Read owned games</Button>
          <Button variant="ghost" icon="external" onClick={() => void openUrl("https://steamcommunity.com/dev/apikey")}>Get a key</Button>
        </form>
      </Panel>
      <Panel title="Launchers" icon="layers" actions={<Button size="sm" icon="refresh" onClick={() => void rescan()}>Look again</Button>}>
        <ul className="src-list">
          {(lib?.sources ?? []).map((src) => <Source key={src.id} s={src} />)}
        </ul>
      </Panel>
    </div>
  );
}

function Source({ s }: { s: SourceInfo }) {
  const open = () => {
    if (!s.exe) return;
    const p = s.exe.includes("://") ? openUrl(s.exe) : api.openProgram(s.exe);
    void p.catch((e) => toast(errorText(e), true));
  };
  return (
    <li className={`src${s.found ? "" : " off"}`} onContextMenu={menuHandler(() => [
      s.found && !!s.exe && { label: `Open ${s.name}`, icon: "external", onClick: open },
      { label: "Look for games again", icon: "refresh", onClick: () => void rescan() },
      !!s.exe && !s.exe.includes("://") && copyItem("Copy its path", s.exe),
    ])}>
      <span className={`src-dot${s.found ? " on" : ""}`} aria-hidden="true" />
      <span className="src-t">{s.name}</span>
      <span className="src-s">{s.found ? (s.games ? `${s.games} ${s.games === 1 ? "game" : "games"}` : "No games") : "Not found"}</span>
      {s.found && s.exe && <Button size="sm" variant="ghost" icon="external" onClick={open}>Open</Button>}
    </li>
  );
}
