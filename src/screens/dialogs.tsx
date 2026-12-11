// Dialogs opened from anywhere (a card's menu, the game page, the sidebar): one at a time, drawn by <DialogHost />.
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { open as pickFile } from "@tauri-apps/plugin-dialog";
import { api, artUrl, displayName, type Candidate, type EpicInstallInfo, type Game, type Removed, type SteamAccount, type SteamGuard } from "../lib/api";
import { act, cell, choosing, fail, installing, library, play, setUser, steamGuard } from "../lib/store";
import { defaultWay, playWays } from "../lib/games";
import { Button, Checkbox, Confirm, Dialog, Empty, Row, Segmented, Select, Spinner, TextField, formatBytes, useBusy } from "../ui/kit";
import { Icon } from "../ui/Icon";
import { LazyImg } from "../ui/LazyImg";
import { toast } from "../ui/toast";

const shown = cell<ReactNode>(null);
export const closeDialog = () => shown.set(null);
export function DialogHost() {
  const epic = installing.use();
  const choose = choosing.use();
  return <>{shown.use()}{epic && <EpicInstallDialog key={epic} id={epic} />}{choose && <ChooseWayDialog key={choose} id={choose} />}<SteamGuardDialog /></>;
}

export function askRemove(g: Game) {
  shown.set(
    <Confirm title={`Remove ${displayName(g)}?`} danger yes="Remove" onClose={closeDialog}
      onYes={async () => {
        try {
          await api.removeGame(g.id);
          toast(`${displayName(g)} is off the list. Add games keeps it under Removed.`, "info", {
            label: "Put it back",
            run: async () => { try { await api.restoreGame(g.id); toast(`${displayName(g)} is back on the list.`, "info"); } catch (e) { fail(`${displayName(g)} didn't come back.`, e, "Add games has it under Removed."); } },
          });
        }
        catch (e) { fail(`${displayName(g)} is still on the list.`, e); }
      }}>
      <p>It comes off the list. The game itself stays where it is. Add games keeps it under Removed, with what you set for it, so one press puts it back.</p>
    </Confirm>,
  );
}

export const askSteamPassword = (a: SteamAccount) => shown.set(<PasswordDialog a={a} />);
/** Uninstalling where nogames removes the files itself (legendary, the Recycle Bin), so nothing else asks first. */
export function askUninstall(g: Game) {
  const frees = g.size ? ` That frees ${formatBytes(g.size)}.` : "";
  const what = g.uninstall === "recycle"
    ? <p>nogames moves <span className="mono">{g.installDir ?? "its folder"}</span> to the Recycle Bin, so you can still get it back from there.{frees}</p>
    : <p>legendary deletes its files from <span className="mono">{g.installDir ?? "its folder"}</span>.{frees} You can install it again from its page.</p>;
  shown.set(
    <Confirm title={`Uninstall ${displayName(g)}?`} danger yes="Uninstall" onClose={closeDialog}
      onYes={async () => { await act(g, "uninstall"); }}>
      {what}
    </Confirm>,
  );
}

export const editArt = (g: Game) => shown.set(<ArtDialog id={g.id} />);
export const editCollections = (g: Game) => shown.set(<CollectionsDialog id={g.id} />);
export const editLaunch = (g: Game) => shown.set(<LaunchDialog id={g.id} />);
export const addGames = () => shown.set(<AddGamesDialog />);

