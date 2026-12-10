// Accounts: Steam accounts saved on this PC (switch with one click; Play switches by itself), the Epic account
// legendary updates and starts Epic games with, and the launchers Lobby reads games from.
import { useState } from "react";
import { api, artUrl, errorText, openUrl, type SourceInfo } from "../lib/api";
import { menuHandler } from "../ui/ContextMenu";
import { accountMenu, copyItem, epicMenu, epicSignInMenu, signInState, signsInAlone } from "./menus";
import { epic, rescan, saveSettings, stopSwitch, switchSteam, switching, useEpic, useLibrary, useSettings } from "../lib/store";
import { Badge, Button, Empty, Panel, TextField, timeAgo } from "../ui/kit";
import { Icon } from "../ui/Icon";
import { toast } from "../ui/toast";

export function Accounts() {
  const lib = useLibrary();
  const s = useSettings();
  const busy = switching.use();
  const [key, setKey] = useState(s?.steamApiKey ?? "");
  const [fetching, setFetching] = useState(false);
  const accounts = lib?.accounts ?? [];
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
              <div key={a.id64} className={`acct${a.signedIn ? " on" : ""}`} onContextMenu={menuHandler(() => accountMenu(a))}>
                <span className="acct-av">{a.hasAvatar ? <img src={artUrl("avatar", a.id64)} alt="" /> : <Icon name="user" />}</span>
                <span className="acct-text">
                  <span className="acct-t">{a.persona}</span>
                  <span className="acct-s">{busy === a.id64 ? "Signing Steam in…" : `${a.accountName} · ${a.games} games · ${signInState(a)}${a.lastLogin ? ` · signed in ${timeAgo(a.lastLogin)}` : ""}`}</span>
                </span>
                {a.signedIn ? <Badge tone="ok">Signed in</Badge>
                  : busy === a.id64 ? <Button size="sm" icon="x" onClick={stopSwitch} title="Stops waiting for Steam to sign in">Stop</Button>
                  : <Button size="sm" disabled={!!busy} onClick={() => void switchSteam(a)}
                    title={signsInAlone(a) ? `Restart Steam signed in as ${a.persona}` : "Steam asks for this one's password. Right-click to save it in nogames and skip that"}>Switch</Button>}
              </div>
            ))}
          </div>
        )}
        <p className="hint">Play signs in to an account that owns the game by itself. Right-click an account to save its password, and nogames can sign it in even after Steam signs it out. Saved passwords stay in Windows Credential Manager on this PC.</p>
      </Panel>
      <Epic />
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

const EPIC_BUSY: Record<string, string> = {
  download: "Downloading legendary from GitHub…",
  web: "Sign in on Epic's page, in the window that opened.",
  signin: "Signing in…",
  adopt: "Taking in the games the Epic launcher installed…",
  check: "Looking for updates…",
};

/** The Epic account: two ways to sign in, or who's signed in. */
function Epic() {
  const e = useEpic();
  const [doing, setDoing] = useState<string | null>(null);
  const job = async (what: string, f: () => Promise<unknown>) => {
    setDoing(what);
    try { await f(); } catch (x) { toast(errorText(x), true); }
    setDoing(null);
  };
  const web = () => void job("web", () => api.epicSignInWeb());
  const launcher = () => void job("launcher", async () => epic.set(await api.epicSignInImport()));
  const signOut = () => void job("out", async () => epic.set(await api.epicSignOut()));
  const check = () => void job("check", async () => toast(await api.epicCheck(), "info"));
  const busy = e?.busy ? EPIC_BUSY[e.busy] ?? null : null;
  const waiting = !!doing || (!!e?.busy && e.busy !== "web");
  if (e?.signedIn) {
    return (
      <Panel title="Epic Games" icon="gamepad"
        actions={<Button size="sm" icon="refresh" busy={doing === "check" || e.busy === "check"} disabled={waiting} onClick={check}>Look for updates</Button>}>
        <div className="acct-grid">
          <div className="acct on" onContextMenu={menuHandler(() => epicMenu(e, signOut, check))}>
            <span className="acct-av"><Icon name="user" /></span>
            <span className="acct-text">
              <span className="acct-t">{e.name}</span>
              <span className="acct-s">{busy ?? `${e.games.length} of ${e.owned} ${e.owned === 1 ? "game" : "games"} installed`}</span>
            </span>
            <Button size="sm" busy={doing === "out"} disabled={waiting} onClick={signOut} title="legendary forgets the account. Your games stay installed">Sign out</Button>
          </div>
        </div>
        <p className="hint">Installs, updates, and Play go through legendary, with no Epic launcher window. You still buy games on Epic's site or in its launcher.</p>
      </Panel>
    );
  }
  const menu = menuHandler(() => epicSignInMenu(web, launcher));
  return (
    <Panel title="Epic Games" icon="gamepad">
      <div className="acct-grid">
        <div className="acct" onContextMenu={menu}>
          <span className="acct-av"><Icon name="web" /></span>
          <span className="acct-text">
            <span className="acct-t">Sign in to Epic</span>
            <span className="acct-s acct-wrap">Epic's own sign-in page opens in a window, and you type your password there.</span>
          </span>
          <Button size="sm" variant="primary" busy={doing === "web"} disabled={waiting} onClick={web}>{e?.busy === "web" ? "Show it" : "Sign in"}</Button>
        </div>
        <div className="acct" onContextMenu={menu}>
          <span className="acct-av"><Icon name="key" /></span>
          <span className="acct-text">
            <span className="acct-t" title="Use the Epic launcher's sign-in">Use the Epic launcher's sign-in</span>
            <span className="acct-s acct-wrap">There's nothing to type, but the Epic launcher is signed out afterwards.</span>
          </span>
          <Button size="sm" busy={doing === "launcher"} disabled={waiting || e?.busy === "web"} onClick={launcher}>Use it</Button>
        </div>
      </div>
      <p className="hint">{busy ?? "Once you sign in, legendary updates and starts your Epic games, and you only need the Epic launcher to buy and install them. The first sign-in downloads legendary (GPL-3.0) from its GitHub page."}</p>
    </Panel>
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
