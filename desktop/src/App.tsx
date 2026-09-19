import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Simulator3D from "./Simulator3D";
import CueEditor from "./CueEditor";
import EffectLibrary from "./EffectLibrary";
import "./App.css";

type Pixel = { r: number; g: number; b: number; w: number };
type PatchInfo = { bars: number; pixels_per_bar: number; total_pixels: number };
type EngineMode = "simulation" | "armed" | "live";
type Diagnostics = { output_fps: number; frame_time_ms: number; output_errors: number; last_error: string | null };
type BarPosition = { x: number; z: number; rotation: number };

function pixelToCss(p: Pixel): string {
  const clamp = (v: number) => Math.min(255, v);
  return `rgb(${clamp(p.r + p.w)}, ${clamp(p.g + p.w)}, ${clamp(p.b + p.w)})`;
}

function App() {
  const [patch, setPatch] = useState<PatchInfo | null>(null);
  const [effects, setEffects] = useState<string[]>([]);
  const [cues, setCues] = useState<string[]>([]);
  const [currentCue, setCurrentCue] = useState<number>(0);
  const [frame, setFrame] = useState<Pixel[]>([]);
  const [fps, setFps] = useState(0);

  const [mode, setMode] = useState<EngineMode>("simulation");
  const [blackout, setBlackoutState] = useState(false);
  const [targetIp, setTargetIp] = useState("2.0.0.1");
  const [protocol, setProtocol] = useState<"artnet" | "sacn">("artnet");
  const [networkError, setNetworkError] = useState<string[]>([]);
  const [diagnostics, setDiagnostics] = useState<Diagnostics | null>(null);
  const [view, setView] = useState<"2d" | "3d">("3d");
  const [barLayout, setBarLayout] = useState<BarPosition[]>([]);
  const [layoutVersion, setLayoutVersion] = useState(0);
  const [master, setMasterState] = useState(1);
  const [activeTab, setActiveTab] = useState<"cues" | "effects" | "network">("cues");
  const [oscPort, setOscPort] = useState<number | null>(null);

  const frameCountRef = useRef(0);
  const fpsWindowStartRef = useRef(performance.now());

  useEffect(() => {
    (async () => {
      const [patchInfo, effectList, cueList, activeCue, activeMode, layout, masterValue, port] = await Promise.all([
        invoke<PatchInfo>("get_patch_info"),
        invoke<string[]>("list_effects"),
        invoke<string[]>("list_cues"),
        invoke<number>("get_current_cue"),
        invoke<EngineMode>("get_mode"),
        invoke<BarPosition[]>("get_bar_layout"),
        invoke<number>("get_master"),
        invoke<number>("get_osc_port"),
      ]);
      setPatch(patchInfo);
      setEffects(effectList);
      setCues(cueList);
      setCurrentCue(activeCue);
      setMode(activeMode);
      setBarLayout(layout);
      setMasterState(masterValue);
      setOscPort(port);
    })();
  }, []);

  useEffect(() => {
    let cancelled = false;
    let handle: number;

    async function tick() {
      if (cancelled) return;
      const nextFrame = await invoke<Pixel[]>("get_frame");
      if (cancelled) return;
      setFrame(nextFrame);

      frameCountRef.current += 1;
      const now = performance.now();
      const elapsed = now - fpsWindowStartRef.current;
      if (elapsed >= 500) {
        setFps(Math.round((frameCountRef.current * 1000) / elapsed));
        frameCountRef.current = 0;
        fpsWindowStartRef.current = now;
      }

      handle = requestAnimationFrame(tick);
    }

    handle = requestAnimationFrame(tick);
    return () => {
      cancelled = true;
      cancelAnimationFrame(handle);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const interval = setInterval(async () => {
      const diag = await invoke<Diagnostics>("get_diagnostics");
      if (!cancelled) setDiagnostics(diag);
    }, 500);
    return () => {
      cancelled = true;
      clearInterval(interval);
    };
  }, []);

  async function goToCue(index: number) {
    await invoke("go_to_cue", { index });
    setCurrentCue(index);
  }

  async function nextCue() {
    await invoke("next_cue");
    await refreshCues();
  }

  async function refreshCues() {
    const [cueList, activeCue] = await Promise.all([invoke<string[]>("list_cues"), invoke<number>("get_current_cue")]);
    setCues(cueList);
    setCurrentCue(activeCue);
  }

  async function setMaster(value: number) {
    setMasterState(value);
    await invoke("set_master", { value });
  }

  // Keyboard shortcuts: Space = next cue, 1-9 = jump to that cue. Skipped
  // while typing in a text field elsewhere in the UI.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;

      if (event.code === "Space") {
        event.preventDefault();
        nextCue();
        return;
      }

      const digit = Number(event.key);
      if (Number.isInteger(digit) && digit >= 1 && digit <= 9 && digit <= cues.length) {
        goToCue(digit - 1);
      }
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [cues.length]);

  async function handleArm() {
    setNetworkError([]);
    try {
      await invoke("arm", { ip: targetIp, protocol });
      setMode("armed");
    } catch (err) {
      setNetworkError(err as string[]);
    }
  }

  async function handleGoLive() {
    setNetworkError([]);
    try {
      await invoke("go_live");
      setMode("live");
    } catch (err) {
      setNetworkError([String(err)]);
    }
  }

  async function handleDisarm() {
    await invoke("disarm");
    setMode("simulation");
    setNetworkError([]);
  }

  async function moveBar(index: number, x: number, z: number, rotation: number) {
    await invoke("set_bar_position", { index, x, z, rotation });
    setBarLayout((prev) => prev.map((pos, i) => (i === index ? { x, z, rotation } : pos)));
  }

  async function resetLayout() {
    const layout = await invoke<BarPosition[]>("reset_bar_layout");
    setBarLayout(layout);
    setLayoutVersion((v) => v + 1);
  }

  async function toggleBlackout() {
    const next = !blackout;
    await invoke("set_blackout", { active: next });
    setBlackoutState(next);
  }

  return (
    <main className="container">
      <h1>Kiwi Light — Simulator</h1>

      <div className="status-bar">
        <span>ENGINE ● RUNNING</span>
        <span>MODE {mode.toUpperCase()}</span>
        <span>FPS {fps}</span>
        <span>{patch ? `${patch.bars} bars × ${patch.pixels_per_bar} pixels = ${patch.total_pixels} px` : "..."}</span>
      </div>

      <div className="layout">
        <div className="left-panel">
          {/* Always visible: safety-critical and constantly-needed controls. */}
          <div className="master-row">
            <span>Master</span>
            <input
              type="range"
              min={0}
              max={1}
              step={0.01}
              value={master}
              onChange={(e) => setMaster(Number(e.currentTarget.value))}
            />
            <span>{Math.round(master * 100)}%</span>
            <button className={blackout ? "active blackout" : "blackout"} onClick={toggleBlackout}>
              BLACKOUT
            </button>
          </div>

          <nav className="tabs">
            <button className={activeTab === "cues" ? "active" : ""} onClick={() => setActiveTab("cues")}>
              Cues
            </button>
            <button className={activeTab === "effects" ? "active" : ""} onClick={() => setActiveTab("effects")}>
              Effects
            </button>
            <button className={activeTab === "network" ? "active" : ""} onClick={() => setActiveTab("network")}>
              Network
            </button>
          </nav>

          <div className="tab-panel">
            {activeTab === "cues" && (
              <>
                <section>
                  <h2>Cues</h2>
                  <div className="effect-picker">
                    {cues.map((name, index) => (
                      <button key={name} className={index === currentCue ? "active" : ""} onClick={() => goToCue(index)}>
                        {name}
                      </button>
                    ))}
                  </div>
                  <p className="hint">Space = next cue · 1-9 = jump to cue</p>
                </section>

                <CueEditor effects={effects} onChanged={refreshCues} />
              </>
            )}

            {activeTab === "effects" && <EffectLibrary effects={effects} />}

            {activeTab === "network" && (
              <>
                <section>
                  <h2>Network / Production</h2>
                  <div className="effect-picker">
                    <select
                      value={protocol}
                      onChange={(e) => setProtocol(e.currentTarget.value as "artnet" | "sacn")}
                      disabled={mode !== "simulation"}
                    >
                      <option value="artnet">Art-Net</option>
                      <option value="sacn">sACN</option>
                    </select>
                    <input
                      value={targetIp}
                      onChange={(e) => setTargetIp(e.currentTarget.value)}
                      placeholder="Target IP"
                      disabled={mode !== "simulation"}
                    />
                    {mode === "simulation" && <button onClick={handleArm}>Arm</button>}
                    {mode === "armed" && <button onClick={handleGoLive}>Go Live</button>}
                    {mode !== "simulation" && <button onClick={handleDisarm}>Disarm</button>}
                  </div>
                  {networkError.length > 0 && (
                    <ul className="preflight-errors">
                      {networkError.map((e) => (
                        <li key={e}>{e}</li>
                      ))}
                    </ul>
                  )}
                </section>

                <section>
                  <h2>External control (OSC)</h2>
                  <p className="hint">
                    Listening on UDP port {oscPort ?? "..."} — always on, works from Stream Deck, TouchOSC, or any OSC sender.
                  </p>
                  <ul className="osc-address-list">
                    <li>
                      <code>/cue/go</code> <span>int index</span> — jump to a cue
                    </li>
                    <li>
                      <code>/cue/next</code> — advance to the next cue
                    </li>
                    <li>
                      <code>/scene</code> <span>string name</span> — jump to the cue with this name (case-insensitive)
                    </li>
                    <li>
                      <code>/scene/&lt;name&gt;</code> — same, for tools that put the name in the address itself
                      (underscores become spaces)
                    </li>
                    <li>
                      <code>/blackout</code> <span>0 or 1</span> — toggle blackout
                    </li>
                    <li>
                      <code>/master</code> <span>float 0.0-1.0</span> — set master intensity
                    </li>
                  </ul>
                  <p className="hint">
                    Using the <strong>OSC for OBS</strong> plugin: set its target port to {oscPort ?? 9000}, its prefix
                    to <code>/scene/</code>, and its suffix to empty. Name your Kiwi Light cues like your OBS scenes
                    (spaces are fine).
                  </p>
                  <p className="hint">
                    No plugin? Run <code>scripts/obs_to_osc_bridge.py</code> alongside OBS instead — it forwards scene
                    changes via obs-websocket as <code>/scene "name"</code>.
                  </p>
                </section>

                {mode !== "simulation" && diagnostics && (
                  <section>
                    <h2>Monitoring</h2>
                    <div className="status-bar">
                      <span>PROTOCOL {protocol === "artnet" ? "Art-Net" : "sACN"}</span>
                      <span>OUTPUT FPS {diagnostics.output_fps.toFixed(1)}</span>
                      <span>FRAME TIME {diagnostics.frame_time_ms.toFixed(2)} ms</span>
                      <span>ERRORS {diagnostics.output_errors}</span>
                    </div>
                    {diagnostics.last_error && <p className="preflight-errors">{diagnostics.last_error}</p>}
                  </section>
                )}
              </>
            )}
          </div>
        </div>

        <div className="right-panel">
          <div className="effect-picker">
            <button className={view === "2d" ? "active" : ""} onClick={() => setView("2d")}>
              2D
            </button>
            <button className={view === "3d" ? "active" : ""} onClick={() => setView("3d")}>
              3D
            </button>
            <button onClick={resetLayout}>Reset layout</button>
          </div>

          {patch && view === "2d" && (
            <div className="rig" style={{ gridTemplateColumns: `repeat(${patch.pixels_per_bar}, 1fr)` }}>
              {frame.map((pixel, i) => (
                <div key={i} className="pixel" style={{ backgroundColor: pixelToCss(pixel) }} />
              ))}
            </div>
          )}

          {patch && view === "3d" && barLayout.length === patch.bars && (
            <Simulator3D
              key={layoutVersion}
              bars={patch.bars}
              pixelsPerBar={patch.pixels_per_bar}
              frame={frame}
              barLayout={barLayout}
              onMoveBar={moveBar}
            />
          )}
        </div>
      </div>
    </main>
  );
}

export default App;