/** A Steam account's password, checked with Steam and kept in Windows Credential Manager. Cancel stops the check. */
function PasswordDialog({ a }: { a: SteamAccount }) {
  const [pw, setPw] = useState("");
  const [busy, run] = useBusy();
  const gone = useRef(false);
  const cancel = () => {
    gone.current = true;
    if (busy) void api.steamSwitchStop().catch(() => {});
    closeDialog();
  };
  const save = () => run(async () => {
    try {
      const said = await api.steamPasswordSave(a.id64, pw);
      toast(said, "info");
      if (!gone.current) closeDialog();
    } catch (e) { if (!gone.current) fail(`nogames didn't save the password for ${a.persona}.`, e, "Check it and try again."); }
  });
  return (
    <Dialog title={`Password for ${a.persona}`} icon="key" onClose={cancel} size="sm" footer={<>
      <Button variant="ghost" onClick={cancel}>Cancel</Button>
      <Button variant="primary" busy={busy} disabled={!pw} onClick={() => void save()}>{busy ? "Checking with Steam" : "Save"}</Button>
    </>}>
      <form className="stack" onSubmit={(e) => { e.preventDefault(); if (pw && !busy) void save(); }}>
        <p>nogames checks it with Steam and keeps it in Windows Credential Manager. After Steam signs {a.accountName} out, nogames signs it back in with this, and you don't type anything.</p>
        <TextField type="password" value={pw} onChange={setPw} placeholder={`Steam password for ${a.accountName}`} autoFocus disabled={busy} />
        {busy && <p className="hint" role="status">Steam is checking the password. If Steam Guard wants a code, it asks next. Cancel stops the check.</p>}
      </form>
    </Dialog>
  );
}

function guardText(g: SteamGuard) {
  const has = (k: string) => g.kinds.includes(k);
  if (has("approve")) return has("code") ? "Approve the sign-in in the Steam app on your phone, or type the code it shows." : "Approve the sign-in in the Steam app on your phone.";
  if (has("code")) return "Type the code from the Steam app on your phone.";
  if (has("email")) return "Type the code Steam just emailed you.";
  if (has("email-link")) return "Open the link in the email Steam just sent you.";
  return "Steam wants you to confirm this sign-in.";
}

/** Steam Guard's step of a sign-in nogames makes with a saved password. It goes once Steam takes the sign-in; Cancel
 * drops the sign-in at once. */
