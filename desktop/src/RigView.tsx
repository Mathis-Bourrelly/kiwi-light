import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Simulator3D from "./Simulator3D";
import Rig2D from "./Rig2D";
import RigGrid from "./RigGrid";
import { formatKeyCode, Keymap, ShortcutEnabledMap } from "./keymap";
import { Engine, Pixel } from "./useEngine";

const VIEW_KEY = "kiwi-light.rigView";
const GLOW_KEY = "kiwi-light.glow";

/// What the bars show, read from the engine every frame while a view is on
/// screen and not otherwise.
function useFrame() {
  const [frame, setFrame] = useState<Pixel[]>([]);
  useEffect(() => {
    let cancelled = false;
    let handle = 0;
    async function tick() {
      if (cancelled) return;
      const next = await invoke<Pixel[]>("get_frame");
      if (cancelled) return;
      setFrame(next);
      handle = requestAnimationFrame(tick);
    }
    handle = requestAnimationFrame(tick);
    return () => {
      cancelled = true;
      cancelAnimationFrame(handle);
    };
  }, []);
  return frame;
}

interface Props {
  engine: Engine;
  keymap: Keymap;
  shortcutEnabled: ShortcutEnabledMap;
  /// The Setup page arranges the bars; elsewhere they only show.
  editable: boolean;
}

/// The rig as it lights up: in 3D, flat in 2D, or as a grid of pixels.
export default function RigView({ engine, keymap, shortcutEnabled, editable }: Props) {
  const { patch, barLayout, selectedBar, setSelectedBar } = engine;
  const frame = useFrame();
  const [view, setViewState] = useState<"2d" | "grid" | "3d">(() => {
    const saved = localStorage.getItem(VIEW_KEY);
    return saved === "2d" || saved === "grid" ? saved : "3d";
  });
  const [glow, setGlowState] = useState(() => {
    const saved = Number(localStorage.getItem(GLOW_KEY));
    return Number.isFinite(saved) && localStorage.getItem(GLOW_KEY) !== null ? saved : 0.9;
  });
  const [snapping, setSnapping] = useState(true);
  const [pixelZoom, setPixelZoom] = useState(10);

  function setView(next: "2d" | "grid" | "3d") {
    setViewState(next);
    localStorage.setItem(VIEW_KEY, next);
  }

  function setGlow(next: number) {
    setGlowState(next);
    localStorage.setItem(GLOW_KEY, String(next));
  }

  const rotateKeys = [
    shortcutEnabled.rotateCameraLeft && formatKeyCode(keymap.rotateCameraLeft),
    shortcutEnabled.rotateCameraRight && formatKeyCode(keymap.rotateCameraRight),
    shortcutEnabled.rotateCameraUp && formatKeyCode(keymap.rotateCameraUp),
    shortcutEnabled.rotateCameraDown && formatKeyCode(keymap.rotateCameraDown),
  ].filter((label): label is string => Boolean(label));
  const rotateHint = [
    rotateKeys.length > 0 && `${rotateKeys.join("/")} = rotate camera`,
    editable && shortcutEnabled.rotateSelectedObject && "A/E = turn selected bar",
  ]
    .filter(Boolean)
    .join(" · ");

  const ready = patch && barLayout.length === patch.bars;

  return (
    <div className="viewport">
      <div className="viewport-toolbar">
        <div className="segmented">
          <button className={view === "2d" ? "active" : ""} onClick={() => setView("2d")}>
            2D
          </button>
          <button className={view === "grid" ? "active" : ""} onClick={() => setView("grid")}>
            GRID
          </button>
          <button className={view === "3d" ? "active" : ""} onClick={() => setView("3d")}>
            3D
          </button>
        </div>
        <div className="viewport-toolbar-right">
          {view === "3d" && rotateHint && <span className="hint">{rotateHint}</span>}
          {view === "3d" && (
            <label className="inline-check" title="Bloom and haze — 0 shows the raw pixel values">
              Glow
              <input
                type="range"
                min={0}
                max={1.5}
                step={0.05}
                value={glow}
                onChange={(e) => setGlow(Number(e.currentTarget.value))}
                className="zoom-slider"
              />
            </label>
          )}
          {view === "2d" && editable && (
            <>
              <span className="hint">Drag a bar to arrange it · drop it on another to stack</span>
              <label className="inline-check">
                <input type="checkbox" checked={snapping} onChange={() => setSnapping(!snapping)} />
                Snap
              </label>
            </>
          )}
          {(view === "2d" || view === "grid") && (
            <label className="inline-check">
              Pixel
              <input
                type="range"
                min={4}
                max={26}
                step={1}
                value={pixelZoom}
                onChange={(e) => setPixelZoom(Number(e.currentTarget.value))}
                className="zoom-slider"
              />
            </label>
          )}
          {editable && (
            <>
              <button className="btn" onClick={engine.addBar} title="Add a bar to the rig">
                + Bar
              </button>
              <button
                className="btn"
                onClick={() => selectedBar !== null && engine.removeBar(selectedBar)}
                disabled={selectedBar === null || barLayout.length <= 1}
                title={selectedBar === null ? "Select a bar first" : `Remove bar ${selectedBar + 1}`}
              >
                − Bar
              </button>
              <button className="btn" onClick={engine.resetLayout}>
                Reset layout
              </button>
            </>
          )}
        </div>
      </div>

      <div className="viewport-stage">
        {ready && view === "2d" && (
          <Rig2D
            barLayout={barLayout}
            pixelsPerBar={patch.pixels_per_bar}
            frame={frame}
            selectedBar={selectedBar}
            onSelectBar={setSelectedBar}
            onMoveBar={engine.moveBar}
            locked={!editable}
            snapping={snapping}
            pixelSize={pixelZoom}
          />
        )}
        {ready && view === "grid" && (
          <RigGrid
            barLayout={barLayout}
            pixelsPerBar={patch.pixels_per_bar}
            frame={frame}
            selectedBar={selectedBar}
            onSelectBar={setSelectedBar}
            pixelSize={pixelZoom}
          />
        )}
        {ready && view === "3d" && (
          <Simulator3D
            bars={patch.bars}
            pixelsPerBar={patch.pixels_per_bar}
            frame={frame}
            barLayout={barLayout}
            onMoveBar={engine.moveBar}
            locked={!editable}
            rotateKeys={{
              left: keymap.rotateCameraLeft,
              right: keymap.rotateCameraRight,
              up: keymap.rotateCameraUp,
              down: keymap.rotateCameraDown,
            }}
            rotateEnabled={{
              left: shortcutEnabled.rotateCameraLeft,
              right: shortcutEnabled.rotateCameraRight,
              up: shortcutEnabled.rotateCameraUp,
              down: shortcutEnabled.rotateCameraDown,
            }}
            objectRotateEnabled={shortcutEnabled.rotateSelectedObject}
            selectedBar={selectedBar}
            onSelectBar={setSelectedBar}
            glow={glow}
          />
        )}
      </div>
    </div>
  );
}

