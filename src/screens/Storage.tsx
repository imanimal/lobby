// Storage: one row per drive with its space as a single bar, then caches to clear (only when there are some), then
// every installed game in one list with room for its whole name, sorted by size, last played or name. A row's "…"
// button opens the same menu as right-click. Launcher data that can't be cleared (Workshop items) sits folded at the end.
import { useEffect, useMemo, useState, type CSSProperties } from "react";
import { api, displayName, sourceName, type Game, type Storage as StorageData } from "../lib/api";
import { fail, useLibrary } from "../lib/store";
import { openGame } from "../ui/transition";
import { Button, Checkbox, Chip, Confirm, IconButton, Spinner, formatBytes, timeAgo } from "../ui/kit";
import { GameArt } from "../ui/GameArt";
import { menuHandler, openMenu } from "../ui/ContextMenu";
import { toast } from "../ui/toast";
import { gameMenu } from "./menus";

let cached: StorageData | null = null;

type Sort = "size" | "played" | "name";
const SORTS: { id: Sort; label: string }[] = [{ id: "size", label: "Size" }, { id: "played", label: "Last played" }, { id: "name", label: "Name" }];
const BY: Record<Sort, (a: Game, b: Game) => number> = {
  size: (a, b) => (b.size ?? 0) - (a.size ?? 0),
  played: (a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0),
  name: (a, b) => displayName(a).localeCompare(displayName(b)),
};
const letter = (root: string) => root.replace("\\", "");
const openFolder = (path: string) => void api.openPath(path).then(() => toast("Opened the folder.", "info"), (e) => fail("That folder didn't open.", e));