function SteamGuardDialog() {
  const g = steamGuard.use();
  const [code, setCode] = useState("");
  const [sent, setSent] = useState(false);
  useEffect(() => {
    setSent(false);
    if (!g || g.wrong) setCode("");
  }, [g]);
  if (!g) return null;
  const typed = g.kinds.includes("email") || g.kinds.includes("code");
  const cancel = () => {
    steamGuard.set(null);
    void api.steamSwitchStop().catch(() => {});
  };
  const send = () => {
    if (!code.trim() || sent) return;
    setSent(true);
    void api.steamGuardCode(code.trim()).catch((e) => { setSent(false); fail("Steam didn't get the code.", e); });
  };
  return (
    <Dialog title={`Steam Guard for ${g.persona}`} icon="shield" onClose={cancel} size="sm" footer={<>
      <Button variant="ghost" onClick={cancel}>Cancel</Button>
      {typed && <Button variant="primary" busy={sent} disabled={!code.trim()} onClick={send}>Sign in</Button>}
    </>}>
      <form className="stack" onSubmit={(e) => { e.preventDefault(); send(); }}>
        <p>{guardText(g)}</p>
        {g.wrong && <p className="hint">That code didn't work. Check it and try again.</p>}
        {typed && <TextField value={code} onChange={setCode} placeholder="Code" mono autoFocus />}
        {sent && <p className="hint" role="status">Steam is checking the code.</p>}
      </form>
    </Dialog>
  );
}

const KINDS = [
  { value: "cover", label: "Cover", hint: "The tall picture on the card (600 by 900 works best)" },
  { value: "hero", label: "Banner", hint: "The wide picture across the top of the game's page" },
  { value: "logo", label: "Logo", hint: "The title drawn over the banner (a PNG with a clear background)" },
  { value: "icon", label: "Icon", hint: "The small square in lists and the tray" },
] as const;

function ArtDialog({ id }: { id: string }) {
  const g = library.use()?.games.find((x) => x.id === id);
  const [kind, setKind] = useState<(typeof KINDS)[number]["value"]>("cover");
  const [url, setUrl] = useState("");
  const [busy, run] = useBusy();
  // which button started the job, so that one spins
  const [doing, setDoing] = useState("");
  if (!g) return null;
  const job = (which: string, f: () => Promise<void>) => { setDoing(which); return run(f).finally(() => setDoing("")); };
  const word = KINDS.find((k) => k.value === kind)!.label.toLowerCase();
  const set = (from: string, which: string) => job(which, async () => {
    try { await api.setArt(g.id, kind, from); setUrl(""); toast(`The new ${word} is on.`, "info"); }
    catch (e) { fail(`nogames couldn't use that picture as the ${word}.`, e, "Try a PNG, JPG, or WebP file, or another address."); }
  });
  const reset = (all: boolean) => job(all ? "all" : "one", async () => {
    try {
      await api.resetArt(g.id, all ? undefined : kind);
      toast(all ? `nogames is looking for every picture for ${displayName(g)} again. They show up as they arrive.` : `Back to the ${word} nogames found.`, "info");
    } catch (e) { fail(all ? "nogames couldn't look for the pictures again." : `The ${word} didn't change back.`, e); }
  });
  const fromFile = async () => {
    const f = await pickFile({ multiple: false, filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "webp", "gif"] }] });
    if (typeof f === "string") await set(f, "file");
  };
  const info = KINDS.find((k) => k.value === kind)!;
  const custom = !!g.user.art[kind];
  return (
    <Dialog title={`Art for ${displayName(g)}`} icon="image" onClose={closeDialog} size="lg" footer={<Button variant="primary" onClick={closeDialog}>Done</Button>}>
      <div className="art-edit">
        <Segmented value={kind} onChange={setKind} options={KINDS.map((k) => ({ value: k.value, label: k.label }))} label="Which picture" />
        <div className={`art-edit-pic art-${kind}`}>
          <LazyImg key={`${kind}-${g.artRev}`} src={artUrl(kind, g.id, g.artRev)} alt="" fallback={<span className="art-edit-none">No {info.label.toLowerCase()} yet</span>} />
        </div>
        <p className="hint">{info.hint}. {custom ? "This one is yours." : "nogames found this one by itself."}</p>
        <div className="art-edit-row">
          <Button icon="folder" busy={doing === "file"} disabled={busy} onClick={() => void fromFile()}>Pick a file</Button>
          <form className="art-edit-url" onSubmit={(e) => { e.preventDefault(); if (url.trim()) void set(url.trim(), "url"); }}>
            <TextField value={url} onChange={setUrl} placeholder="Or paste a picture's web address" />
            <Button type="submit" busy={doing === "url"} disabled={!url.trim() || busy} title={url.trim() ? undefined : "Paste a picture's address first"}>{doing === "url" ? "Downloading it" : "Use"}</Button>
          </form>
        </div>
        <div className="art-edit-row">
          <Button variant="ghost" icon="undo" busy={doing === "one"} disabled={!custom || busy} onClick={() => void reset(false)}
            title={custom ? "Goes back to the picture nogames finds by itself" : "This one is already the picture nogames found"}>Use the one it found</Button>
          <Button variant="ghost" icon="refresh" busy={doing === "all"} disabled={busy} onClick={() => void reset(true)}
            title="Forgets every picture for this game, yours too, and looks for them again">Look for all of them again</Button>
        </div>
      </div>
    </Dialog>
  );
}

function CollectionsDialog({ id }: { id: string }) {
  const lib = library.use();
  const g = lib?.games.find((x) => x.id === id);
  const [name, setName] = useState("");
  if (!g || !lib) return null;
  const all = [...new Set([...lib.collections, ...g.user.collections])];
  const toggle = (c: string, on: boolean) => void setUser(g, { collections: on ? [...g.user.collections, c] : g.user.collections.filter((x) => x !== c) });
  return (
    <Dialog title={`Collections for ${displayName(g)}`} icon="layers" onClose={closeDialog} size="sm" footer={<Button variant="primary" onClick={closeDialog}>Done</Button>}>
      <div className="stack">
        {all.length === 0 && <p className="hint">No collections yet. Make one below, like "Co-op" or "Gacha".</p>}
        {all.map((c) => <Checkbox key={c} checked={g.user.collections.includes(c)} onChange={(v) => toggle(c, v)} label={c} />)}
        <form className="row-form" onSubmit={(e) => { e.preventDefault(); const n = name.trim(); if (n && !g.user.collections.includes(n)) { toggle(n, true); setName(""); } }}>
          <TextField value={name} onChange={setName} placeholder="New collection" />
          <Button type="submit" icon="plus" disabled={!name.trim()}>Add</Button>
        </form>
      </div>
    </Dialog>
  );
}

