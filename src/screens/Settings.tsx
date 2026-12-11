// Settings: the look, starting with Windows and the tray, where Lobby looks for games, pictures, and updates.
import { useEffect, useState, type CSSProperties } from "react";
import { open as pickFile } from "@tauri-apps/plugin-dialog";
import { api, LEGENDARY_URL, openUrl, type AppInfo, type UpdateInfo } from "../lib/api";
import { fail, saveSettings, update, useEpic, useSettings } from "../lib/store";
import { THEMES } from "../lib/theme";
import { Button, IconButton, Panel, Row, Segmented, TextField, Toggle } from "../ui/kit";
import { Icon } from "../ui/Icon";
import { toast } from "../ui/toast";
import { menuHandler } from "../ui/ContextMenu";
import { copyItem } from "./menus";
import { addGames } from "./dialogs";

const THEME_INFO: Record<string, { sub: string; sw: string[] }> = {
  lobby: { sub: "A slow moving gradient in the colours of the game you're looking at", sw: ["#121013", "#c9763a", "#3b5f93", "#f2eee9"] },
  zzz: { sub: "Black wells, grey frames, and orange, after Zenless Zone Zero's menus", sw: ["#262626", "#0b0b0b", "#ff7a1c", "#ffd21a"] },
  dot: { sub: "A monochrome device with dot matrix type and one red signal", sw: ["#000", "#1a1a1a", "#fff", "#d71921"] },
  pocket: { sub: "Keys that press in, labelled modules, and little LCD readouts", sw: ["#e6e2d8", "#f6f3ec", "#2a2722", "#ff5b1f"] },
};
// a colour's swatch, by theme where two themes name the same colour differently
const ACCENT_SW: Record<string, string> = {
  "": "var(--accent)", lime: "#d6f900", cyan: "#35d3ff", pink: "#ff6aa9", yellow: "#ffd21a", amber: "#ffb020", mono: "#fff",
  "pocket:blue": "#2f6fde", "pocket:green": "#2e7d32", "pocket:pink": "#b03aa8", "pocket:gold": "#febc11",
};

function keyName(e: KeyboardEvent): string | null {
  if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return null;
  const code = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.code;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
  return mods.length ? [...mods, code].join("+") : null;
}