/// A small live picture of the rig, a column per bar from left to right:
/// enough to see what the bars do while building a look.
export function MiniRig({ engine }: { engine: Engine }) {
  const frame = useFrame();
  const canvas = useRef<HTMLCanvasElement | null>(null);
  const { patch, barLayout } = engine;
  const pixels = patch?.pixels_per_bar ?? 0;
  const order = barLayout.map((_, i) => i).sort((a, b) => barLayout[a].x - barLayout[b].x || barLayout[a].z - barLayout[b].z);

  useEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    if (!ctx || pixels === 0) return;
    const image = ctx.createImageData(order.length, pixels);
    order.forEach((bar, column) => {
      for (let i = 0; i < pixels; i++) {
        const p = frame[bar * pixels + i];
        const at = ((pixels - 1 - i) * order.length + column) * 4;
        image.data[at] = p ? Math.min(255, p.r + p.w) : 0;
        image.data[at + 1] = p ? Math.min(255, p.g + p.w) : 0;
        image.data[at + 2] = p ? Math.min(255, p.b + p.w) : 0;
        image.data[at + 3] = 255;
      }
    });
    ctx.putImageData(image, 0, 0);
  });

  if (pixels === 0 || order.length === 0) return null;
  return (
    <div className="mini-rig" title="The rig, live">
      <canvas ref={canvas} width={order.length} height={pixels} />
    </div>
  );
}
