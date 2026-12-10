// The companion browser's bar: the game's pages as tabs, Back, Forward, Reload, and a box for another address. It is
// this same page in a thin web view (labelled browser-bar) above the tab that shows (src-tauri/src/browser.rs).
import { useEffect, useRef, useState } from "react";
import { api, on, type BrowserState } from "../lib/api";
import { Icon } from "../ui/Icon";
import { useStripScroll } from "../ui/stripScroll";

const host = (u: string) => { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return u; } };

export function BrowserBar() {
  const [s, setS] = useState<BrowserState | null>(null);
  const [adding, setAdding] = useState(false);
  const [url, setUrl] = useState("");
  const strip = useRef<HTMLDivElement>(null);
  useStripScroll(strip);
  useEffect(() => {
    void api.browserState().then(setS).catch(() => {});
    return on<BrowserState>("browser", setS);
  }, []);
  const go = (e: React.FormEvent) => { e.preventDefault(); if (url.trim()) void api.browserAdd(url.trim()); setUrl(""); setAdding(false); };
  return (
    <div className="bbar">
      <span className="bbar-nav">
        <button type="button" className="tb-k" title="Back" aria-label="Back" onClick={() => void api.browserNav("back")}><Icon name="left" /></button>
        <button type="button" className="tb-k" title="Forward" aria-label="Forward" onClick={() => void api.browserNav("forward")}><Icon name="right" /></button>
        <button type="button" className="tb-k" title="Reload" aria-label="Reload" onClick={() => void api.browserNav("reload")}><Icon name="refresh" /></button>
      </span>
      <div className="bbar-tabs" role="tablist" ref={strip}>
        {s?.tabs.map((t, i) => (
          <div key={t.label} role="tab" aria-selected={i === s.active} className={`btab${i === s.active ? " on" : ""}`} title={`${t.title || host(t.url)}\n${t.url}`}
            onClick={() => void api.browserTab(i)} onAuxClick={(e) => { if (e.button === 1) void api.browserClose(i); }}>
            {t.loading ? <span className="spin" aria-hidden="true" /> : <Icon name="web" />}
            <span className="btab-t">{t.title || host(t.url)}</span>
            <button type="button" className="btab-x" aria-label="Close tab" title="Close tab (middle-click)" onClick={(e) => { e.stopPropagation(); void api.browserClose(i); }}><Icon name="x" /></button>
          </div>
        ))}
        {adding ? (
          <form className="bbar-add" onSubmit={go}>
            <input autoFocus value={url} onChange={(e) => setUrl(e.target.value)} placeholder="Address" onBlur={() => !url && setAdding(false)} onKeyDown={(e) => e.key === "Escape" && setAdding(false)} />
          </form>
        ) : <button type="button" className="tb-k" title="New tab" aria-label="New tab" onClick={() => setAdding(true)}><Icon name="plus" /></button>}
      </div>
      <span className="bbar-game">{s?.gameName}</span>
      <button type="button" className="tb-k" title="Open this page in your own browser" aria-label="Open in your browser" onClick={() => void api.browserNav("external")}><Icon name="external" /></button>
    </div>
  );
}