export function Settings() {
  const s = useSettings();
  const up = update.use();
  const epic = useEpic();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [recording, setRecording] = useState(false);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [grid, setGrid] = useState(s?.steamgriddbKey ?? "");
  useEffect(() => { void api.appInfo().then(setInfo).catch(() => {}); }, []);
  useEffect(() => {
    if (!recording) return;
    const f = (e: KeyboardEvent) => {
      e.preventDefault(); e.stopPropagation();
      if (e.key === "Escape") { setRecording(false); return; }
      const k = keyName(e);
      if (k) { setRecording(false); void saveSettings({ summonKey: k }); }
    };
    window.addEventListener("keydown", f, true);
    return () => window.removeEventListener("keydown", f, true);
  }, [recording]);
  if (!s) return null;
  const theme = THEMES.find((t) => t.id === s.theme) ?? THEMES[0];
  const check = async () => {
    setChecking(true);
    try { const u: UpdateInfo | null = await api.updateCheck(); update.set(u); if (!u) toast("nogames is up to date.", "info"); } catch (e) { fail("nogames couldn't check for a new version.", e, "Check the internet connection and try again."); }
    setChecking(false);
  };
  const addFolder = async () => {
    const f = await pickFile({ directory: true, multiple: false });
    if (typeof f !== "string") return;
    if (s.gameFolders.includes(f)) { toast("That folder is already on the list.", "info"); return; }
    void saveSettings({ gameFolders: [...s.gameFolders, f] });
  };
  const openFolder = (p: string) => void api.openPath(p).then(() => toast("Opened the folder.", "info"), (e) => fail("That folder didn't open.", e));
  return (
    <div className="page settings">
      <Panel title="Look" icon="palette">
        <div className="theme-picks" role="radiogroup" aria-label="Theme">
          {THEMES.map((t) => (
            <button key={t.id} type="button" role="radio" aria-checked={s.theme === t.id} className={`theme-pick${s.theme === t.id ? " on" : ""}`}
              onClick={() => void saveSettings({ theme: t.id, accent: "" })}>
              <span className="theme-sw" aria-hidden="true">{THEME_INFO[t.id]!.sw.map((c) => <i key={c} style={{ background: c }} />)}</span>
              <span className="theme-t">{t.name}</span>
              <span className="theme-s">{THEME_INFO[t.id]!.sub}</span>
            </button>
          ))}
        </div>
        {theme.schemes.length > 1 && (
          <Row label="Dark or light">
            <Segmented value={(theme.schemes as readonly string[]).includes(s.scheme) ? s.scheme : theme.schemes[0]} onChange={(v) => void saveSettings({ scheme: v })}
              options={theme.schemes.map((x) => ({ value: x, label: x === "system" ? "Like Windows" : x === "dark" ? "Dark" : "Light" }))} />
          </Row>
        )}
        {theme.id === "lobby" && (
          <Row label="Moving background" hint="Drawn by the graphics card, and only while nogames is in front and no game runs. Off, the same colours stand still.">
            <Toggle checked={s.movingBackground} onChange={(v) => void saveSettings({ movingBackground: v })} />
          </Row>
        )}
        {theme.accents.length > 1 && <Row label="Colour">
          <span className="accent-picks" role="radiogroup" aria-label="Colour">
            {theme.accents.map((a) => (
              <button key={a || "own"} type="button" role="radio" aria-checked={s.accent === a} className={`accent-pick${s.accent === a ? " on" : ""}`} data-accent={a || "own"}
                title={a ? a[0]!.toUpperCase() + a.slice(1) : "The theme's own"} style={{ "--sw": ACCENT_SW[`${theme.id}:${a}`] ?? ACCENT_SW[a] } as CSSProperties}
                onClick={() => void saveSettings({ accent: a })} />
            ))}
          </span>
        </Row>}
        <Row label="Motion" hint="Card tilt, the cover flying into a game's page, and the moving background.">
          <Segmented value={s.motion as "system" | "full" | "reduced"} onChange={(v) => void saveSettings({ motion: v })}
            options={[{ value: "system", label: "Like Windows" }, { value: "full", label: "On" }, { value: "reduced", label: "Off" }]} />
        </Row>
      </Panel>

      <Panel title="Windows and the tray" icon="window">
        <Row label="Start with Windows"><Toggle checked={s.startWithWindows} onChange={(v) => void saveSettings({ startWithWindows: v })} /></Row>
        <Row label="Start in the tray" hint="When Windows starts it, nogames waits in the tray instead of opening its window.">
          <Toggle checked={s.startHidden} onChange={(v) => void saveSettings({ startHidden: v })} disabled={!s.startWithWindows} />
        </Row>
        <Row label="Close keeps nogames in the tray" hint="Quit from the tray icon's menu. Off: the close button quits.">
          <Toggle checked={s.closeToTray} onChange={(v) => void saveSettings({ closeToTray: v })} />
        </Row>
        <Row label="When a game's window shows" hint="nogames stays up until the game is on screen, so you can start another one meanwhile.">
          <Segmented value={s.onLaunch as "hide" | "minimize" | "stay"} onChange={(v) => void saveSettings({ onLaunch: v })}
            options={[{ value: "minimize", label: "Minimise" }, { value: "hide", label: "Hide to the tray" }, { value: "stay", label: "Stay open" }]} />
        </Row>
        <Row label="Shortcut to bring up nogames" hint="Works anywhere in Windows, even in a game. Press it again to hide nogames.">
          <span className="row-inline">
            <Button onClick={() => setRecording(!recording)} className={recording ? "is-rec" : undefined}>
              {recording ? "Press the keys (Esc to stop)" : s.summonKey || "None"}
            </Button>
            {s.summonKey && !recording && <IconButton icon="x" label="No shortcut" onClick={() => void saveSettings({ summonKey: "" })} />}
          </span>
        </Row>
      </Panel>

      <Panel title="Finding games" icon="search">
        <Row label="Show apps" hint="Programs that aren't games (Wallpaper Engine, tools from Steam) show in the library too.">
          <Toggle checked={s.showApps} onChange={(v) => void saveSettings({ showApps: v })} />
        </Row>
        <Row label="Game folders" hint="Folders where you keep games from outside any launcher. nogames offers the games it finds in them under Add games.">
          <div className="stack-sm">
            {s.gameFolders.map((f) => (
              <span key={f} className="row-inline" onContextMenu={menuHandler(() => [
                { label: "Open the folder", icon: "folder", onClick: () => openFolder(f) },
                { label: "Add games from it", icon: "plus", title: "Add games lists what nogames found in your folders", onClick: addGames },
                copyItem("Copy its path", f),
                "-",
                { label: "Remove this folder", icon: "x", danger: true, onClick: () => void saveSettings({ gameFolders: s.gameFolders.filter((x) => x !== f) }) },
              ])}><Icon name="folder" /><span className="mono ellip">{f}</span>
                <IconButton size="sm" icon="x" label="Remove this folder" onClick={() => void saveSettings({ gameFolders: s.gameFolders.filter((x) => x !== f) })} /></span>
            ))}
            <Button size="sm" icon="plus" onClick={() => void addFolder()}>Add a folder</Button>
          </div>
        </Row>
      </Panel>

      <Panel title="Pictures" icon="image">
        <Row label="Find art online" hint="Covers and banners from Steam's store, HoYoverse, and SteamGridDB when a game has none on this PC. Only game names and Steam app numbers are sent.">
          <Toggle checked={s.fetchArt} onChange={(v) => void saveSettings({ fetchArt: v })} />
        </Row>
        <Row label="SteamGridDB key" hint="Optional. Finds art for games that aren't on Steam.">
          <span className="row-inline">
            <TextField value={grid} onChange={setGrid} onBlur={() => grid.trim() !== s.steamgriddbKey && void saveSettings({ steamgriddbKey: grid.trim() })} mono type="password" placeholder="API key" />
            <Button variant="ghost" icon="external" onClick={() => void openUrl("https://www.steamgriddb.com/profile/preferences/api")}>Get one</Button>
          </span>
        </Row>
      </Panel>

      <Panel title="Updates" icon="update">
        <Row label="Update nogames by itself" hint="Checks when nogames starts and offers the new version.">
          <Toggle checked={s.autoUpdate} onChange={(v) => void saveSettings({ autoUpdate: v })} />
        </Row>
        <Row label={up ? `nogames ${up.version} is ready` : `nogames ${info?.version ?? ""}`}>
          {up ? <Button variant="primary" icon="update" busy={installing} onClick={() => { setInstalling(true); void api.updateInstall().catch((e) => { setInstalling(false); fail(`nogames ${up.version} didn't install, so this version keeps running.`, e); }); }}>{installing ? "Installing the update" : "Install and restart"}</Button>
            : <Button icon="refresh" busy={checking} onClick={() => void check()}>Check now</Button>}
        </Row>
      </Panel>

      <Panel title="About" icon="info">
        <Row label="App files" hint="Your settings, art you picked, and the art cache.">
          {info && <Button size="sm" icon="folder" onClick={() => openFolder(info.dataDir)}>Open the folder</Button>}
        </Row>
        <Row label="Source and problems">
          <span className="row-inline">
            <Button size="sm" variant="ghost" icon="external" onClick={() => void openUrl("https://github.com/imanimal/lobby")}>GitHub</Button>
            <Button size="sm" variant="ghost" icon="bug" onClick={() => void openUrl("https://github.com/imanimal/lobby/issues/new")}>Report a problem</Button>
          </span>
        </Row>
        <Row label="Epic games" hint={`Signing in to Epic, updates, and Play for Epic games go through legendary${epic ? ` ${epic.version}` : ""} (GPL-3.0). nogames downloads it from its GitHub releases the first time you sign in.`}>
          <Button size="sm" variant="ghost" icon="external" onClick={() => void openUrl(LEGENDARY_URL)}
            onContextMenu={menuHandler(() => [{ label: "Open legendary on GitHub", icon: "external", onClick: () => void openUrl(LEGENDARY_URL) }, copyItem("Copy address", LEGENDARY_URL)])}>legendary</Button>
        </Row>
        <Row label="Quit nogames" hint="Closes it completely, tray icon included.">
          <Button size="sm" variant="danger" icon="power" onClick={() => void api.quit()}>Quit</Button>
        </Row>
      </Panel>
    </div>
  );
}
