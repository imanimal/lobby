// Decoration only: the drifting wall of ghost type behind New Eridu. It's aria-hidden and ignores the pointer.
import { memo } from "react";

const BLOCKS = ["dots", "hatch", "ring", "bars", "plain"] as const;

/** Rows of huge words (the names of games played lately) and textured blocks that drift sideways, tilted. */
export const Backdrop = memo(function Backdrop({ names }: { names: string[] }) {
  const words = [...names.slice(0, 6).map((n) => n.toUpperCase()), "LOBBY", "PLAY", "LIBRARY", "CONTINUE"];
  const rows = [0, 1, 2, 3, 4, 5].map((r) => {
    const items: Array<{ w?: string; b?: string }> = [];
    for (let i = 0; i < 4; i++) {
      items.push({ w: words[(r * 3 + i * 2) % words.length] });
      items.push({ b: BLOCKS[(r + i) % BLOCKS.length] });
      if ((r + i) % 2 === 0) items.push({ b: BLOCKS[(r * 2 + i + 2) % BLOCKS.length] });
    }
    return items;
  });
  return (
    <div className="backdrop" aria-hidden="true">
      <div className="backdrop-wall">
        {rows.map((items, r) => (
          <div className={`backdrop-row${r % 2 ? " rev" : ""}`} key={r}>
            {[0, 1].map((copy) => (
              <div className="backdrop-run" key={copy}>
                {items.map((it, i) => (it.w ? <span className="bd-w" key={i}>{it.w}</span> : <span className={`bd-b bd-${it.b}`} key={i} />))}
              </div>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
});
