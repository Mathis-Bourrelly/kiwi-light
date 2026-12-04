import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { PRESETS_CHANGED, SEQUENCES_CHANGED } from "./nodes/NodeEditor";
import { EffectSpec, Transition } from "./nodes/graph";
import { linkedLooksChanged } from "./EffectThumbnail";

export type Pixel = { r: number; g: number; b: number; w: number };
export type PatchInfo = {
  bars: number;
  pixels_per_bar: number;
  total_pixels: number;
  first_universe: number;
  universe_count: number;
};
export type EngineMode = "simulation" | "armed" | "live";
export type Diagnostics = {
  output_fps: number;
  frame_time_ms: number;
  output_errors: number;
  last_error: string | null;
  osc_listening: boolean;
  osc_error: string | null;
  osc_last_message: string | null;
  osc_messages: number;
  last_scene: string | null;
  last_scene_matched: boolean;
};
/// A button of the show. It plays the sequence if it names one, else the
/// look it links to, else its own; its key and its OBS scene fire it.
export type Cue = {
  name: string;
  effect: EffectSpec;
  transition: Transition;
  look?: string | null;
  sequence?: string | null;
  key?: string | null;
  scene?: string | null;
};
/// Which build is running: the number, when it was built, and the commit it
/// came from.
export type VersionInfo = { version: string; built_at: string; commit: string };
export type BarPosition = { x: number; y: number; z: number; rotation: number; reversed: boolean };
/// The sequence playing, if any, and where it is.
export type SequenceStatus = {
  name: string | null;
  step: number | null;
  steps: number;
  elapsed_seconds: number | null;
  hold_seconds: number | null;
  waiting_for_go: boolean;
};

// The output node rarely moves, so the target is remembered between launches.
const TARGET_IP_KEY = "kiwi-light.targetIp";
const PROTOCOL_KEY = "kiwi-light.protocol";

