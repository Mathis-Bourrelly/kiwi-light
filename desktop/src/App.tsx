import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Simulator3D from "./Simulator3D";
import CueEditor from "./CueEditor";
import EffectLibrary from "./EffectLibrary";
import Panel from "./Panel";
import PixelTestPanel from "./PixelTestPanel";
import CalibrationPanel from "./CalibrationPanel";
import Workbench, { WorkbenchLoad } from "./Workbench";
import SequenceEditor from "./SequenceEditor";
import ShowFiles from "./ShowFiles";
import SettingsModal from "./SettingsModal";
import Rig2D from "./Rig2D";
import RigGrid from "./RigGrid";
import TempoBar from "./TempoBar";
import { listen } from "@tauri-apps/api/event";
import { PRESETS_CHANGED } from "./nodes/NodeEditor";
import logo from "./assets/kiwi_light.svg";
import {
  formatKeyCode,
  Keymap,
  loadKeymap,
  loadShortcutEnabled,
  saveKeymap,
  saveShortcutEnabled,
  ShortcutEnabledMap,
} from "./keymap";
import "./App.css";

const SIDEBAR_WIDTH_KEY = "kiwi-light.sidebarWidth";
const DEFAULT_SIDEBAR_WIDTH = 420;
const MIN_SIDEBAR_WIDTH = 300;
const WORKBENCH_WIDTH_KEY = "kiwi-light.workbenchWidth";
const WORKBENCH_OPEN_KEY = "kiwi-light.workbenchOpen";
// The output node rarely moves, so the target is remembered between launches
// instead of falling back to a placeholder the operator has to retype.
const TARGET_IP_KEY = "kiwi-light.targetIp";
const PROTOCOL_KEY = "kiwi-light.protocol";
const MIN_WORKBENCH_WIDTH = 280;
const MAX_WORKBENCH_WIDTH = 620;
const MAX_SIDEBAR_WIDTH = 760;

function loadSidebarWidth(): number {
  const raw = Number(localStorage.getItem(SIDEBAR_WIDTH_KEY));
  return Number.isFinite(raw) && raw > 0 ? raw : DEFAULT_SIDEBAR_WIDTH;
}

type Pixel = { r: number; g: number; b: number; w: number };
type PatchInfo = {
  bars: number;
  pixels_per_bar: number;
  total_pixels: number;
  first_universe: number;
  universe_count: number;
};