/** Which way Play starts a game (VR or desktop, with or without mods) and the launch options it gets. Done keeps
 * them; Play keeps them and starts it. */
function LaunchDialog({ id }: { id: string }) {
  const lib = library.use();
  const g = lib?.games.find((x) => x.id === id);
  const [args, setArgs] = useState(g?.user.args ?? "");
  if (!g) return null;
  const ways = playWays(g);
  const way = defaultWay(g);
  const vr = g.extras.find((e) => e.id === way.id)?.tag === "VR";
  const save = () => (args.trim() !== g.user.args ? setUser(g, { args: args.trim() }) : Promise.resolve());
  const done = () => { void save(); closeDialog(); };
  const start = async () => { await save(); closeDialog(); void play(g); };
  const hint = g.source === "steam"
    ? g.steamArgs ? <>Steam adds its own first: <code>{g.steamArgs}</code></> : "Added to any you set in Steam."
    : "Added after the program's own.";
  return (
    <Dialog title={`Start ${displayName(g)}`} icon="sliders" onClose={done} size="sm" footer={<>
      <Button variant="ghost" onClick={done}>Done</Button>
      {g.installed && <Button variant="primary" icon="play" onClick={() => void start()}>Play</Button>}
    </>}>
      <div className="stack">
        {ways.length > 1 && (
          <Row label="Play starts it">
            <Select value={way.id} onChange={(v) => void setUser(g, { playDefault: v })} options={ways.map((w) => ({ value: w.id, label: w.label }))} />
          </Row>
        )}
        <TextField label="Launch options" value={args} onChange={setArgs} placeholder="-dx11 -skipintro" mono autoFocus
          hint={!vr ? hint : g.steamArgs ? <>Steam's VR mode only takes the ones set in Steam: <code>{g.steamArgs}</code></> : "Steam's VR mode only takes options set in Steam."} />
      </div>
    </Dialog>
  );
}

/** Shortcuts and programs Lobby found that aren't in the library yet, and a way to add any program by hand. */
function AddGamesDialog() {
  const [list, setList] = useState<Candidate[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, run] = useBusy();
  // games taken off the list, to put back with one press
  const [removed, setRemoved] = useState<Removed[]>([]);
  const [restoring, setRestoring] = useState("");
  useEffect(() => { void api.removed().then(setRemoved).catch(() => setRemoved([])); }, []);
  const restore = async (r: Removed) => {
    setRestoring(r.id);
    try { await api.restoreGame(r.id); setRemoved((l) => l.filter((x) => x.id !== r.id)); toast(`${r.name} is back on the list.`, "info"); }
    catch (e) { fail(`${r.name} didn't come back.`, e); }
    setRestoring("");
  };
  const removedList = removed.length > 0 && (
    <section className="cand-group">
      <h3 className="cand-h">Removed</h3>
      {removed.map((r) => (
        <div key={r.id} className="cand" title={r.target}>
          <span className="cand-ico"><LazyImg src={artUrl("icon", r.id)} alt="" fallback={<Icon name={r.kind === "app" ? "window" : "controller"} />} /></span>
          <span className="cand-t">{r.name}</span>
          <span className="cand-s">{r.target.split(/[\\/]/).slice(-2).join("\\")}</span>
          <Button size="sm" busy={restoring === r.id} onClick={() => void restore(r)}>Add back</Button>
        </div>
      ))}
    </section>
  );
  useEffect(() => {
    void api.candidates().then((c) => { setList(c); setPicked(new Set(c.filter((x) => x.suggested).map((x) => x.id))); })
      .catch((e) => { setList([]); fail("nogames couldn't read your shortcuts.", e, "You can still add a program by hand."); });
  }, []);
  const groups = useMemo(() => {
    const m = new Map<string, Candidate[]>();
    for (const c of list ?? []) m.set(c.from, [...(m.get(c.from) ?? []), c]);
    return [...m.entries()];
  }, [list]);
  const flip = (id: string, on: boolean) => setPicked((p) => { const n = new Set(p); if (on) n.add(id); else n.delete(id); return n; });
  const browse = async () => {
    const f = await pickFile({ multiple: false, filters: [{ name: "Programs and shortcuts", extensions: ["exe", "lnk", "url", "bat", "cmd"] }] });
    if (typeof f !== "string") return;
    const name = f.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, "");
    try { await api.addGame(f); toast(`Added ${name}. It's in the library now.`, "info"); closeDialog(); } catch (e) { fail(`${name} wasn't added.`, e); }
  };
  const save = () => run(async () => {
    const ids = [...picked];
    const skip = (list ?? []).filter((c) => !picked.has(c.id)).map((c) => c.id);
    try {
      await api.addCandidates(ids, skip);
      closeDialog();
      if (ids.length) toast(`Added ${ids.length} to the library. They show up once nogames has read them.`, "info");
      else if (skip.length) toast(`Nothing added. nogames won't offer ${skip.length === 1 ? "that one" : `those ${skip.length}`} again.`, "info");
    } catch (e) { fail("Nothing was added.", e); }
  });
  return (
    <Dialog title="Add games" icon="plus" onClose={closeDialog} size="lg" footer={<>
      <Button variant="ghost" icon="folder" onClick={() => void browse()} className="me-auto">Add a program by hand</Button>
      <Button variant="ghost" onClick={closeDialog}>Cancel</Button>
      <Button variant="primary" busy={busy} disabled={!list} title={list ? undefined : "Still reading your shortcuts"} onClick={() => void save()}>{picked.size ? `Add ${picked.size}` : "Save"}</Button>
    </>}>
      {list === null ? <div className="center-wait"><Spinner /> Reading your desktop, Start menu, and game folders</div>
        : list.length === 0 ? <><Empty icon="check" title="Nothing new">Every game shortcut nogames found is in the library. Add a program by hand, or add a folder of games in Settings.</Empty>{removedList && <div className="cand-list">{removedList}</div>}</>
        : (
          <div className="cand-list">
            <p className="hint">Ticked ones go in the library. The rest won't be offered again (you can still add them by hand).</p>
            {removedList}
            {groups.map(([from, items]) => (
              <section key={from} className="cand-group">
                <h3 className="cand-h">{from}</h3>
                {items.map((c) => (
                  <label key={c.id} className="cand" title={`${c.target} ${c.args}`.trim()}>
                    <input type="checkbox" checked={picked.has(c.id)} onChange={(e) => flip(c.id, e.target.checked)} />
                    <span className="cand-ico"><LazyImg src={artUrl("icon", c.id)} alt="" fallback={<Icon name={c.kind === "app" ? "window" : "controller"} />} /></span>
                    <span className="cand-t">{c.name}</span>
                    <span className="cand-s">{c.target.split(/[\\/]/).slice(-2).join("\\")}</span>
                  </label>
                ))}
              </section>
            ))}
          </div>
        )}
    </Dialog>
  );
}