/// Everything the pages share about the engine: what is playing, the master
/// and blackout, the rig, the output. One poll for all of them.
///
/// The engine is not only driven from here: OSC (Stream Deck, an OBS bridge)
/// changes the same cue, master and blackout, so they are read back. A local
/// change claims the controls briefly so the poll never snaps a slider back
/// under the operator's finger.
export function useEngine() {
  const [patch, setPatch] = useState<PatchInfo | null>(null);
  const [effects, setEffects] = useState<string[]>([]);
  const [version, setVersion] = useState<VersionInfo | null>(null);
  const [cueList, setCueList] = useState<Cue[]>([]);
  const cues = cueList.map((cue) => cue.name);
  const [currentCue, setCurrentCue] = useState(0);
  const [mode, setMode] = useState<EngineMode>("simulation");
  const [blackout, setBlackoutState] = useState(false);
  const [master, setMasterState] = useState(1);
  const [diagnostics, setDiagnostics] = useState<Diagnostics | null>(null);
  const [sequence, setSequence] = useState<SequenceStatus | null>(null);
  const [barLayout, setBarLayout] = useState<BarPosition[]>([]);
  const [oscPort, setOscPort] = useState<number | null>(null);
  const [selectedBar, setSelectedBar] = useState<number | null>(null);
  const [networkError, setNetworkError] = useState<string[]>([]);
  const [targetIp, setTargetIp] = useState(() => localStorage.getItem(TARGET_IP_KEY) ?? "2.0.0.1");
  const [protocol, setProtocol] = useState<"artnet" | "sacn">(() =>
    localStorage.getItem(PROTOCOL_KEY) === "sacn" ? "sacn" : "artnet",
  );
  /// Bumped whenever looks or sequences change anywhere, so lists re-read.
  const [libraryVersion, setLibraryVersion] = useState(0);

  const localControlUntil = useRef(0);
  function claimLocalControl() {
    localControlUntil.current = Date.now() + 900;
  }

  useEffect(() => localStorage.setItem(TARGET_IP_KEY, targetIp.trim()), [targetIp]);
  useEffect(() => localStorage.setItem(PROTOCOL_KEY, protocol), [protocol]);

  useEffect(() => {
    (async () => {
      const [patchInfo, effectList, cueList, activeCue, activeMode, layout, masterValue, port, build] = await Promise.all([
        invoke<PatchInfo>("get_patch_info"),
        invoke<string[]>("list_effects"),
        invoke<Cue[]>("get_cues_detailed"),
        invoke<number>("get_current_cue"),
        invoke<EngineMode>("get_mode"),
        invoke<BarPosition[]>("get_bar_layout"),
        invoke<number>("get_master"),
        invoke<number>("get_osc_port"),
        invoke<VersionInfo>("get_version_info"),
      ]);
      setPatch(patchInfo);
      setEffects(effectList);
      setCueList(cueList);
      setCurrentCue(activeCue);
      setMode(activeMode);
      setBarLayout(layout);
      setMasterState(masterValue);
      setOscPort(port);
      setVersion(build);
    })();
    const bump = () => setLibraryVersion((v) => v + 1);
    const looksChanged = () => {
      linkedLooksChanged();
      bump();
    };
    const unlisten = [listen(PRESETS_CHANGED, looksChanged), listen(SEQUENCES_CHANGED, bump)];
    return () => unlisten.forEach((p) => p.then((stop) => stop()));
  }, []);

  useEffect(() => {
    let cancelled = false;
    const interval = setInterval(async () => {
      const [diag, activeCue, masterValue, blackoutActive, status] = await Promise.all([
        invoke<Diagnostics>("get_diagnostics"),
        invoke<number>("get_current_cue"),
        invoke<number>("get_master"),
        invoke<boolean>("get_blackout"),
        invoke<SequenceStatus | null>("get_sequence_status"),
      ]);
      if (cancelled) return;
      setDiagnostics(diag);
      setSequence(status);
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

  async function refreshCues() {
    const [cueList, activeCue] = await Promise.all([invoke<Cue[]>("get_cues_detailed"), invoke<number>("get_current_cue")]);
    setCueList(cueList);
    setCurrentCue(activeCue);
  }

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

  async function setMaster(value: number) {
    claimLocalControl();
    setMasterState(value);
    await invoke("set_master", { value });
  }

  async function toggleBlackout() {
    claimLocalControl();
    const next = !blackout;
    await invoke("set_blackout", { active: next });
    setBlackoutState(next);
  }

  /// After a show is opened or a file imported anything may have moved:
  /// cheaper to re-read all of it than to guess.
  async function reloadEverything() {
    const [layout, patchInfo] = await Promise.all([
      invoke<BarPosition[]>("get_bar_layout"),
      invoke<PatchInfo>("get_patch_info"),
    ]);
    setBarLayout(layout);
    setPatch(patchInfo);
    setSelectedBar((current) => (current === null || current < layout.length ? current : null));
    await refreshCues();
    setLibraryVersion((v) => v + 1);
  }

  // ------------------------------------------------------------------ rig

  /// Persists a bar's place; the 3D view moves its meshes in place on the
  /// new layout, so the camera never resets.
  async function moveBar(index: number, x: number, y: number, z: number, rotation: number) {
    await invoke("set_bar_position", { index, x, y, z, rotation });
    setBarLayout((prev) => prev.map((pos, i) => (i === index ? { ...pos, x, y, z, rotation } : pos)));
  }

  async function setBarReversed(index: number, reversed: boolean) {
    setBarLayout(await invoke<BarPosition[]>("set_bar_reversed", { index, reversed }));
  }

  async function resetLayout() {
    setBarLayout(await invoke<BarPosition[]>("reset_bar_layout"));
  }

  // Adding or removing a bar resizes the whole frame, so the patch is re-read
  // with the layout: the views compare patch.bars to what they hold.
  async function changeBarCount(command: "add_bar" | "remove_bar", args?: Record<string, unknown>) {
    const layout = await invoke<BarPosition[]>(command, args);
    setBarLayout(layout);
    setPatch(await invoke<PatchInfo>("get_patch_info"));
    setSelectedBar((current) => (current === null || current < layout.length ? current : null));
  }

  async function addBar() {
    await changeBarCount("add_bar");
  }

  async function removeBar(index: number) {
    await changeBarCount("remove_bar", { index });
  }

  async function setPixelsPerBar(pixels: number) {
    setNetworkError([]);
    try {
      setBarLayout(await invoke<BarPosition[]>("set_pixels_per_bar", { pixels }));
      setPatch(await invoke<PatchInfo>("get_patch_info"));
    } catch (err) {
      setNetworkError([String(err)]);
    }
  }

  async function setFirstUniverse(universe: number) {
    setNetworkError([]);
    try {
      await invoke("set_first_universe", { universe });
      setPatch(await invoke<PatchInfo>("get_patch_info"));
    } catch (err) {
      setNetworkError([String(err)]);
    }
  }

  // --------------------------------------------------------------- output

  async function arm() {
    setNetworkError([]);
    try {
      await invoke("arm", { ip: targetIp.trim(), protocol });
      setMode("armed");
    } catch (err) {
      setNetworkError(err as string[]);
    }
  }

  async function goLive() {
    setNetworkError([]);
    try {
      await invoke("go_live");
      setMode("live");
    } catch (err) {
      setNetworkError([String(err)]);
    }
  }

  async function disarm() {
    await invoke("disarm");
    setMode("simulation");
    setNetworkError([]);
  }

  return {
    patch,
    effects,
    version,
    cues,
    cueList,
    currentCue,
    mode,
    blackout,
    master,
    diagnostics,
    sequence,
    barLayout,
    oscPort,
    selectedBar,
    setSelectedBar,
    networkError,
    targetIp,
    setTargetIp,
    protocol,
    setProtocol,
    libraryVersion,
    refreshCues,
    goToCue,
    nextCue,
    setMaster,
    toggleBlackout,
    reloadEverything,
    moveBar,
    setBarReversed,
    resetLayout,
    addBar,
    removeBar,
    setPixelsPerBar,
    setFirstUniverse,
    arm,
    goLive,
    disarm,
  };
}

export type Engine = ReturnType<typeof useEngine>;