/// A whole-number field that only commits on Enter or when focus leaves it, so
/// typing "10" never passes through a 1-pixel patch on the way. Anything out of
/// range snaps back to the current value.
function CommitNumberInput(props: {
  value: number;
  min: number;
  max: number;
  disabled?: boolean;
  onCommit: (value: number) => void;
}) {
  const { value, min, max, disabled, onCommit } = props;
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);

  function commit() {
    const parsed = Number(draft);
    if (Number.isInteger(parsed) && parsed >= min && parsed <= max) {
      if (parsed !== value) onCommit(parsed);
    } else {
      setDraft(String(value));
    }
  }

  return (
    <input
      type="number"
      min={min}
      max={max}
      value={draft}
      disabled={disabled}
      onChange={(e) => setDraft(e.currentTarget.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
    />
  );
}
type EngineMode = "simulation" | "armed" | "live";
type Diagnostics = {
  output_fps: number;
  frame_time_ms: number;
  output_errors: number;
  last_error: string | null;
  osc_listening: boolean;
  osc_error: string | null;
  osc_last_message: string | null;
  osc_messages: number;
};
type SceneBinding = { scene: string; sequence: string };

/// Which build is running: the number, when it was built, and the commit it
/// came from. Two builds carrying the same version number are told apart by
/// the last two.
type VersionInfo = { version: string; built_at: string; commit: string };
type SequenceSummary = { name: string };
type BarPosition = { x: number; y: number; z: number; rotation: number; reversed: boolean };

function App() {
  const [patch, setPatch] = useState<PatchInfo | null>(null);
  const [effects, setEffects] = useState<string[]>([]);
  const [bindings, setBindings] = useState<SceneBinding[]>([]);
  // Which build this is. Read once: it cannot change while the app runs.
  const [version, setVersion] = useState<VersionInfo | null>(null);
  // The workbench lives outside the tab panel on purpose: a look being built
  // must survive going off to look at something else.
  const [workbenchWidth, setWorkbenchWidth] = useState(() => {
    const raw = Number(localStorage.getItem(WORKBENCH_WIDTH_KEY));
    return Number.isFinite(raw) && raw > 0 ? Math.min(MAX_WORKBENCH_WIDTH, Math.max(MIN_WORKBENCH_WIDTH, raw)) : 340;
  });
  const [workbenchOpen, setWorkbenchOpen] = useState(() => localStorage.getItem(WORKBENCH_OPEN_KEY) !== "closed");
  const [workbenchLoad, setWorkbenchLoad] = useState<WorkbenchLoad | null>(null);
  // On the Shows tab the right-hand column holds the show being built instead
  // of the workbench; the Shows tab draws into this element.
  const [showDock, setShowDock] = useState<HTMLDivElement | null>(null);
  const [workbenchDirty, setWorkbenchDirty] = useState(false);
  const [presetsVersion, setPresetsVersion] = useState(0);
  // A preset saved in the Nodes window shows up here too.
  useEffect(() => {
    const unlisten = listen(PRESETS_CHANGED, () => setPresetsVersion((version) => version + 1));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);
  const [sequenceNames, setSequenceNames] = useState<string[]>([]);
  const [cues, setCues] = useState<string[]>([]);
  const [currentCue, setCurrentCue] = useState<number>(0);
  const [frame, setFrame] = useState<Pixel[]>([]);
  const [fps, setFps] = useState(0);

  const [mode, setMode] = useState<EngineMode>("simulation");
  const [blackout, setBlackoutState] = useState(false);
  const [targetIp, setTargetIp] = useState(() => localStorage.getItem(TARGET_IP_KEY) ?? "2.0.0.1");
  const [protocol, setProtocol] = useState<"artnet" | "sacn">(() =>
    localStorage.getItem(PROTOCOL_KEY) === "sacn" ? "sacn" : "artnet",
  );
  const [networkError, setNetworkError] = useState<string[]>([]);
  const [diagnostics, setDiagnostics] = useState<Diagnostics | null>(null);
  const [view, setView] = useState<"2d" | "grid" | "3d">("3d");
  const [barLayout, setBarLayout] = useState<BarPosition[]>([]);
  const [master, setMasterState] = useState(1);
  const [activeTab, setActiveTab] = useState<"cues" | "sequences" | "effects" | "objects" | "files" | "network">("cues");
  const [oscPort, setOscPort] = useState<number | null>(null);
  const [keymap, setKeymapState] = useState<Keymap>(loadKeymap);
  const [showSettings, setShowSettings] = useState(false);
  const [snapping, setSnapping] = useState(true);
  const [pixelZoom, setPixelZoom] = useState(10);
  // Until this moment, the poll below leaves cue/master/blackout alone: the
  // operator just set them here and the engine may not have echoed back yet.
  // This covers the 500ms poll plus a slow round trip, and is short enough
  // that an OSC change lands almost immediately once they let go.
  const localControlUntil = useRef(0);
  function claimLocalControl() {
    localControlUntil.current = Date.now() + 900;
  }
  // Bloom + haze amount in the 3D view; 0 is the raw, unembellished render.
  const [glow, setGlow] = useState(0.9);
  const [sidebarWidth, setSidebarWidth] = useState<number>(loadSidebarWidth);
  const [shortcutEnabled, setShortcutEnabledState] = useState<ShortcutEnabledMap>(loadShortcutEnabled);
  const [selectedBar, setSelectedBar] = useState<number | null>(null);

  const frameCountRef = useRef(0);
  const fpsWindowStartRef = useRef(performance.now());
  const resizingRef = useRef(false);
  const resizingWorkbenchRef = useRef(false);

  function setKeymap(next: Keymap) {
    setKeymapState(next);
    saveKeymap(next);
  }

  function setShortcutEnabled(next: ShortcutEnabledMap) {
    setShortcutEnabledState(next);
    saveShortcutEnabled(next);
  }

  // Drag-to-resize the sidebar: mousedown on the splitter arms the drag,
  // window-level mousemove/mouseup track it so the cursor can leave the
  // splitter's thin hit area without breaking the drag.
  function onWorkbenchResizeStart(event: React.MouseEvent) {
    event.preventDefault();
    resizingWorkbenchRef.current = true;
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
  }

  /// Sends a look to the workbench, asking first if that would throw away one
  /// half-built. The library never decides this on its own.
  function loadToWorkbench(load: WorkbenchLoad) {
    if (workbenchDirty && !window.confirm("Replace the look you are building on the workbench?")) return;
    setWorkbenchOpen(true);
    setWorkbenchLoad(load);
  }

  function onSidebarResizeStart(event: React.MouseEvent) {
    event.preventDefault();
    resizingRef.current = true;
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
  }

  useEffect(() => {
    function onMouseMove(event: MouseEvent) {
      if (resizingWorkbenchRef.current) {
        const fromRight = window.innerWidth - event.clientX;
        setWorkbenchWidth(Math.min(MAX_WORKBENCH_WIDTH, Math.max(MIN_WORKBENCH_WIDTH, fromRight)));
        return;
      }
      if (!resizingRef.current) return;
      const next = Math.min(MAX_SIDEBAR_WIDTH, Math.max(MIN_SIDEBAR_WIDTH, event.clientX));
      setSidebarWidth(next);
    }
    function onMouseUp() {
      if (!resizingRef.current && !resizingWorkbenchRef.current) return;
      resizingRef.current = false;
      resizingWorkbenchRef.current = false;
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
    }
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, []);

  useEffect(() => {
    localStorage.setItem(SIDEBAR_WIDTH_KEY, String(sidebarWidth));
  }, [sidebarWidth]);

  useEffect(() => {
    localStorage.setItem(WORKBENCH_WIDTH_KEY, String(workbenchWidth));
  }, [workbenchWidth]);

  useEffect(() => {
    localStorage.setItem(WORKBENCH_OPEN_KEY, workbenchOpen ? "open" : "closed");
  }, [workbenchOpen]);

  useEffect(() => {
    localStorage.setItem(TARGET_IP_KEY, targetIp.trim());
  }, [targetIp]);

  useEffect(() => {
    localStorage.setItem(PROTOCOL_KEY, protocol);
  }, [protocol]);

  // Reloaded on entering the tab: a sequence renamed or deleted in the Shows
  // tab would otherwise leave stale names in the dropdown.
  useEffect(() => {
    if (activeTab === "network") refreshBindings();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab]);

  useEffect(() => {
    (async () => {
      const [patchInfo, effectList, cueList, activeCue, activeMode, layout, masterValue, port, build] = await Promise.all([
        invoke<PatchInfo>("get_patch_info"),
        invoke<string[]>("list_effects"),
        invoke<string[]>("list_cues"),
        invoke<number>("get_current_cue"),
        invoke<EngineMode>("get_mode"),
        invoke<BarPosition[]>("get_bar_layout"),
        invoke<number>("get_master"),
        invoke<number>("get_osc_port"),
        invoke<VersionInfo>("get_version_info"),
      ]);
      setPatch(patchInfo);
      setEffects(effectList);
      setCues(cueList);
      setCurrentCue(activeCue);
      setMode(activeMode);
      setBarLayout(layout);
      setMasterState(masterValue);
      setOscPort(port);
      setVersion(build);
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

  // The engine is not only driven from here: OSC (Stream Deck, TouchOSC, an
  // OBS bridge) changes the same cue, master and blackout. Without reading
  // them back, the console shows stale controls that disagree with the rig —
  // the one thing an operator cannot afford mid-show.
  //
  // The catch is that a poll must not fight the operator: adopting a value
  // that is still in flight would snap a slider back under their finger. So a
  // local change claims the controls briefly, and the poll defers to it.
  useEffect(() => {
    let cancelled = false;
    const interval = setInterval(async () => {
      const [diag, activeCue, masterValue, blackoutActive] = await Promise.all([
        invoke<Diagnostics>("get_diagnostics"),
        invoke<number>("get_current_cue"),
        invoke<number>("get_master"),
        invoke<boolean>("get_blackout"),
      ]);
      if (cancelled) return;

      setDiagnostics(diag);
      if (Date.now() < localControlUntil.current) return;

      setCurrentCue(activeCue);
      setMasterState(masterValue);
      setBlackoutState(blackoutActive);
    }, 500);
    return () => {
      cancelled = true;
      clearInterval(interval);
    };
  }, []);

  async function goToCue(index: number) {
    claimLocalControl();
    await invoke("go_to_cue", { index });
    setCurrentCue(index);
  }

  async function nextCue() {
    claimLocalControl();
    await invoke("next_cue");
    await refreshCues();
  }

  // The bindings table needs the sequence list to offer, and the Shows tab can
  // change both, so it is reloaded rather than held from startup.
  async function refreshBindings() {
    const [saved, sequences] = await Promise.all([
      invoke<SceneBinding[]>("get_scene_bindings"),
      invoke<SequenceSummary[]>("get_sequences"),
    ]);
    setBindings(saved);
    setSequenceNames(sequences.map((sequence) => sequence.name));
  }

  async function saveBindings(next: SceneBinding[]) {
    setBindings(next);
    await invoke("set_scene_bindings", { bindings: next });
  }

  function editBinding(index: number, changes: Partial<SceneBinding>) {
    saveBindings(bindings.map((binding, i) => (i === index ? { ...binding, ...changes } : binding)));
  }

  function addBinding() {
    saveBindings([...bindings, { scene: "", sequence: sequenceNames[0] ?? "" }]);
  }

  function removeBinding(index: number) {
    saveBindings(bindings.filter((_, i) => i !== index));
  }

  /// After an import, and especially after a show is opened, anything may have
  /// moved: the patch, where the bars sit, the cues, the presets, the
  /// sequences and their scene bindings. Cheaper to re-read all of it than to
  /// guess which parts the file touched.
  async function reloadEverything() {
    const [layout, patchInfo] = await Promise.all([
      invoke<BarPosition[]>("get_bar_layout"),
      invoke<PatchInfo>("get_patch_info"),
    ]);
    setBarLayout(layout);
    setPatch(patchInfo);
    setSelectedBar((current) => (current === null || current < layout.length ? current : null));
    await Promise.all([refreshCues(), refreshBindings()]);
    setPresetsVersion((version) => version + 1);
  }

  async function refreshCues() {
    const [cueList, activeCue] = await Promise.all([invoke<string[]>("list_cues"), invoke<number>("get_current_cue")]);
    setCues(cueList);
    setCurrentCue(activeCue);
  }

  async function setMaster(value: number) {
    claimLocalControl();
    setMasterState(value);
    await invoke("set_master", { value });
  }

  // Keyboard shortcuts, rebindable via Settings (default: Space = next cue,
  // B = toggle blackout); 1-9 = jump to that cue is fixed since it's a
  // position, not an action. Each one has its own enable/disable toggle in
  // Settings. Skipped while typing in a text field, or while the settings
  // dialog owns key input for rebinding.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      if (showSettings) return;

      if (shortcutEnabled.nextCue && event.code === keymap.nextCue) {
        event.preventDefault();
        nextCue();
        return;
      }

      if (shortcutEnabled.toggleBlackout && event.code === keymap.toggleBlackout) {
        event.preventDefault();
        toggleBlackout();
        return;
      }

      if (!shortcutEnabled.cueJumpDigits) return;
      const digit = Number(event.key);
      if (Number.isInteger(digit) && digit >= 1 && digit <= 9 && digit <= cues.length) {
        goToCue(digit - 1);
      }
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [cues.length, keymap, showSettings, blackout, shortcutEnabled]);

  async function handleArm() {
    setNetworkError([]);
    try {
      await invoke("arm", { ip: targetIp.trim(), protocol });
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

  // Persists a bar's position/rotation/stack height and updates React state;
  // Simulator3D reacts to the barLayout prop change by moving the existing
  // meshes in place (see applyBarLayoutRef there), so this never remounts
  // the 3D view or resets the camera — used by both drag-in-3D and the
  // Properties panel.
  async function updateBarTransform(index: number, x: number, y: number, z: number, rotation: number) {
    await invoke("set_bar_position", { index, x, y, z, rotation });
    setBarLayout((prev) => prev.map((pos, i) => (i === index ? { ...pos, x, y, z, rotation } : pos)));
  }

  async function setBarReversed(index: number, reversed: boolean) {
    const layout = await invoke<BarPosition[]>("set_bar_reversed", { index, reversed });
    setBarLayout(layout);
  }

  async function resetLayout() {
    const layout = await invoke<BarPosition[]>("reset_bar_layout");
    setBarLayout(layout);
  }

  // Adding or removing a bar resizes the whole frame, so the patch has to be
  // re-read alongside the layout — the views key off patch.bars to decide
  // whether what they hold is still in step with the engine.
  async function applyBarCountChange(command: "add_bar" | "remove_bar", args?: Record<string, unknown>) {
    const layout = await invoke<BarPosition[]>(command, args);
    const patchInfo = await invoke<PatchInfo>("get_patch_info");
    setBarLayout(layout);
    setPatch(patchInfo);
    setSelectedBar((current) => (current === null || current < layout.length ? current : null));
  }

  async function addBar() {
    await applyBarCountChange("add_bar");
  }

  async function removeBar(index: number) {
    await applyBarCountChange("remove_bar", { index });
  }

  // Like a bar count change, a new pixel count resizes the frame and every view.
  async function changePixelsPerBar(pixels: number) {
    setNetworkError([]);
    try {
      const layout = await invoke<BarPosition[]>("set_pixels_per_bar", { pixels });
      setBarLayout(layout);
      setPatch(await invoke<PatchInfo>("get_patch_info"));
    } catch (err) {
      setNetworkError([String(err)]);
    }
  }

  async function changeFirstUniverse(universe: number) {
    setNetworkError([]);
    try {
      await invoke("set_first_universe", { universe });
      setPatch(await invoke<PatchInfo>("get_patch_info"));
    } catch (err) {
      setNetworkError([String(err)]);
    }
  }

  async function toggleBlackout() {
    claimLocalControl();
    const next = !blackout;
    await invoke("set_blackout", { active: next });
    setBlackoutState(next);
  }

  const modeClass = mode === "live" ? "live" : mode === "armed" ? "armed" : "simulation";

  const rotateCameraKeyLabels = [
    shortcutEnabled.rotateCameraLeft && formatKeyCode(keymap.rotateCameraLeft),
    shortcutEnabled.rotateCameraRight && formatKeyCode(keymap.rotateCameraRight),
    shortcutEnabled.rotateCameraUp && formatKeyCode(keymap.rotateCameraUp),
    shortcutEnabled.rotateCameraDown && formatKeyCode(keymap.rotateCameraDown),
  ].filter((label): label is string => Boolean(label));
  const rotateCameraHint = [
    rotateCameraKeyLabels.length > 0 && `${rotateCameraKeyLabels.join("/")} = rotate camera`,
    shortcutEnabled.rotateSelectedObject && "A/E = rotate selected",
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <main className="app-shell">
      <header className="titlebar">
        <span className="titlebar-brand">
          <img src={logo} alt="" className="titlebar-logo" />
          KIWI LIGHT
          {version && (
            <span
              className="titlebar-version"
              title={`Built ${version.built_at} UTC from ${version.commit}`}
            >
              v{version.version}
            </span>
          )}
        </span>
        <div className="titlebar-status">
          <span className="status-chip">
            <span className="status-dot" /> ENGINE RUNNING
          </span>
          <span className={`status-chip mode-${modeClass}`}>{mode.toUpperCase()}</span>
          <span className="status-chip">{fps} FPS</span>
          <span className="status-chip">
            {patch ? `${patch.bars} × ${patch.pixels_per_bar} px = ${patch.total_pixels}` : "…"}
          </span>
          <button className="icon-btn" title="Settings" onClick={() => setShowSettings(true)}>
            ⚙
          </button>
        </div>
      </header>

      <div className="toolbar">
        <div className="toolbar-group">
          <label>Master</label>
          <input
            type="range"
            min={0}
            max={1}
            step={0.01}
            value={master}
            onChange={(e) => setMaster(Number(e.currentTarget.value))}
          />
          <span className="toolbar-value">{Math.round(master * 100)}%</span>
        </div>
        <div className="toolbar-group">
          <TempoBar compact />
          <button className="btn nodes-open" onClick={() => invoke("open_node_editor")} title="Open the node editor in its own window">
            ◆ Nodes
          </button>
          <button className={blackout ? "btn btn-danger active" : "btn btn-danger"} onClick={toggleBlackout}>
            ■ BLACKOUT
          </button>
        </div>
      </div>

      <div className="workspace">
        <div className="sidebar" style={{ width: sidebarWidth }}>
          <nav className="tabstrip">
            <button className={activeTab === "cues" ? "tab active" : "tab"} onClick={() => setActiveTab("cues")}>
              Cues
            </button>
            <button className={activeTab === "sequences" ? "tab active" : "tab"} onClick={() => setActiveTab("sequences")}>
              Shows
            </button>
            <button className={activeTab === "effects" ? "tab active" : "tab"} onClick={() => setActiveTab("effects")}>
              Effects
            </button>
            <button className={activeTab === "objects" ? "tab active" : "tab"} onClick={() => setActiveTab("objects")}>
              Objects
            </button>
            <button className={activeTab === "files" ? "tab active" : "tab"} onClick={() => setActiveTab("files")}>
              Files
            </button>
            <button className={activeTab === "network" ? "tab active" : "tab"} onClick={() => setActiveTab("network")}>
              Network
            </button>
          </nav>

          <div className="tab-panel">
            {activeTab === "cues" && (
              <>
                <Panel id="cues.list" title="Cues" badge={`${cues.length}`}>
                  <div className="effect-picker">
                    {cues.map((name, index) => (
                      <button key={name} className={index === currentCue ? "active" : ""} onClick={() => goToCue(index)}>
                        {name}
                      </button>
                    ))}
                  </div>
                  <p className="hint">
                    {[
                      shortcutEnabled.nextCue && `${formatKeyCode(keymap.nextCue)} = next cue`,
                      shortcutEnabled.cueJumpDigits && "1-9 = jump to cue",
                      shortcutEnabled.toggleBlackout && `${formatKeyCode(keymap.toggleBlackout)} = blackout`,
                    ]
                      .filter(Boolean)
                      .join(" · ") || "Keyboard shortcuts are disabled (Settings)"}
                  </p>
                </Panel>

                <CueEditor effects={effects} onChanged={refreshCues} />
              </>
            )}

            {activeTab === "sequences" && (
              <SequenceEditor effects={effects} dock={showDock} presetsVersion={presetsVersion} onChanged={refreshCues} />
            )}

            {activeTab === "effects" && (
              <EffectLibrary
                effects={effects}
                presetsVersion={presetsVersion}
                onPresetsChanged={() => setPresetsVersion((version) => version + 1)}
                onLoadToWorkbench={loadToWorkbench}
              />
            )}

            {activeTab === "objects" && (
              <>
                <Panel id="objects.outliner" title="Outliner">
                  <ul className="cue-editor-list outliner-list">
                    {barLayout.map((pos, index) => (
                      <li
                        key={index}
                        className={index === selectedBar ? "outliner-row selected" : "outliner-row"}
                        onClick={() => setSelectedBar(index)}
                      >
                        <span className="cue-editor-name">Bar {index + 1}</span>
                        <span className="cue-editor-meta">
                          {pos.y > 0.001 ? `stacked +${pos.y.toFixed(2)}m` : "on stand"}
                          {pos.reversed && " · reversed"}
                        </span>
                        <button
                          className="outliner-remove"
                          title={`Remove bar ${index + 1}`}
                          disabled={barLayout.length <= 1}
                          onClick={(e) => {
                            e.stopPropagation();
                            removeBar(index);
                          }}
                        >
                          ✕
                        </button>
                      </li>
                    ))}
                  </ul>
                  <div className="outliner-actions">
                    <button className="btn" onClick={addBar}>
                      + Add bar
                    </button>
                  </div>
                  <p className="hint">Click a bar to select it, in this list or in either view.</p>
                </Panel>

                {selectedBar !== null && barLayout[selectedBar] && (
                  <Panel id="objects.properties" title={`Properties — Bar ${selectedBar + 1}`}>
                    <div className="object-properties-scroll">
                    <div className="object-properties">
                      <label className="object-property">
                        <span>X (m)</span>
                        <input
                          type="number"
                          step={0.05}
                          value={barLayout[selectedBar].x}
                          onChange={(e) => {
                            const pos = barLayout[selectedBar];
                            updateBarTransform(selectedBar, Number(e.currentTarget.value), pos.y, pos.z, pos.rotation);
                          }}
                        />
                      </label>
                      <label className="object-property">
                        <span>Z (m)</span>
                        <input
                          type="number"
                          step={0.05}
                          value={barLayout[selectedBar].z}
                          onChange={(e) => {
                            const pos = barLayout[selectedBar];
                            updateBarTransform(selectedBar, pos.x, pos.y, Number(e.currentTarget.value), pos.rotation);
                          }}
                        />
                      </label>
                      <label className="object-property">
                        <span>Height / stack (m)</span>
                        <input
                          type="number"
                          step={0.05}
                          min={0}
                          value={barLayout[selectedBar].y}
                          onChange={(e) => {
                            const pos = barLayout[selectedBar];
                            updateBarTransform(selectedBar, pos.x, Number(e.currentTarget.value), pos.z, pos.rotation);
                          }}
                        />
                      </label>
                      <label className="object-property">
                        <span>Rotation (°)</span>
                        <input
                          type="number"
                          step={5}
                          value={Math.round((barLayout[selectedBar].rotation * 180) / Math.PI)}
                          onChange={(e) => {
                            const pos = barLayout[selectedBar];
                            const radians = (Number(e.currentTarget.value) * Math.PI) / 180;
                            updateBarTransform(selectedBar, pos.x, pos.y, pos.z, radians);
                          }}
                        />
                      </label>
                      <label className="object-property">
                        <span>Fed from the top</span>
                        <input
                          type="checkbox"
                          checked={barLayout[selectedBar].reversed}
                          onChange={(e) => setBarReversed(selectedBar, e.currentTarget.checked)}
                        />
                      </label>
                    </div>
                    </div>
                    <p className="hint">
                      Set Height to another bar's own length (e.g. 1m) to stack it directly on top and build a taller
                      fixture — same X/Z as the bar underneath.
                    </p>
                  </Panel>
                )}

                {patch && barLayout.length > 0 && (
                  <PixelTestPanel
                    barCount={barLayout.length}
                    pixelsPerBar={patch.pixels_per_bar}
                    bar={Math.min(selectedBar ?? 0, barLayout.length - 1)}
                    onSelectBar={setSelectedBar}
                    reversed={barLayout[Math.min(selectedBar ?? 0, barLayout.length - 1)].reversed}
                    onReversedChange={setBarReversed}
                  />
                )}
              </>
            )}

            {activeTab === "files" && (
              <ShowFiles
                presetsVersion={presetsVersion}
                onChanged={reloadEverything}
              />
            )}

            {activeTab === "network" && (
              <>
                <Panel id="network.output" title="Network / Production">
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
                    {mode === "simulation" && (
                      <button className="btn btn-primary" onClick={handleArm}>
                        Arm
                      </button>
                    )}
                    {mode === "armed" && (
                      <button className="btn btn-danger" onClick={handleGoLive}>
                        Go Live
                      </button>
                    )}
                    {mode !== "simulation" && (
                      <button className="btn" onClick={handleDisarm}>
                        Disarm
                      </button>
                    )}
                  </div>
                  {patch && (
                    <div className="patch-settings">
                      <label>
                        Pixels per bar
                        <CommitNumberInput
                          value={patch.pixels_per_bar}
                          min={1}
                          max={1000}
                          disabled={mode !== "simulation"}
                          onCommit={changePixelsPerBar}
                        />
                      </label>
                      <label>
                        First universe
                        <CommitNumberInput
                          value={patch.first_universe}
                          min={0}
                          max={32767}
                          disabled={mode !== "simulation"}
                          onCommit={changeFirstUniverse}
                        />
                      </label>
                      <p className="hint">
                        {patch.universe_count === 1
                          ? `Sends on universe ${patch.first_universe}.`
                          : `Sends on universes ${patch.first_universe}–${patch.first_universe + patch.universe_count - 1}.`}{" "}
                        Many Art-Net nodes count from 0 even when their screen starts at 1.
                      </p>
                    </div>
                  )}
                  {networkError.length > 0 && (
                    <ul className="preflight-errors">
                      {networkError.map((e) => (
                        <li key={e}>{e}</li>
                      ))}
                    </ul>
                  )}
                </Panel>

                <CalibrationPanel />

                <Panel id="network.osc" title="External control (OSC)">
                  <p className="hint">
                    Listening on UDP port {oscPort ?? "..."} — always on, works from Stream Deck, TouchOSC, or any OSC sender.
                  </p>
                  {diagnostics && (
                    <div className="status-bar">
                      <span className={diagnostics.osc_listening ? "osc-live" : "osc-down"}>
                        {diagnostics.osc_listening ? "● LISTENING" : "● PORT UNAVAILABLE"}
                      </span>
                      <span>MESSAGES {diagnostics.osc_messages}</span>
                      <span>LAST {diagnostics.osc_last_message ?? "—"}</span>
                    </div>
                  )}
                  {diagnostics?.osc_error && (
                    <p className="preflight-errors">
                      {diagnostics.osc_error} — another program is holding the port, or a previous run has not let go
                      yet. Retrying every 3 seconds.
                    </p>
                  )}
                  <ul className="osc-address-list">
                    <li>
                      <code>/cue/go</code> <span>int index</span> — jump to a cue
                    </li>
                    <li>
                      <code>/cue/next</code> — advance to the next cue
                    </li>
                    <li>
                      <code>/scene</code> <span>string name</span> — play the sequence for this scene, else the cue of
                      that name (case-insensitive)
                    </li>
                    <li>
                      <code>/scene/&lt;name&gt;</code> — same, for tools that put the name in the address itself
                      (underscores become spaces)
                    </li>
                    <li>
                      <code>/sequence</code> <span>string name</span> — play a sequence by name
                    </li>
                    <li>
                      <code>/sequence/stop</code> — stop the running sequence, leaving its look up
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
                </Panel>

                <Panel id="network.scenes" title="OBS scenes" badge={`${bindings.length}`}>
                  <p className="hint">
                    Only needed when the names differ: an OBS scene with no entry here already starts the sequence — or
                    the cue — that shares its name.
                  </p>
                  <ul className="cue-editor-list">
                    {bindings.map((binding, index) => (
                      <li key={index}>
                        <input
                          value={binding.scene}
                          placeholder="OBS scene name"
                          onChange={(e) => editBinding(index, { scene: e.currentTarget.value })}
                        />
                        <span className="binding-arrow">→</span>
                        <select value={binding.sequence} onChange={(e) => editBinding(index, { sequence: e.currentTarget.value })}>
                          {!sequenceNames.includes(binding.sequence) && <option value={binding.sequence}>{binding.sequence}</option>}
                          {sequenceNames.map((name) => (
                            <option key={name} value={name}>
                              {name}
                            </option>
                          ))}
                        </select>
                        <div className="cue-row-buttons">
                          <button onClick={() => removeBinding(index)}>Delete</button>
                        </div>
                      </li>
                    ))}
                  </ul>
                  <button onClick={addBinding} disabled={sequenceNames.length === 0}>
                    Add scene binding
                  </button>
                  {sequenceNames.length === 0 && <p className="hint">Create a sequence in the Shows tab first.</p>}
                </Panel>

                {mode !== "simulation" && diagnostics && (
                  <Panel id="network.monitoring" title="Monitoring">
                    <div className="status-bar">
                      <span>PROTOCOL {protocol === "artnet" ? "Art-Net" : "sACN"}</span>
                      <span>OUTPUT FPS {diagnostics.output_fps.toFixed(1)}</span>
                      <span>FRAME TIME {diagnostics.frame_time_ms.toFixed(2)} ms</span>
                      <span>ERRORS {diagnostics.output_errors}</span>
                    </div>
                    {diagnostics.last_error && <p className="preflight-errors">{diagnostics.last_error}</p>}
                  </Panel>
                )}
              </>
            )}
          </div>
        </div>

        <div className="sidebar-resizer" onMouseDown={onSidebarResizeStart} />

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
              {view === "3d" && rotateCameraHint && <span className="hint">{rotateCameraHint}</span>}
              {view === "3d" && (
                <label className="inline-check" title="Bloom and atmospheric haze — 0 shows the raw pixel values">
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
              {view === "2d" && (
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
              <button className="btn" onClick={addBar} title="Add a bar to the rig">
                + Bar
              </button>
              <button
                className="btn"
                onClick={() => selectedBar !== null && removeBar(selectedBar)}
                disabled={selectedBar === null || barLayout.length <= 1}
                title={selectedBar === null ? "Select a bar first" : `Remove bar ${selectedBar + 1}`}
              >
                − Bar
              </button>
              <button className="btn" onClick={resetLayout}>
                Reset layout
              </button>
            </div>
          </div>

          <div className="viewport-stage">
            {patch && view === "2d" && barLayout.length === patch.bars && (
              <Rig2D
                barLayout={barLayout}
                pixelsPerBar={patch.pixels_per_bar}
                frame={frame}
                selectedBar={selectedBar}
                onSelectBar={setSelectedBar}
                onMoveBar={updateBarTransform}
                snapping={snapping}
                pixelSize={pixelZoom}
              />
            )}

            {patch && view === "grid" && barLayout.length === patch.bars && (
              <RigGrid
                barLayout={barLayout}
                pixelsPerBar={patch.pixels_per_bar}
                frame={frame}
                selectedBar={selectedBar}
                onSelectBar={setSelectedBar}
                pixelSize={pixelZoom}
              />
            )}

            {patch && view === "3d" && barLayout.length === patch.bars && (
              <Simulator3D
                bars={patch.bars}
                pixelsPerBar={patch.pixels_per_bar}
                frame={frame}
                barLayout={barLayout}
                onMoveBar={updateBarTransform}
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
        {activeTab === "sequences" && (
          <>
            <div className="workbench-resizer" onMouseDown={onWorkbenchResizeStart} />
            <div className="workbench show-dock" style={{ width: workbenchWidth }} ref={setShowDock} />
          </>
        )}
        {/* Hidden rather than unmounted on the Shows tab: a look half-built on
            the workbench must still be there when you come back. */}
        <div style={{ display: activeTab === "sequences" ? "none" : "contents" }}>
          {workbenchOpen ? (
            <>
              <div className="workbench-resizer" onMouseDown={onWorkbenchResizeStart} />
              <div className="workbench" style={{ width: workbenchWidth }}>
                <div className="workbench-header">
                  <span className="workbench-title">Workbench</span>
                  {workbenchDirty && (
                    <span className="preset-dirty" title="Unsaved changes">
                      ●
                    </span>
                  )}
                  <button className="workbench-collapse" onClick={() => setWorkbenchOpen(false)} title="Hide the workbench">
                    ›
                  </button>
                </div>
                <Workbench
                  effects={effects}
                  request={workbenchLoad}
                  onRequestHandled={() => setWorkbenchLoad(null)}
                  onDirtyChange={setWorkbenchDirty}
                  onPresetsChanged={() => setPresetsVersion((version) => version + 1)}
                />
              </div>
            </>
          ) : (
            <button className="workbench-reopen" onClick={() => setWorkbenchOpen(true)} title="Show the workbench">
              ‹ Workbench
            </button>
          )}
        </div>
      </div>

      {showSettings && (
        <SettingsModal
          version={version}
          keymap={keymap}
          onChangeKeymap={setKeymap}
          shortcutEnabled={shortcutEnabled}
          onChangeShortcutEnabled={setShortcutEnabled}
          onClose={() => setShowSettings(false)}
        />
      )}

    </main>
  );
}

export default App;
