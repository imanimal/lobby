// A game's pictures from the art protocol, each with a stand-in drawn from its name while it loads or when there's none.
import type { CSSProperties } from "react";
import { artUrl, displayName, type Game } from "../lib/api";
import { LazyImg } from "./LazyImg";
import { Icon } from "./Icon";

/** A colour for a game with no art yet, the same every time for the same name. */
export function nameHue(name: string): number {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) % 360;
  return h;
}

function Stand({ g, kind }: { g: Game; kind: string }) {
  const name = displayName(g);
  return (
    <span className={`art-stand art-stand-${kind}`} style={{ "--hue": nameHue(name) } as CSSProperties} aria-hidden="true">
      {kind === "icon" ? <span className="art-stand-i">{name.replace(/[^A-Za-z0-9 ]/g, "").split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("").toUpperCase() || "?"}</span>
        : kind === "cover" ? <span className="art-stand-t">{name}</span> : null}
    </span>
  );
}

export function GameArt({ g, kind, className }: { g: Game; kind: "cover" | "hero" | "logo" | "header" | "icon"; className?: string }) {
  return (
    <LazyImg key={`${g.id}-${kind}-${g.artRev}`} className={className} src={artUrl(kind, g.id, g.artRev)} alt=""
      fallback={kind === "logo" ? <span className="art-logo-t">{displayName(g)}</span> : <Stand g={g} kind={kind} />} />
  );
}

/** The note over a picture while another one is held over it. */
export function DropNote({ on, word }: { on: boolean; word: string }) {
  return <span className={`drop-note${on ? " on" : ""}`} aria-hidden="true"><Icon name="image" /><span>Drop for a new {word}</span></span>;
}
