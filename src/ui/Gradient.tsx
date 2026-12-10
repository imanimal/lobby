// The moving gradient behind the Lobby theme (ShaderGradient on three.js), loaded only when it shows. It draws at
// half resolution and 30 frames a second (a soft gradient looks the same and costs a quarter), and draws nothing
// while `still`. Time carries on from where it stopped, so it never jumps when it starts again.
import { useEffect, useRef, useState } from "react";
import { Canvas, useThree } from "@react-three/fiber";
import { ShaderGradient } from "@shadergradient/react";
import * as THREE from "three";
import type { Palette } from "../lib/palette";

// newer three.js dropped these chunks; ShaderGradient's shaders still include them
Object.assign(THREE.ShaderChunk, { uv2_pars_vertex: "", uv2_vertex: "", uv2_pars_fragment: "", encodings_fragment: "" });

/** Asks for a frame 30 times a second while `on`, and one frame whenever `kick` changes. */
function Pace({ on, kick }: { on: boolean; kick: string }) {
  const invalidate = useThree((s) => s.invalidate);
  useEffect(() => {
    if (!on) return;
    let raf = 0, last = 0;
    const tick = (t: number) => {
      if (t - last >= 32) { last = t; invalidate(); }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [on, invalidate]);
  useEffect(() => { invalidate(); }, [kick, invalidate]);
  return null;
}

export default function Gradient({ pal, still, onLost }: { pal: Palette; still: boolean; onLost: () => void }) {
  // seconds of movement so far; ShaderGradient restarts its clock from rangeStart each time it starts moving
  const [from, setFrom] = useState(0);
  const since = useRef(performance.now());
  useEffect(() => {
    if (still) setFrom((f) => f + (performance.now() - since.current) / 1000);
    else since.current = performance.now();
  }, [still]);
  return (
    <Canvas className="stage-gl" dpr={0.5} camera={{ fov: 45 }} linear flat frameloop="demand" resize={{ offsetSize: true }}
      gl={{ antialias: false, powerPreference: "low-power", alpha: false, stencil: false, depth: true }}
      onCreated={({ gl }) => gl.domElement.addEventListener("webglcontextlost", (e) => { e.preventDefault(); onLost(); })}
      style={{ position: "absolute", inset: 0, pointerEvents: "none" }}>
      <Pace on={!still} kick={`${pal.base}${pal.vivid}${pal.soft}`} />
      <ShaderGradient control="props" type="waterPlane" animate={still ? "off" : "on"} range="enabled" rangeStart={from} rangeEnd={1e9}
        uSpeed={0.07} uStrength={2.2} uDensity={1.3} uFrequency={5.5} uAmplitude={1}
        positionX={-0.6} positionY={0} positionZ={0} rotationX={0} rotationY={10} rotationZ={50}
        color1={pal.base} color2={pal.vivid} color3={pal.soft} reflection={0.1}
        cAzimuthAngle={180} cPolarAngle={90} cDistance={3.4} cameraZoom={1} lightType="3d" brightness={1.1} grain="off" />
    </Canvas>
  );
}