/** The first start: says what Lobby found, and offers the shortcuts it isn't sure about. */
export function Welcome({ onDone }: { onDone: () => void }) {
  const lib = library.use();
  const n = lib?.games.length ?? 0;
  const found = lib?.sources.filter((s) => s.found && s.games > 0) ?? [];
  return (
    <Dialog title="nogames" icon="controller" onClose={onDone} size="md" footer={<>
      <Button variant="ghost" onClick={() => { onDone(); addGames(); }}>Check the shortcuts it found</Button>
      <Button variant="primary" onClick={onDone}>Go to the library</Button>
    </>}>
      {n === 0 ? <div className="center-wait"><Spinner /> Looking through Steam, Epic, HoYoPlay, and the rest</div> : (
        <div className="stack">
          <p>Found {n} games and apps{found.length ? ` in ${found.map((s) => s.name).join(", ")}` : ""}.</p>
          <p className="hint">nogames stays in the tray and starts with Windows. Press Ctrl+Alt+G anywhere to bring it up. All of that can change in Settings.</p>
        </div>
      )}
    </Dialog>
  );
}

/** Play on a game with several builds (PC and VR) that is set to ask: one press picks and starts it. */
function ChooseWayDialog({ id }: { id: string }) {
  const g = library.use()?.games.find((x) => x.id === id);
  const close = () => choosing.set(null);
  if (!g) return null;
  const ways = playWays(g).filter((w) => w.id !== "ask");
  return (
    <Dialog title={`Start ${displayName(g)} in`} icon="play" onClose={close} size="sm" footer={<Button variant="ghost" onClick={close}>Cancel</Button>}>
      <div className="stack">
        {ways.map((w, i) => (
          <Button key={w.id} variant={i === 0 ? "primary" : "secondary"} size="lg" autoFocus={i === 0} title={w.title}
            onClick={() => { close(); void play(g, { via: w.id || "plain" }); }}>{w.label}</Button>
        ))}
        <p className="hint">To stop being asked, open the arrow beside Play and pick one under "Play button starts".</p>
      </div>
    </Dialog>
  );
}