export function Storage() {
  const lib = useLibrary();
  const [data, setData] = useState<StorageData | null>(cached);
  const [busy, setBusy] = useState(false);
  const [drive, setDrive] = useState("");
  const [sort, setSort] = useState<Sort>("size");
  // caches start ticked; this holds the ones unticked
  const [skip, setSkip] = useState<Set<string>>(new Set());
  const [ask, setAsk] = useState(false);
  /** `asked`: the user pressed Measure again, so the end gets a toast even when no number moved. */
  const load = async (asked = false) => {
    setBusy(true);
    try {
      cached = await api.storage();
      setData(cached);
      if (asked) toast("Measured every drive and cache again. The sizes below are current.", "info");
    } catch (e) { fail(cached ? "nogames couldn't measure the drives again, so these sizes are from before." : "nogames couldn't measure the drives.", e); }
    setBusy(false);
  };
  useEffect(() => { void load(); }, []);

  const games = useMemo(() => (lib?.games ?? [])
    .filter((g) => g.installed && g.size && (!drive || (g.installDir ?? "").toUpperCase().startsWith(drive)))
    .sort(BY[sort]), [lib, drive, sort]);
  const top = Math.max(1, ...games.map((g) => g.size ?? 0));
  const caches = (data?.extras ?? []).filter((e) => e.clearable);
  const kept = (data?.extras ?? []).filter((e) => !e.clearable);
  const picked = caches.filter((e) => !skip.has(e.id));
  const pickedBytes = picked.reduce((a, e) => a + e.bytes, 0);
  const keptBytes = kept.reduce((a, e) => a + e.bytes, 0);

  const clear = async () => {
    let freed = 0;
    const failed: string[] = [];
    for (const e of picked) {
      setClearing(e.label);
      try { freed += await api.clearStorage(e.path); } catch (x) { failed.push(e.label); fail(`${e.label} wasn't cleared.`, x, "A launcher may be using it. Close it and try again."); }
    }
    setClearing("");
    if (freed) toast(`Freed ${formatBytes(freed)}.${failed.length ? ` ${failed.length} of them stayed, as the other message says.` : ""}`, "info");
    else if (!failed.length) toast("Those caches were already empty, so nothing was freed.", "info");
    await load();
  };
  const [clearing, setClearing] = useState("");

  return (
    <div className="page storage">
      <div className="page-sub page-sub-row">
        <p>Where your games sit and what they take.</p>
        <Button icon="refresh" busy={busy} onClick={() => void load(true)}>{busy ? "Measuring drives" : "Measure again"}</Button>
      </div>
      {!data ? <div className="center-wait"><Spinner /> Measuring drives, game folders, and caches</div> : (
        <>
          <section className="drives" aria-label="Drives">
            {data.drives.map((d) => {
              const other = Math.max(0, d.total - d.free - d.games);
              const pc = (n: number) => `${(n / Math.max(1, d.total)) * 100}%`;
              const low = d.free / Math.max(1, d.total) < 0.08;
              const on = drive === d.root;
              return (
                <button key={d.root} type="button" className={`drive${on ? " on" : ""}${low ? " low" : ""}`} aria-pressed={on} onClick={() => setDrive(on ? "" : d.root)}
                  title={on ? "Show games on every drive" : `Show only the games on ${letter(d.root)}`}>
                  <span className="drive-h">
                    <span className="drive-t">{letter(d.root)}</span>
                    <span className="drive-l">{d.label || (d.removable ? "Removable drive" : "Local disk")}</span>
                    <span className="drive-free">{formatBytes(d.free)} free of {formatBytes(d.total)}</span>
                  </span>
                  <span className="drive-bar" aria-hidden="true">
                    <span className="drive-g" style={{ width: pc(d.games) }} />
                    <span className="drive-o" style={{ width: pc(other) }} />
                  </span>
                  <span className="drive-k"><i className="k-g" />Games {formatBytes(d.games)}<i className="k-o" />Everything else {formatBytes(other)}</span>
                </button>
              );
            })}
          </section>

          {caches.length > 0 && (
            <section className="st-sec st-free">
              <header className="st-h">
                <h3>Free up space</h3>
                <Button variant="primary" icon="trash" disabled={!picked.length} onClick={() => setAsk(true)}
                  title={picked.length ? undefined : "Tick a cache below first"}>Clear {formatBytes(pickedBytes)}</Button>
              </header>
              <p className="st-note">Caches the launchers build again when they need them.</p>
              <ul className="st-xd">
                {caches.map((e) => (
                  <li key={e.id} className="xd-row">
                    <Checkbox checked={!skip.has(e.id)} label={<span className="xd-t" title={e.path}>{e.label}</span>}
                      onChange={(v) => setSkip((s) => { const n = new Set(s); if (v) n.delete(e.id); else n.add(e.id); return n; })} />
                    <span className="xd-n">{formatBytes(e.bytes)}</span>
                    <IconButton size="sm" icon="folder" label="Open the folder" onClick={() => openFolder(e.path)} />
                  </li>
                ))}
              </ul>
            </section>
          )}

          <section className="st-sec">
            <header className="st-h">
              <h3>{drive ? `Games on ${letter(drive)}` : "Games"}<span className="st-count">{games.length}</span></h3>
              <div className="st-sort" role="group" aria-label="Sort by">
                {SORTS.map((s) => <Chip key={s.id} on={sort === s.id} onClick={() => setSort(s.id)}>{s.label}</Chip>)}
              </div>
            </header>
            <ul className="size-list">
              {games.map((g) => {
                const name = displayName(g);
                return (
                  <li key={g.id} className="size-row" style={{ "--w": `${((g.size ?? 0) / top) * 100}%` } as CSSProperties} onContextMenu={menuHandler(() => gameMenu(g))}>
                    <span className="size-ico"><GameArt g={g} kind="icon" /></span>
                    <span className="size-main">
                      <button type="button" className="size-t linkish" title={name} onClick={() => openGame(g)}>{name}</button>
                      <span className="size-s">{sourceName(g.source)} on {(g.installDir ?? "").slice(0, 2).toUpperCase()} · {g.lastPlayed ? `played ${timeAgo(g.lastPlayed)}` : "never played"}</span>
                    </span>
                    <span className="size-bar" aria-hidden="true" />
                    <span className="size-n">{formatBytes(g.size ?? 0)}</span>
                    <IconButton size="sm" icon="more" label={`More for ${name}`} onClick={(e) => openMenu(e.currentTarget, gameMenu(g))} />
                  </li>
                );
              })}
            </ul>
          </section>

          {kept.length > 0 && (
            <details className="st-sec st-kept">
              <summary className="st-h"><h3>Other launcher data<span className="st-count">{formatBytes(keptBytes)}</span></h3></summary>
              <ul className="st-xd">
                {kept.map((e) => (
                  <li key={e.id} className="xd-row">
                    <span className="xd-t" title={e.path}>{e.group}: {e.label}</span>
                    <span className="xd-n">{formatBytes(e.bytes)}</span>
                    <IconButton size="sm" icon="folder" label="Open the folder" onClick={() => openFolder(e.path)} />
                  </li>
                ))}
              </ul>
            </details>
          )}
        </>
      )}
      {ask && (
        <Confirm title={`Clear ${formatBytes(pickedBytes)}?`} yes={`Clear ${formatBytes(pickedBytes)}`} danger onClose={() => setAsk(false)} onYes={clear}>
          <p>Empties {picked.map((e) => e.label).join(", ")}. The files are deleted, not moved to the Recycle Bin. The launchers build them again when they need them, which can make the next start of a game slower.</p>
          {clearing && <p className="hint" role="status">Deleting {clearing}.</p>}
        </Confirm>
      )}
    </div>
  );
}
