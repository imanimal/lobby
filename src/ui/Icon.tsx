import { ICONS, NUDGE, SOLID, type IconName } from "./icons";

export type { IconName } from "./icons";

/** Extra line in px for an icon drawn `size` px wide. Phosphor's own line is size/16 px, which looks faint next to text
 * when small, so this tops it up to about 1.2 px at 14 px and 1.35 px at 16 px. Big icons get nothing extra. */
const addFor = (size: number) => Math.max(0, (size <= 14 ? 1.2 : size < 22 ? 1.35 : 1.7) - size / 16);

/** An outline icon in the current text colour. `size` is in px (default 1.15em via CSS when omitted). Icons with a
 * SOLID glyph turn solid where CSS sets --i-solid: 1 (the `fill` class does): a liked heart, the Play button. */
export function Icon({ name, size, className = "", title }: { name: IconName; size?: number; className?: string; title?: string }) {
  const solid = SOLID[name];
  return (
    <svg className={`i${solid ? " has-solid" : ""} ${className}`.trim()} viewBox="0 0 256 256" aria-hidden={title ? undefined : true}
      role={title ? "img" : undefined}
      style={size ? ({ width: size, height: size, "--i-add": `${addFor(size).toFixed(2)}px` } as React.CSSProperties) : undefined}>
      {title && <title>{title}</title>}
      <path className="i-o" d={ICONS[name]} transform={NUDGE[name]} vectorEffect="non-scaling-stroke" />
      {solid && <path className="i-f" d={solid} transform={NUDGE[name]} vectorEffect="non-scaling-stroke" />}
    </svg>
  );
}
