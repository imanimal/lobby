// A picture that loads when it nears the screen and fades in once it has. `fallback` shows while it loads and when
// it can't (a missing cover shows the game's name instead of a broken image).
import { useEffect, useState, type ImgHTMLAttributes, type ReactNode } from "react";

type Props = ImgHTMLAttributes<HTMLImageElement> & { fallback?: ReactNode };

export function LazyImg({ src, fallback, onLoad, onError, className, ...rest }: Props) {
  const [state, setState] = useState<"wait" | "ok" | "bad">("wait");
  useEffect(() => setState("wait"), [src]);
  if (!src || state === "bad") return <>{fallback ?? null}</>;
  return (
    <>
      {state === "wait" && fallback}
      <img
        {...rest}
        src={src}
        className={className}
        loading="lazy"
        decoding="async"
        draggable={false}
        data-loading={state === "wait" ? "" : undefined}
        style={state === "wait" && fallback ? { position: "absolute", opacity: 0 } : rest.style}
        onLoad={(e) => { setState("ok"); onLoad?.(e); }}
        onError={(e) => { setState("bad"); onError?.(e); }}
      />
    </>
  );
}
