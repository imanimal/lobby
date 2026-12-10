// Storage: each drive's space and how much of it is games, every game by size, and what launchers keep beside games
// (Steam's shader caches, Workshop items, web caches). Caches that the launcher makes again can be emptied here.
import { useEffect, useMemo, useState, type CSSProperties } from "react";
import { api, displayName, errorText, sourceName, type ExtraData, type Storage as StorageData } from "../lib/api";
import { act, go, useLibrary } from "../lib/store";
import { Button, Chip, Confirm, IconButton, PageHeader, Panel, Spinner, formatBytes } from "../ui/kit";
import { GameArt } from "../ui/GameArt";
import { openMenu } from "../ui/ContextMenu";
import { toast } from "../ui/toast";
import { gameMenu } from "./menus";

let cached: StorageData | null = null;

export function Storage() {
  const lib = useLibrary();
  const [data, setData] = useState<StorageData | null>(cached);
  const [busy, setBusy] = useState(false);
  const [drive, setDrive] = useState("");
  const [ask, setAsk] = useState<ExtraData | null>(null);
  const load = async () => {
    setBusy(true);
    try { cached = await api.storage(); setData(cached); } catch (e) { toast(errorText(e), true); }
    setBusy(false);
  };
  useEffect(() => { void load(); }, []);
  const games = useMemo(() => (lib?.games ?? []).filter((g) => g.installed && g.size && (!drive || (g.installDir ?? "").toUpperCase().startsWith(drive))).sort((a, b) => (b.size ?? 0) - (a.size ?? 0)), [lib, drive]);
  const top = games[0]?.size ?? 1;
  const groups = useMemo(() => {
    const m = new Map<string, ExtraData[]>();
    for (const e of data?.extras ?? []) m.set(e.group, [...(m.get(e.group) ?? []), e]);
    return [...m.entries()];
  }, [data]);
  const clear = async (e: ExtraData) => {
    try { const freed = await api.clearStorage(e.path); toast(`Freed ${formatBytes(freed)}.`, "info"); await load(); } catch (x) { toast(errorText(x), true); }
  };
  return (
    <div className="page">
      <PageHeader title="Storage" icon="database" sub="Where your games sit and what they take."
        actions={<Button icon="refresh" busy={busy} onClick={() => void load()}>{busy ? "Measuring" : "Measure again"}</Button>} />
      {!data ? <div className="center-wait"><Spinner /> Measuring drives, game folders, and caches</div> : (
        <>
          <div className="drives">
            {data.drives.map((d) => {
              const used = d.total - d.free;
              const other = Math.max(0, used - d.games);
              const pc = (n: number) => `${(n / Math.max(1, d.total)) * 100}%`;
              const low = d.free / Math.max(1, d.total) < 0.08;
              return (
                <button key={d.root} type="button" className={`drive${drive === d.root ? " on" : ""}${low ? " low" : ""}`} onClick={() => setDrive(drive === d.root ? "" : d.root)}
                  title={drive === d.root ? "Show games on every drive" : `Show only games on ${d.root}`}>
                  <span className="drive-h"><span className="drive-t">{d.root.replace("\\", "")}</span><span className="drive-l">{d.label || (d.removable ? "Removable" : "Local disk")}</span>
                    <span className="drive-free">{formatBytes(d.free)} free of {formatBytes(d.total)}</span></span>
                  <span className="drive-bar" aria-hidden="true">
                    <span className="drive-g" style={{ width: pc(d.games) }} />
                    <span className="drive-o" style={{ width: pc(other) }} />
                  </span>
                  <span className="drive-k"><i className="k-g" />Games {formatBytes(d.games)} · {d.gameIds.length}<i className="k-o" />Everything else {formatBytes(other)}</span>
                </button>
              );
            })}
          </div>
          <div className="gp-grid">
            <Panel title="Games by size" icon="controller" count={games.length}
              actions={drive && <Chip on onClick={() => setDrive("")} icon="x">{drive.replace("\\", "")}</Chip>}>
              <ul className="size-list">
                {games.map((g) => (
                  <li key={g.id} className="size-row" style={{ "--w": `${((g.size ?? 0) / top) * 100}%` } as CSSProperties}
                    onContextMenu={(e) => { e.preventDefault(); openMenu({ x: e.clientX, y: e.clientY }, gameMenu(g)); }}>
                    <span className="size-ico"><GameArt g={g} kind="icon" /></span>
                    <button type="button" className="size-t linkish" onClick={() => go({ view: "game", id: g.id })}>{displayName(g)}</button>
                    <span className="size-s">{sourceName(g.source)} · {(g.installDir ?? "").slice(0, 2)}</span>
                    <span className="size-n">{formatBytes(g.size ?? 0)}</span>
                    <span className="size-bar" aria-hidden="true" />
                    <span className="size-act">
                      {g.actions.includes("folder") && <IconButton size="sm" icon="folder" label="Open the folder" onClick={() => void act(g, "folder")} />}
                      {g.actions.includes("uninstall") ? <IconButton size="sm" icon="trash" label="Uninstall (Steam asks first)" onClick={() => void act(g, "uninstall")} />
                        : g.launcher && <IconButton size="sm" icon="external" label={`Uninstall it in ${g.launcher}`} onClick={() => void act(g, "launcher")} />}
                    </span>
                  </li>
                ))}
              </ul>
            </Panel>
            <div className="stack">
              {groups.map(([group, items]) => (
                <Panel key={group} title={`${group} · ${formatBytes(items.reduce((a, b) => a + b.bytes, 0))}`} icon={group.includes("Workshop") ? "puzzle" : "archive"}>
                  <ul className="extra-data">
                    {items.map((e) => (
                      <li key={e.id} className="xd-row">
                        <span className="xd-t" title={e.path}>{e.label}</span>
                        <span className="xd-n">{formatBytes(e.bytes)}</span>
                        <IconButton size="sm" icon="folder" label="Open the folder" onClick={() => void api.openPath(e.path)} />
                        {e.clearable && <Button size="sm" onClick={() => setAsk(e)} title="The launcher makes it again when it needs it">Clear</Button>}
                      </li>
                    ))}
                  </ul>
                </Panel>
              ))}
            </div>
          </div>
        </>
      )}
      {ask && (
        <Confirm title={`Clear ${ask.label}?`} yes={`Clear ${formatBytes(ask.bytes)}`} danger onClose={() => setAsk(null)} onYes={() => clear(ask)}>
          <p>Empties <span className="mono">{ask.path}</span>. The files are deleted, not moved to the Recycle Bin. The launcher builds them again when it needs them, which can make the next start of a game slower.</p>
        </Confirm>
      )}
    </div>
  );
}
