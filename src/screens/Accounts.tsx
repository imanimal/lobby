// Accounts: Steam accounts saved on this PC (switch with one click; Play switches by itself), the Epic account
// legendary updates and starts Epic games with, and the launchers Lobby reads games from.
import { useState } from "react";
import { api, artUrl, openUrl, type SourceInfo } from "../lib/api";
import { menuHandler } from "../ui/ContextMenu";
import { accountMenu, copyItem, epicMenu, epicSignInMenu, signInState, signsInAlone } from "./menus";
import { epic, fail, rescan, rescanning, saveSettings, stopSwitch, switchSteam, switching, useEpic, useLibrary, useSettings } from "../lib/store";
import { Badge, Button, Empty, Panel, TextField, timeAgo, useBusy } from "../ui/kit";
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
      toast(`Steam says your accounts own ${n} games. Ones you haven't installed show in the library as Not installed.`, "info");
    } catch (e) { fail("Steam didn't hand over the list of owned games.", e, "Check the key at steamcommunity.com/dev/apikey and try again."); }
    setFetching(false);
  };
  const looking = rescanning.use();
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
                  <span className="acct-s" role="status">{busy === a.id64 ? `Steam is restarting to sign in as ${a.persona}` : `${a.accountName} · ${a.games} games · ${signInState(a)}${a.lastLogin ? ` · signed in ${timeAgo(a.lastLogin)}` : ""}`}</span>
                </span>
                {a.signedIn ? <Badge tone="ok">Signed in</Badge>
                  : busy === a.id64 ? <Button size="sm" icon="x" onClick={stopSwitch} title="Stops waiting for Steam to sign in">Stop</Button>
                  : <Button size="sm" disabled={!!busy} onClick={() => void switchSteam(a)}
                    title={busy ? "Wait for the sign-in that's running, or stop it" : signsInAlone(a) ? `Restart Steam signed in as ${a.persona}` : "Steam asks for this one's password. Right-click to save it in nogames and skip that"}>Switch</Button>}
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
          <Button type="submit" variant="primary" busy={fetching} disabled={!key.trim()} title={key.trim() ? undefined : "Paste a Steam web API key first"}>{fetching ? "Asking Steam" : "Read owned games"}</Button>
          <Button variant="ghost" icon="external" onClick={() => void openUrl("https://steamcommunity.com/dev/apikey")}>Get a key</Button>
        </form>
      </Panel>
      <Panel title="Launchers" icon="layers" actions={<Button size="sm" icon="refresh" busy={looking} onClick={() => void rescan()}
        title="Reads every launcher, Steam account, and shortcut again">{looking ? "Reading launchers" : "Look again"}</Button>}>
        <ul className="src-list">
          {(lib?.sources ?? []).map((src) => <Source key={src.id} s={src} />)}
        </ul>
      </Panel>
    </div>
  );
}

const EPIC_BUSY: Record<string, string> = {
  download: "nogames is downloading legendary from GitHub. It only does this once.",
  web: "Sign in on Epic's page, in the window that opened.",
  signin: "legendary is signing in to Epic.",
  adopt: "legendary is taking in the games the Epic launcher installed.",
  check: "legendary is asking Epic which of your games have updates.",
};

/** The Epic account: two ways to sign in, or who's signed in. */
function Epic() {
  const e = useEpic();
  const [doing, setDoing] = useState<string | null>(null);
  const job = async (what: string, f: () => Promise<unknown>, failed: string, next?: string) => {
    setDoing(what);
    try { await f(); } catch (x) { fail(failed, x, next); }
    setDoing(null);
  };
  const web = () => void job("web", () => api.epicSignInWeb(), "Epic's sign-in page didn't open.");
  const launcher = () => void job("launcher", async () => {
    const a = await api.epicSignInImport();
    epic.set(a);
    if (a.signedIn) toast(`Signed in to Epic as ${a.name}. The Epic launcher is signed out now.`, "info");
  }, "nogames couldn't use the Epic launcher's sign-in.", "Sign in to the Epic launcher first, or use Sign in instead.");
  const signOut = () => void job("out", async () => { epic.set(await api.epicSignOut()); toast("Signed out of Epic. Your games stay installed.", "info"); }, "legendary didn't sign out.");
  const check = () => void job("check", async () => toast(await api.epicCheck(), "info"), "legendary couldn't ask Epic for updates.");
  const busy = e?.busy ? EPIC_BUSY[e.busy] ?? `legendary is busy (${e.busy}).` : null;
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
  const [opening, run] = useBusy();
  const open = () => {
    if (!s.exe) return;
    const exe = s.exe;
    void run(async () => {
      try { await (exe.includes("://") ? openUrl(exe) : api.openProgram(exe)); toast(`${s.name} is opening.`, "info"); }
      catch (e) { fail(`${s.name} didn't open.`, e); }
    });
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
      {s.found && s.exe && <Button size="sm" variant="ghost" icon="external" busy={opening} onClick={open}>Open</Button>}
    </li>
  );
}