/** Installing an Epic game through legendary: what it downloads and takes, and the folder it goes in. */
function EpicInstallDialog({ id }: { id: string }) {
  const lib = library.use();
  const g = lib?.games.find((x) => x.id === id);
  const [info, setInfo] = useState<EpicInstallInfo | null>(null);
  const [failed, setFailed] = useState(false);
  const [dir, setDir] = useState("");
  const [free, setFree] = useState<number | null>(null);
  const [busy, run] = useBusy();
  const close = () => installing.set(null);
  useEffect(() => {
    // without Epic's answer it still installs, into the usual folder unless you pick one
    void api.epicInstallInfo(id).then((i) => { setInfo(i); setDir((d) => d || i.dir); }).catch(() => setFailed(true));
  }, [id]);
  useEffect(() => {
    if (!dir) return;
    let live = true;
    void api.diskFree(dir).then((n) => { if (live) setFree(n); }).catch(() => { if (live) setFree(null); });
    return () => { live = false; };
  }, [dir]);
  if (!g) return null;
  const pick = async () => {
    const d = await pickFile({ directory: true, defaultPath: dir || undefined, title: "Where Epic games go" });
    if (typeof d === "string") setDir(d);
  };
  const short = info?.disk != null && free != null && info.disk > free;
  const start = () => run(async () => {
    try { toast(await api.epicInstall(id, dir), "info"); close(); } catch (e) { fail(`legendary didn't start installing ${displayName(g)}.`, e); }
  });
  const size = failed ? `Epic didn't say how big it is. Pick a folder on a drive with room and it installs all the same.`
    : !info ? null
    : info.download != null && info.disk != null ? `It downloads ${formatBytes(info.download)} and takes ${formatBytes(info.disk)} once installed.`
    : "Epic didn't say how big it is.";
  return (
    <Dialog title={`Install ${displayName(g)}`} icon="install" onClose={close} size="sm" footer={<>
      <Button variant="ghost" onClick={close}>Cancel</Button>
      <Button variant="primary" icon="install" busy={busy} disabled={!dir || short} onClick={() => void start()} autoFocus
        title={short ? "Not enough room in that folder. Pick another drive" : !dir ? "Pick a folder first" : undefined}>{busy ? "Handing it to legendary" : "Install"}</Button>
    </>}>
      <div className="stack">
        <p>{size ?? <><Spinner /> Asking Epic how big it is</>}</p>
        <Row label="Folder" hint={free == null ? undefined : short ? `Only ${formatBytes(free)} free there. Pick another drive.` : `${formatBytes(free)} free there. The game gets a folder of its own inside.`}>
          <span className="pick-dir">
            <span className="mono" title={dir}>{dir || (failed ? "Pick a folder" : "Asking Epic")}</span>
            <Button size="sm" icon="folder" onClick={() => void pick()}>Change</Button>
          </span>
        </Row>
      </div>
    </Dialog>
  );
}
