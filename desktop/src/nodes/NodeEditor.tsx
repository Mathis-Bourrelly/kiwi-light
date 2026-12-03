import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { defaultParamsFor, effectLabel, effectsByCategory, paramMetaFor } from "../effectDefaults";
import EffectThumbnail from "../EffectThumbnail";
import ParamsForm from "../ParamsForm";
import TempoBar from "../TempoBar";
import { useLivePreview } from "../livePreview";
import {
  Blend,
  Clip,
  clipEnd,
  Color,
  compile,
  connect,
  DEFAULT_CLIP_BEATS,
  defaultData,
  displayName,
  EffectSpec,
  emptyGraph,
  everyLabel,
  GNode,
  Graph,
  graphFromSequence,
  HEADER,
  isColor,
  isLook,
  isModifier,
  lookSpec,
  makeNode,
  migrate,
  ModValue,
  newId,
  NODE_WIDTH,
  nodeHeight,
  NodeData,
  NodeKind,
  portOffset,
  portsOf,
  PortType,
  PORT_ROW,
  removeNode,
  Sequence,
  SUMMARY,
  THUMB,
  Timeline as TimelineData,
  ValueType,
  View,
  WaveShape,
} from "./graph";
import Timeline, { PlayheadClock } from "./Timeline";
import "./nodes.css";

type Look = { name: string; effect: EffectSpec };
type Status = {
  name: string | null;
  step: number | null;
  steps: number | null;
  elapsed_seconds: number | null;
  hold_seconds: number | null;
  waiting_for_go: boolean;
};

type Selection = { kind: "node" | "wire" | "clip"; id: string } | null;

/// Something in the library that becomes a node when dropped.
type LibItem = { key: string; label: string; title: string; make: () => NodeData; thumb?: EffectSpec; kind: NodeKind };

/// A wire being drawn: one end is fixed on a port, the other follows the
/// pointer until it is let go over a port of the right kind, or a clip.
type Pending = { node: string; port: string; side: "in" | "out"; type: PortType; x: number; y: number };

const SAVE_DELAY_MS = 400;
const MIN_ZOOM = 0.25;
const MAX_ZOOM = 2;
const DRAG_THRESHOLD = 5;
export const SEQUENCES_CHANGED = "kiwi://sequences-changed";
export const PRESETS_CHANGED = "kiwi://presets-changed";

const BLENDS: { value: Blend; label: string; title: string }[] = [
  { value: "add", label: "Add", title: "Light adds up, like two lamps on one wall" },
  { value: "lighten", label: "Lighten", title: "The brighter of the two wins: colours do not wash out" },
  { value: "over", label: "Over", title: "Covers what is under it wherever it is lit" },
  { value: "multiply", label: "Mask", title: "Darkens what is under it: a white shape cuts it out" },
];
const BEAT_EVERY = [0.25, 0.5, 1, 2, 4, 8].map((value) => ({ value, label: everyLabel(value) }));
const MOD_EVERY = [0.5, 1, 2, 4, 8, 16, 32].map((value) => ({ value, label: everyLabel(value) }));
const CLIP_LENGTHS = [4, 8, 16, 32, 64].map((value) => ({ value, label: everyLabel(value) }));
const CLIP_FADES = [0, 0.5, 1, 2, 4, 8].map((value) => ({ value, label: value === 0 ? "Cut" : everyLabel(value) }));
const SHAPES: { value: WaveShape; label: string }[] = [
  { value: "sine", label: "Sine" },
  { value: "triangle", label: "Triangle" },
  { value: "ramp", label: "Ramp" },
  { value: "square", label: "Square" },
];

function savedName(name: string) {
  return name.trim() || "Untitled";
}

function freshName(sequences: Sequence[]) {
  let n = sequences.length + 1;
  while (sequences.some((s) => s.name === `Show ${n}`)) n++;
  return `Show ${n}`;
}

function wirePath(a: { x: number; y: number }, b: { x: number; y: number }) {
  const dx = Math.max(60, Math.abs(b.x - a.x) * 0.5);
  return `M ${a.x} ${a.y} C ${a.x + dx} ${a.y}, ${b.x - dx} ${b.y}, ${b.x} ${b.y}`;
}

function sameLook(a: Look, b: Look) {
  return a.name === b.name && JSON.stringify(a.effect) === JSON.stringify(b.effect);
}

function toHex({ r, g, b }: Color) {
  return `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;
}

function fromHex(hex: string, w = 0): Color {
  const n = parseInt(hex.slice(1), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255, w };
}

function formatValue(value: ModValue) {
  return typeof value === "number" ? String(Math.round(value * 100) / 100) : "";
}

function Chips<T extends string | number>({
  options,
  value,
  onChange,
}: {
  options: { value: T; label: string; title?: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  return (
    <div className="ne-chips">
      {options.map((option) => (
        <button
          key={String(option.value)}
          className={option.value === value ? "ne-chip on" : "ne-chip"}
          title={option.title}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

function Slider({ label, value, onChange }: { label: string; value: number; onChange: (value: number) => void }) {
  return (
    <label className="ne-slider">
      <span>{label}</span>
      <input type="range" min={0} max={1} step={0.01} value={value} onChange={(e) => onChange(Number(e.currentTarget.value))} />
      <span className="ne-value">{Math.round(value * 100)}%</span>
    </label>
  );
}

function NumberField({ label, value, onChange }: { label: string; value: number; onChange: (value: number) => void }) {
  return (
    <label className="ne-field">
      <span>{label}</span>
      <input
        className="ne-input"
        type="number"
        step="any"
        value={value}
        onChange={(e) => {
          const next = Number(e.currentTarget.value);
          if (Number.isFinite(next)) onChange(next);
        }}
      />
    </label>
  );
}

/// The Nodes window: a timeline of clips on top, the looks they play below,
/// built from effects, mixes, beats and modifiers that drive any parameter
/// on the tempo.
export default function NodeEditor() {
  const [sequences, setSequences] = useState<Sequence[]>([]);
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const [name, setName] = useState("");
  const [graph, setGraph] = useState<Graph | null>(null);
  /// True while the open show is still the Shows-tab version, laid out here
  /// but not yet saved as a node show.
  const [converted, setConverted] = useState(false);
  const [view, setView] = useState<View>({ x: 60, y: 40, zoom: 1 });
  const [selection, setSelection] = useState<Selection>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [ghost, setGhost] = useState<{ item: LibItem; x: number; y: number } | null>(null);
  const [dropHint, setDropHint] = useState<{ track: number; beat: number; length: number } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saving, setSaving] = useState<"saved" | "saving">("saved");
  const [timelineHeight, setTimelineHeight] = useState(() => Number(localStorage.getItem("kiwi.nodes.timeline")) || 220);

  const [effects, setEffects] = useState<string[]>([]);
  const [looks, setLooks] = useState<Look[]>([]);
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState<Status | null>(null);
  const [bpm, setBpm] = useState(120);
  const [presetName, setPresetName] = useState("");

  const canvasRef = useRef<HTMLDivElement | null>(null);
  const state = useRef({ graph, view, name, openIndex });
  state.current = { graph, view, name, openIndex };
  const saveTimer = useRef<number | null>(null);
  const dirty = useRef(false);

  const preview = useLivePreview();

  // ---------------------------------------------------------------- loading

  async function loadSequences(): Promise<Sequence[]> {
    const loaded = await invoke<Sequence[]>("get_sequences");
    setSequences(loaded);
    return loaded;
  }

  async function loadLibrary() {
    const [names, presets, mine] = await Promise.all([
      invoke<string[]>("list_effects"),
      invoke<Look[]>("get_presets_detailed"),
      invoke<Look[]>("get_my_presets"),
    ]);
    setEffects(names.filter((n) => n !== "layers"));
    setLooks([...mine, ...presets.filter((p) => !mine.some((m) => sameLook(m, p)))]);
  }

  function openFrom(list: Sequence[], index: number | null) {
    setSelection(null);
    if (index === null || !list[index]) {
      setOpenIndex(null);
      setGraph(null);
      return;
    }
    const sequence = list[index];
    const next = sequence.graph ? migrate(structuredClone(sequence.graph)) : graphFromSequence(sequence);
    setOpenIndex(index);
    setName(sequence.name);
    setGraph(next);
    setView(next.view);
    setConverted(!sequence.graph);
  }

  useEffect(() => {
    document.title = "Kiwi Light — Nodes";
    (async () => {
      const list = await loadSequences();
      const first = list.findIndex((s) => s.graph);
      openFrom(list, first >= 0 ? first : list.length > 0 ? 0 : null);
    })();
    loadLibrary();

    const timer = window.setInterval(async () => {
      const [s, tempo] = await Promise.all([
        invoke<Status>("get_sequence_status"),
        invoke<{ bpm: number; beat: number }>("get_tempo"),
      ]);
      setStatus(s);
      setBpm(tempo.bpm);
    }, 250);
    const unlisten = [
      listen(SEQUENCES_CHANGED, async () => {
        const list = await loadSequences();
        // Another window may have added or deleted shows: find this one again.
        const { name: current, openIndex: index } = state.current;
        if (index !== null && list[index]?.name !== savedName(current)) {
          const found = list.findIndex((s) => s.name === savedName(current));
          if (found >= 0) setOpenIndex(found);
          else openFrom(list, null);
        }
      }),
      listen(PRESETS_CHANGED, loadLibrary),
    ];
    return () => {
      window.clearInterval(timer);
      unlisten.forEach((p) => p.then((stop) => stop()));
      flush();
    };
  }, []);

  // ----------------------------------------------------------------- saving

  async function flush() {
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = null;
    if (!dirty.current) return;
    dirty.current = false;
    const { graph: g, view: v, name: n, openIndex: index } = state.current;
    if (!g || index === null) return;
    const compiled = compile(g);
    const sequence: Sequence = {
      name: savedName(n),
      steps: compiled.steps,
      ending: compiled.ending,
      graph: { ...g, view: v },
      show_clock: true,
    };
    await invoke("update_sequence", { index, sequence });
    setSequences((list) => list.map((s, i) => (i === index ? sequence : s)));
    setConverted(false);
    setSaving("saved");
    emit(SEQUENCES_CHANGED);
  }

  function scheduleSave() {
    dirty.current = true;
    setSaving("saving");
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(flush, SAVE_DELAY_MS);
  }

  function commit(next: Graph) {
    setGraph(next);
    state.current.graph = next;
    scheduleSave();
  }

  function setTimeline(timeline: TimelineData) {
    const current = state.current.graph;
    if (current) commit({ ...current, timeline });
  }

  function rename(next: string) {
    setName(next);
    state.current.name = next;
    scheduleSave();
  }

  // ------------------------------------------------------------------ shows

  async function openShow(index: number) {
    await flush();
    openFrom(sequences, index);
  }

  async function newShow() {
    await flush();
    const sequence: Sequence = {
      name: freshName(sequences),
      steps: [],
      ending: { type: "loop" },
      graph: emptyGraph(),
      show_clock: true,
    };
    await invoke("add_sequence", { sequence });
    const list = await loadSequences();
    openFrom(list, list.length - 1);
    emit(SEQUENCES_CHANGED);
  }

  async function play() {
    if (openIndex === null) return;
    await flush();
    await invoke("play_sequence", { index: openIndex });
  }

  async function stop() {
    await invoke("stop_sequence");
  }

  // ------------------------------------------------------------------ nodes

  function node(id: string | null | undefined) {
    return id ? graph?.nodes.find((n) => n.id === id) : undefined;
  }

  function patchData(id: string, changes: Partial<NodeData>) {
    const current = state.current.graph;
    if (!current) return;
    commit({
      ...current,
      nodes: current.nodes.map((n) => (n.id === id ? { ...n, data: { ...n.data, ...changes } as NodeData } : n)),
    });
  }

  /// Somewhere visible on the canvas for a node made from the timeline.
  function freeSpot() {
    const box = canvasRef.current?.getBoundingClientRect();
    const v = state.current.view;
    const count = state.current.graph?.nodes.length ?? 0;
    const cx = box ? (box.width / 2 - v.x) / v.zoom : 200;
    const cy = box ? (box.height / 3 - v.y) / v.zoom : 100;
    return { x: cx - NODE_WIDTH / 2 + (count % 5) * 28, y: cy + (count % 5) * 28 };
  }

  function addNode(data: NodeData, x: number, y: number): GNode | null {
    const current = state.current.graph;
    if (!current) return null;
    const created = makeNode(data, x, y);
    commit({ ...current, nodes: [...current.nodes, created] });
    setSelection({ kind: "node", id: created.id });
    return created;
  }

  function deleteSelection() {
    const current = state.current.graph;
    if (!current || !selection) return;
    if (selection.kind === "node") commit(removeNode(current, selection.id));
    else if (selection.kind === "wire") commit({ ...current, wires: current.wires.filter((w) => w.id !== selection.id) });
    else commit({ ...current, timeline: { ...current.timeline, clips: current.timeline.clips.filter((c) => c.id !== selection.id) } });
    setSelection(null);
  }

  function duplicateSelection() {
    const current = state.current.graph;
    if (!current || !selection) return;
    if (selection.kind === "node") {
      const original = node(selection.id);
      if (original) addNode(structuredClone(original.data), original.x + 30, original.y + 30);
    } else if (selection.kind === "clip") {
      const original = current.timeline.clips.find((c) => c.id === selection.id);
      if (!original) return;
      const copy: Clip = { ...original, id: newId(), start: clipEnd(original) };
      commit({ ...current, timeline: { ...current.timeline, clips: [...current.timeline.clips, copy] } });
      setSelection({ kind: "clip", id: copy.id });
    }
  }

  function showOnRig(id: string) {
    const current = state.current.graph;
    if (!current || status?.name) return;
    const spec = lookSpec(current, id);
    preview.now(spec.effect, spec.params);
  }

  function select(id: string) {
    setSelection({ kind: "node", id });
    const target = node(id);
    // Showing a look on the rig stops a playing show, so a click only does it
    // while nothing plays.
    if (target && isLook(target.data.kind)) showOnRig(id);
  }

  // -------------------------------------------------------------- timeline

  /// The beat under the pointer on a timeline lane, snapped to the beat.
  function laneAt(clientX: number, clientY: number) {
    const lane = (document.elementFromPoint(clientX, clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-lane]");
    const current = state.current.graph;
    if (!lane || !current) return null;
    const box = lane.getBoundingClientRect();
    const beat = Math.max(0, Math.round((clientX - box.left) / current.timeline.pxPerBeat));
    return { track: Number(lane.dataset.lane), beat };
  }

  function clipAt(clientX: number, clientY: number) {
    const el = (document.elementFromPoint(clientX, clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-clip]");
    return el?.dataset.clip ?? null;
  }

  /// Puts a look on the timeline: onto a clip it replaces that clip's look,
  /// onto an empty lane it starts a new clip there.
  function placeOnTimeline(graphNow: Graph, nodeId: string, clientX: number, clientY: number): Graph | null {
    const clipId = clipAt(clientX, clientY);
    if (clipId) {
      setSelection({ kind: "clip", id: clipId });
      return {
        ...graphNow,
        timeline: { ...graphNow.timeline, clips: graphNow.timeline.clips.map((c) => (c.id === clipId ? { ...c, node: nodeId } : c)) },
      };
    }
    const lane = laneAt(clientX, clientY);
    if (!lane) return null;
    const clip: Clip = { id: newId(), track: lane.track, start: lane.beat, length: DEFAULT_CLIP_BEATS, node: nodeId, fade: 0 };
    setSelection({ kind: "clip", id: clip.id });
    return { ...graphNow, timeline: { ...graphNow.timeline, clips: [...graphNow.timeline.clips, clip] } };
  }

  function updateDropHint(clientX: number, clientY: number) {
    const lane = clipAt(clientX, clientY) ? null : laneAt(clientX, clientY);
    setDropHint(lane ? { ...lane, length: DEFAULT_CLIP_BEATS } : null);
  }

  // ---------------------------------------------------------------- canvas

  function toWorld(clientX: number, clientY: number) {
    const box = canvasRef.current!.getBoundingClientRect();
    const v = state.current.view;
    return { x: (clientX - box.left - v.x) / v.zoom, y: (clientY - box.top - v.y) / v.zoom };
  }

  function overCanvas(clientX: number, clientY: number) {
    const box = canvasRef.current?.getBoundingClientRect();
    return !!box && clientX >= box.left && clientX <= box.right && clientY >= box.top && clientY <= box.bottom;
  }

  /// Runs a press to its end: `move` on every pointer move, `end` once.
  function track(move: (e: PointerEvent) => void, end: (e: PointerEvent) => void) {
    const up = (e: PointerEvent) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      document.body.classList.remove("ne-grabbing");
      end(e);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }

  function onCanvasDown(event: React.PointerEvent) {
    if (event.button !== 0 && event.button !== 1) return;
    event.preventDefault();
    const start = { x: event.clientX, y: event.clientY, view: state.current.view };
    let moved = false;
    document.body.classList.add("ne-grabbing");
    track(
      (e) => {
        if (!moved && Math.hypot(e.clientX - start.x, e.clientY - start.y) < DRAG_THRESHOLD) return;
        moved = true;
        setView({ ...start.view, x: start.view.x + e.clientX - start.x, y: start.view.y + e.clientY - start.y });
      },
      () => {
        if (!moved) setSelection(null);
        else scheduleSave();
      },
    );
  }

  function onNodeDown(event: React.PointerEvent, id: string) {
    if (event.button !== 0) return;
    event.stopPropagation();
    event.preventDefault();
    const target = node(id);
    if (!target) return;
    const start = { x: event.clientX, y: event.clientY, nx: target.x, ny: target.y };
    let moved = false;
    track(
      (e) => {
        if (!moved && Math.hypot(e.clientX - start.x, e.clientY - start.y) < DRAG_THRESHOLD) return;
        if (!moved) document.body.classList.add("ne-grabbing");
        moved = true;
        const zoom = state.current.view.zoom;
        const current = state.current.graph!;
        const next = {
          ...current,
          nodes: current.nodes.map((n) =>
            n.id === id
              ? { ...n, x: Math.round(start.nx + (e.clientX - start.x) / zoom), y: Math.round(start.ny + (e.clientY - start.y) / zoom) }
              : n,
          ),
        };
        state.current.graph = next;
        setGraph(next);
      },
      () => {
        if (moved) scheduleSave();
        else select(id);
      },
    );
  }

  function onPortDown(event: React.PointerEvent, id: string, port: string, side: "in" | "out", type: PortType) {
    if (event.button !== 0 || !graph) return;
    event.stopPropagation();
    event.preventDefault();
    let fixed = { node: id, port, side };
    let working = graph;

    // Grabbing a plugged input picks its wire up from the far end, to plug it
    // somewhere else or drop it on nothing to unplug it.
    if (side === "in") {
      const wire = graph.wires.find((w) => w.to === id && w.toPort === port);
      if (wire) {
        working = { ...graph, wires: graph.wires.filter((w) => w.id !== wire.id) };
        setGraph(working);
        state.current.graph = working;
        fixed = { node: wire.from, port: wire.fromPort, side: "out" };
      }
    }

    setPending({ ...fixed, type, ...toWorld(event.clientX, event.clientY) });
    document.body.classList.add("ne-grabbing");

    track(
      (e) => {
        setPending((p) => (p ? { ...p, ...toWorld(e.clientX, e.clientY) } : p));
        if (type === "look" && fixed.side === "out") updateDropHint(e.clientX, e.clientY);
      },
      (e) => {
        setPending(null);
        setDropHint(null);
        const hit = (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-port]");
        let next = working;
        if (hit) {
          const other = { node: hit.dataset.node!, port: hit.dataset.port!, side: hit.dataset.side as "in" | "out" };
          if (other.side !== fixed.side) {
            const [from, to] = fixed.side === "out" ? [fixed, other] : [other, fixed];
            const result = connect(working, from.node, from.port, to.node, to.port);
            if ("graph" in result) next = result.graph;
            else if (result.error) flash(result.error);
          }
        } else if (type === "look" && fixed.side === "out") {
          next = placeOnTimeline(working, fixed.node, e.clientX, e.clientY) ?? working;
        }
        if (next !== graph) commit(next);
      },
    );
  }

  function flash(message: string) {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 2800);
  }

  // Wheel zooms around the pointer. Not a React handler: those are passive,
  // and the page must not scroll instead.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    function onWheel(event: WheelEvent) {
      event.preventDefault();
      const box = canvas!.getBoundingClientRect();
      const mx = event.clientX - box.left;
      const my = event.clientY - box.top;
      setView((v) => {
        const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, v.zoom * Math.exp(-event.deltaY * 0.0015)));
        return { zoom, x: mx - ((mx - v.x) * zoom) / v.zoom, y: my - ((my - v.y) * zoom) / v.zoom };
      });
      dirty.current = true;
    }
    canvas.addEventListener("wheel", onWheel, { passive: false });
    return () => canvas.removeEventListener("wheel", onWheel);
  }, [graph !== null]);

  function fit() {
    const canvas = canvasRef.current;
    if (!graph || !canvas || graph.nodes.length === 0) return;
    const left = Math.min(...graph.nodes.map((n) => n.x));
    const top = Math.min(...graph.nodes.map((n) => n.y));
    const right = Math.max(...graph.nodes.map((n) => n.x + NODE_WIDTH));
    const bottom = Math.max(...graph.nodes.map((n) => n.y + nodeHeight(n, portsOf(n, graph, null))));
    const box = canvas.getBoundingClientRect();
    const zoom = Math.min(1.2, Math.max(MIN_ZOOM, Math.min((box.width - 80) / (right - left), (box.height - 80) / (bottom - top))));
    setView({ zoom, x: (box.width - (right - left) * zoom) / 2 - left * zoom, y: (box.height - (bottom - top) * zoom) / 2 - top * zoom });
    scheduleSave();
  }

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      if (event.key === "Delete" || event.key === "Backspace") {
        event.preventDefault();
        deleteSelection();
      } else if (event.key === "d" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        duplicateSelection();
      } else if (event.key === "f" && !event.ctrlKey) {
        fit();
      } else if (event.key === "Escape") {
        setSelection(null);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  function onSplitterDown(event: React.PointerEvent) {
    event.preventDefault();
    const startY = event.clientY;
    const startHeight = timelineHeight;
    let latest = startHeight;
    track(
      (e) => {
        latest = Math.min(520, Math.max(120, startHeight + e.clientY - startY));
        setTimelineHeight(latest);
      },
      () => localStorage.setItem("kiwi.nodes.timeline", String(latest)),
    );
  }

  // --------------------------------------------------------------- library

  const library = useMemo(() => {
    const item = (kind: NodeKind, label: string, title: string): LibItem => ({ key: kind, kind, label, title, make: () => defaultData(kind) });
    const combine = [
      item("mix", "Mix", "Puts one look over another: Add, Lighten, Over or Mask"),
      item("beat", "Beat", "Makes a look hit on the tempo: flashes, pumps or breathes"),
    ];
    const modifiers = [
      item("alternate", "Alternate", "Switches a parameter between values every few beats: fast/slow, red/blue"),
      item("random", "Random", "A new random number or colour every few beats"),
      item("wave", "Wave", "Swings a number between two values over a few beats"),
    ];
    const presets: LibItem[] = looks.map((look, i) => ({
      key: `preset-${i}`,
      kind: "effect",
      label: look.name,
      title: `Preset · ${effectLabel(look.effect.effect)}`,
      thumb: look.effect,
      make: () => ({ kind: "effect", name: look.name, effect: look.effect.effect, params: structuredClone(look.effect.params ?? {}) }),
    }));
    return { combine, modifiers, presets };
  }, [looks]);

  const effectGroups = useMemo(
    () =>
      effectsByCategory(effects.filter((n) => effectLabel(n).toLowerCase().includes(filter.toLowerCase()))).map(
        ({ category, effects: names }) => ({
          category,
          items: names.map<LibItem>((n) => ({
            key: `effect-${n}`,
            kind: "effect",
            label: effectLabel(n),
            title: effectLabel(n),
            thumb: { effect: n, params: defaultParamsFor(n) },
            make: () => ({ kind: "effect", name: effectLabel(n), effect: n, params: defaultParamsFor(n) }),
          })),
        }),
      ),
    [effects, filter],
  );

  /// Drops a library item where the pointer is: on the canvas it becomes a
  /// node; a look let go on the timeline also becomes a clip playing it.
  function dropItem(item: LibItem, clientX: number, clientY: number) {
    const current = state.current.graph;
    if (!current) return;
    const data = item.make();
    if (isLook(data.kind) && (clipAt(clientX, clientY) || laneAt(clientX, clientY))) {
      const spot = freeSpot();
      const created = makeNode(data, spot.x, spot.y);
      const placed = placeOnTimeline({ ...current, nodes: [...current.nodes, created] }, created.id, clientX, clientY);
      if (placed) commit(placed);
      return;
    }
    if (!overCanvas(clientX, clientY)) return;
    const at = toWorld(clientX, clientY);
    addNode(data, at.x - NODE_WIDTH / 2, at.y - HEADER / 2);
  }

  /// Double-click: a look goes at the end of the first track, anything else
  /// in the middle of the canvas.
  function addQuickly(item: LibItem) {
    const current = state.current.graph;
    if (!current) return;
    const spot = freeSpot();
    const created = makeNode(item.make(), spot.x, spot.y);
    if (!isLook(created.data.kind)) {
      commit({ ...current, nodes: [...current.nodes, created] });
      setSelection({ kind: "node", id: created.id });
      return;
    }
    const start = Math.max(0, ...current.timeline.clips.filter((c) => c.track === 0).map(clipEnd));
    const clip: Clip = { id: newId(), track: 0, start, length: DEFAULT_CLIP_BEATS, node: created.id, fade: 0 };
    commit({
      ...current,
      nodes: [...current.nodes, created],
      timeline: { ...current.timeline, clips: [...current.timeline.clips, clip] },
    });
    setSelection({ kind: "clip", id: clip.id });
  }

  function onItemDown(event: React.PointerEvent, item: LibItem) {
    if (event.button !== 0) return;
    event.preventDefault();
    const start = { x: event.clientX, y: event.clientY };
    let started = false;
    track(
      (e) => {
        if (!started && Math.hypot(e.clientX - start.x, e.clientY - start.y) < DRAG_THRESHOLD) return;
        if (!started) document.body.classList.add("ne-grabbing");
        started = true;
        setGhost({ item, x: e.clientX, y: e.clientY });
        if (isLook(item.kind)) updateDropHint(e.clientX, e.clientY);
      },
      (e) => {
        setGhost(null);
        setDropHint(null);
        if (started && e.type === "pointerup") dropItem(item, e.clientX, e.clientY);
        else if (!started && item.thumb && !status?.name) preview.now(item.thumb.effect, item.thumb.params);
      },
    );
  }

  function libTile(item: LibItem) {
    return (
      <div
        key={item.key}
        className={`ne-tile${item.thumb ? "" : ` ne-tile-kind ne-kind-${item.kind}`}`}
        title={`${item.title}\nDrag onto the timeline or the canvas · double-click to add`}
        onPointerDown={(e) => onItemDown(e, item)}
        onDoubleClick={() => addQuickly(item)}
      >
        {item.thumb ? <EffectThumbnail effect={item.thumb.effect} params={item.thumb.params ?? {}} /> : <span className="ne-tile-dot" />}
        <span className="ne-tile-name">{item.label}</span>
      </div>
    );
  }

  // ------------------------------------------------------------- rendering

  const compiled = useMemo(() => (graph ? compile(graph) : null), [graph]);
  const running = status?.name ?? null;
  const isRunning = running !== null && running === savedName(name);
  const problemNodes = new Set(compiled?.problems.map((p) => p.node).filter(Boolean));
  const selectedNode = selection?.kind === "node" ? node(selection.id) : undefined;
  const selectedClip = selection?.kind === "clip" ? graph?.timeline.clips.find((c) => c.id === selection.id) : undefined;
  const linkedNode = selectedNode?.id ?? null;
  const attachedNode = selectedClip?.node ?? null;

  /// While a modifier's wire is drawn, look nodes show the parameters it
  /// could drive.
  const reveal = useMemo(() => {
    if (!pending || pending.type !== "value" || pending.side !== "out" || !graph) return null;
    const source = graph.nodes.find((n) => n.id === pending.node);
    if (!source) return null;
    const drives = graph.wires.some((w) => w.from === source.id);
    if (!drives) return "any" as const;
    return source.data.kind === "alternate" || source.data.kind === "random" ? source.data.valueType : ("number" as const);
  }, [pending, graph]);

  const playhead: PlayheadClock | null = useMemo(() => {
    if (!isRunning || !compiled || status?.step == null || status.elapsed_seconds == null) return null;
    const segment = compiled.segments[status.step];
    if (!segment) return null;
    return { beat: segment.start + (status.elapsed_seconds * bpm) / 60, at: performance.now(), bpm };
  }, [status, isRunning, compiled, bpm]);

  const specCache = useMemo(() => new Map<string, EffectSpec>(), [graph]);
  function specOf(id: string): EffectSpec | null {
    if (!graph) return null;
    if (!specCache.has(id)) specCache.set(id, lookSpec(graph, id));
    return specCache.get(id)!;
  }

  function subtitle(n: GNode): string {
    const d = n.data;
    switch (d.kind) {
      case "effect":
        return effectLabel(d.effect);
      case "mix":
        return `${BLENDS.find((b) => b.value === d.blend)?.label} · ${Math.round(d.opacity * 100)}%`;
      case "beat":
      case "alternate":
      case "random":
      case "wave":
        return `every ${everyLabel(d.every)}`;
    }
  }

  function modifierSummary(n: GNode) {
    const d = n.data;
    if (d.kind === "alternate") {
      return (
        <span className="ne-mod-values">
          {d.values.map((v, i) =>
            isColor(v) ? (
              <span key={i} className="ne-swatch" style={{ background: toHex(v) }} />
            ) : (
              <span key={i} className="ne-mod-number">
                {formatValue(v)}
              </span>
            ),
          )}
        </span>
      );
    }
    if (d.kind === "random") {
      return d.valueType === "color" ? (
        <span className="ne-mod-values">
          <span className="ne-swatch rainbow" /> any colour
        </span>
      ) : (
        <span className="ne-mod-number">
          {formatValue(d.min)} – {formatValue(d.max)}
        </span>
      );
    }
    if (d.kind === "wave") {
      return (
        <span className="ne-mod-number">
          {d.shape} {formatValue(d.min)} ↔ {formatValue(d.max)}
        </span>
      );
    }
    return null;
  }

  function renderNode(n: GNode) {
    const ports = portsOf(n, graph!, reveal);
    const height = nodeHeight(n, ports);
    const look = isLook(n.data.kind);
    const rows = Math.max(ports.inputs.length, ports.outputs.length, 1);
    const bodyTop = HEADER + 6 + rows * PORT_ROW + 2;
    const connected = (side: "in" | "out", port: string) =>
      graph!.wires.some((w) => (side === "in" ? w.to === n.id && w.toPort === port : w.from === n.id && w.fromPort === port));
    const classes = [
      "ne-node",
      `ne-kind-${n.data.kind}`,
      selection?.kind === "node" && selection.id === n.id ? "selected" : "",
      attachedNode === n.id ? "attached" : "",
      problemNodes.has(n.id) ? "problem" : "",
    ].join(" ");
    const spec = look ? specOf(n.id) : null;

    return (
      <div
        key={n.id}
        data-node-id={n.id}
        className={classes}
        style={{ left: n.x, top: n.y, width: NODE_WIDTH, height }}
        onPointerDown={(e) => onNodeDown(e, n.id)}
      >
        <div className="ne-node-head" style={{ height: HEADER }}>
          <span className="ne-node-accent" />
          <span className="ne-node-title">{displayName(n)}</span>
          <span className="ne-node-sub">{subtitle(n)}</span>
        </div>
        {[...ports.inputs.map((p) => ({ p, side: "in" as const })), ...ports.outputs.map((p) => ({ p, side: "out" as const }))].map(
          ({ p, side }) => {
            const offset = portOffset(ports, side, p.id);
            const wired = connected(side, p.id);
            return (
              <div key={`${side}-${p.id}`} className={`ne-port-row ${side}`} style={{ top: offset.y - PORT_ROW / 2, height: PORT_ROW }}>
                <span
                  className={`ne-port ${p.type} ${p.valueType ?? ""} ${side}${wired ? " plugged" : ""}`}
                  data-port={p.id}
                  data-node={n.id}
                  data-side={side}
                  onPointerDown={(e) => onPortDown(e, n.id, p.id, side, p.type)}
                />
                <span className={`ne-port-label${p.type === "value" && side === "in" ? " param" : ""}`}>{p.label}</span>
              </div>
            );
          },
        )}
        {look ? (
          <div className="ne-node-thumb" style={{ top: bodyTop, height: THUMB }}>
            {spec && <EffectThumbnail effect={spec.effect} params={spec.params} />}
          </div>
        ) : (
          <div className="ne-node-summary" style={{ top: bodyTop, height: SUMMARY }}>
            {modifierSummary(n)}
          </div>
        )}
      </div>
    );
  }

  function renderWires() {
    if (!graph) return null;
    return graph.wires.map((w) => {
      const from = node(w.from);
      const to = node(w.to);
      if (!from || !to) return null;
      const a = portOffset(portsOf(from, graph, reveal), "out", w.fromPort);
      const b = portOffset(portsOf(to, graph, reveal), "in", w.toPort);
      const type = w.fromPort === "value" ? "value" : "look";
      const d = wirePath({ x: from.x + a.x, y: from.y + a.y }, { x: to.x + b.x, y: to.y + b.y });
      const selected = selection?.kind === "wire" && selection.id === w.id;
      return (
        <g key={w.id}>
          <path
            className="ne-wire-hit"
            d={d}
            onPointerDown={(e) => {
              e.stopPropagation();
              if (e.altKey) commit({ ...graph, wires: graph.wires.filter((x) => x.id !== w.id) });
              else setSelection({ kind: "wire", id: w.id });
            }}
          />
          <path className={`ne-wire ${type}${selected ? " selected" : ""}`} d={d} />
        </g>
      );
    });
  }

  function renderPending() {
    if (!pending || !graph) return null;
    const fixedNode = node(pending.node);
    if (!fixedNode) return null;
    const offset = portOffset(portsOf(fixedNode, graph, reveal), pending.side, pending.port);
    const fixed = { x: fixedNode.x + offset.x, y: fixedNode.y + offset.y };
    const loose = { x: pending.x, y: pending.y };
    const d = pending.side === "out" ? wirePath(fixed, loose) : wirePath(loose, fixed);
    return <path className={`ne-wire ${pending.type} pending`} d={d} />;
  }

  // -------------------------------------------------------------- inspector

  async function saveAsPreset(id: string) {
    const current = state.current.graph;
    const target = node(id);
    if (!current || !target) return;
    const spec = lookSpec(current, id);
    const label = presetName.trim() || displayName(target);
    await invoke("add_preset", { name: label, effect: spec.effect, params: spec.params });
    emit(PRESETS_CHANGED);
    setPresetName("");
    flash(`Saved "${label}" in your presets`);
    loadLibrary();
  }

  function patchClip(id: string, changes: Partial<Clip>) {
    const current = state.current.graph;
    if (!current) return;
    setTimeline({ ...current.timeline, clips: current.timeline.clips.map((c) => (c.id === id ? { ...c, ...changes } : c)) });
  }

  /// What a node's parameters are driven by, for the inspector.
  function drivenBy(n: GNode) {
    if (!graph) return [];
    return graph.wires
      .filter((w) => w.to === n.id && w.toPort.startsWith("p:"))
      .flatMap((w) => {
        const modifier = node(w.from);
        return modifier ? [{ key: w.toPort.slice(2), modifier }] : [];
      });
  }

  function valueEditor(value: ModValue, onChange: (value: ModValue) => void) {
    return isColor(value) ? (
      <input type="color" className="ne-color" value={toHex(value)} onChange={(e) => onChange(fromHex(e.currentTarget.value, value.w))} />
    ) : (
      <input
        className="ne-input ne-mod-input"
        type="number"
        step="any"
        value={value}
        onChange={(e) => {
          const next = Number(e.currentTarget.value);
          if (Number.isFinite(next)) onChange(next);
        }}
      />
    );
  }

  function typeChips(n: GNode, valueType: ValueType) {
    const drives = graph!.wires.some((w) => w.from === n.id);
    if (drives) return <p className="ne-hint">Drives {valueType === "color" ? "colours" : "numbers"}.</p>;
    return (
      <Chips
        options={[
          { value: "number" as ValueType, label: "Numbers" },
          { value: "color" as ValueType, label: "Colours" },
        ]}
        value={valueType}
        onChange={(next) => {
          if (n.data.kind === "alternate") {
            patchData(n.id, {
              valueType: next,
              values: next === "color" ? [{ r: 255, g: 0, b: 80, w: 0 }, { r: 0, g: 120, b: 255, w: 0 }] : [0.5, 2],
            });
          } else patchData(n.id, { valueType: next });
        }}
      />
    );
  }

  function renderModifierInspector(n: GNode) {
    const d = n.data;
    if (d.kind !== "alternate" && d.kind !== "random" && d.kind !== "wave") return null;
    const targets = graph!.wires
      .filter((w) => w.from === n.id)
      .flatMap((w) => {
        const target = node(w.to);
        return target ? [`${displayName(target)} · ${paramMetaFor(w.toPort.slice(2)).label}`] : [];
      });
    return (
      <>
        <div className="ne-section-title">{d.kind === "wave" ? "One swing every" : "Changes every"}</div>
        <Chips options={MOD_EVERY} value={d.every} onChange={(every) => patchData(n.id, { every })} />

        {d.kind === "alternate" && (
          <>
            <div className="ne-section-title">Values, in turn</div>
            {typeChips(n, d.valueType)}
            {d.values.map((value, i) => (
              <div key={i} className="ne-row ne-mod-row">
                <span className="ne-mod-index">{i + 1}</span>
                {valueEditor(value, (v) => patchData(n.id, { values: d.values.map((x, j) => (j === i ? v : x)) }))}
                {d.values.length > 2 && (
                  <button className="ne-chip" onClick={() => patchData(n.id, { values: d.values.filter((_, j) => j !== i) })}>
                    ✕
                  </button>
                )}
              </div>
            ))}
            {d.values.length < 8 && (
              <button
                className="ne-btn"
                onClick={() => patchData(n.id, { values: [...d.values, structuredClone(d.values[d.values.length - 1])] })}
              >
                ＋ Value
              </button>
            )}
          </>
        )}

        {d.kind === "random" && (
          <>
            <div className="ne-section-title">Draws</div>
            {typeChips(n, d.valueType)}
            {d.valueType === "number" ? (
              <div className="ne-row">
                <NumberField label="From" value={d.min} onChange={(min) => patchData(n.id, { min })} />
                <NumberField label="to" value={d.max} onChange={(max) => patchData(n.id, { max })} />
              </div>
            ) : (
              <p className="ne-hint">A new, fully saturated colour each time.</p>
            )}
          </>
        )}

        {d.kind === "wave" && (
          <>
            <div className="ne-section-title">Shape</div>
            <Chips options={SHAPES} value={d.shape} onChange={(shape) => patchData(n.id, { shape })} />
            <div className="ne-row">
              <NumberField label="From" value={d.min} onChange={(min) => patchData(n.id, { min })} />
              <NumberField label="to" value={d.max} onChange={(max) => patchData(n.id, { max })} />
            </div>
            <p className="ne-hint">Smooth on colours, mix amounts and positions. On a speed the look may jump as it changes.</p>
          </>
        )}

        <div className="ne-section-title">Drives</div>
        {targets.length === 0 ? (
          <p className="ne-hint">Nothing yet. Drag from its output onto a look node: the node shows its parameters.</p>
        ) : (
          <ul className="ne-help">
            {targets.map((t, i) => (
              <li key={i}>{t}</li>
            ))}
          </ul>
        )}
      </>
    );
  }

  function renderClipInspector(clip: Clip) {
    const attached = node(clip.node);
    const spec = attached ? specOf(attached.id) : null;
    return (
      <div className="ne-inspector-body">
        <div className="ne-inspector-head">
          <span className="ne-node-accent" />
          <span>Clip</span>
          <span className="ne-node-sub">
            track {clip.track + 1} · bar {Math.floor(clip.start / 4) + 1}
            {clip.start % 4 ? ` beat ${(clip.start % 4) + 1}` : ""}
          </span>
        </div>
        {spec && (
          <div className="ne-viewer">
            <EffectThumbnail effect={spec.effect} params={spec.params} />
          </div>
        )}
        <div className="ne-section-title">Plays</div>
        {attached ? (
          <button className="ne-btn" onClick={() => setSelection({ kind: "node", id: attached.id })}>
            {displayName(attached)} — show its node
          </button>
        ) : (
          <p className="ne-hint">Nothing: drag a look output from the canvas onto this clip, or a preset from the left.</p>
        )}
        <div className="ne-section-title">Length</div>
        <Chips options={CLIP_LENGTHS} value={clip.length} onChange={(length) => patchClip(clip.id, { length, fade: Math.min(clip.fade, length) })} />
        <NumberField label="Beats" value={clip.length} onChange={(length) => length > 0 && patchClip(clip.id, { length })} />
        <div className="ne-section-title">Comes in</div>
        <Chips options={CLIP_FADES} value={clip.fade} onChange={(fade) => patchClip(clip.id, { fade: Math.min(fade, clip.length) })} />
        <div className="ne-row ne-node-actions">
          <button className="ne-btn" onClick={duplicateSelection}>
            Duplicate after
          </button>
          <button className="ne-btn danger" onClick={deleteSelection}>
            Delete
          </button>
        </div>
      </div>
    );
  }

  function renderInspector() {
    if (!graph) return null;
    if (selectedClip) return renderClipInspector(selectedClip);
    if (!selectedNode) {
      return (
        <div className="ne-inspector-body">
          <div className="ne-section-title">Show</div>
          <input className="ne-input" value={name} onChange={(e) => rename(e.currentTarget.value)} placeholder="Show name" />
          <p className="ne-hint">Give it the name of an OBS scene and that scene starts it.</p>
          <div className="ne-section-title">Check</div>
          {compiled && compiled.problems.length === 0 && <p className="ne-ok">Ready to play</p>}
          {compiled?.problems.map((p, i) => (
            <button
              key={i}
              className="ne-problem"
              onClick={() => {
                if (p.node) setSelection({ kind: "node", id: p.node });
                else if (p.clip) setSelection({ kind: "clip", id: p.clip });
              }}
            >
              {p.message}
            </button>
          ))}
          <div className="ne-section-title">How it works</div>
          <ul className="ne-help">
            <li>Drop presets and effects on the timeline: each becomes a clip, and a node below.</li>
            <li>Clips on several tracks at the same time play stacked.</li>
            <li>Build looks below: Mix and Beat combine them. Drag a look's output onto a clip to make it play there.</li>
            <li>Modifiers change a parameter on the beat: drag from a modifier onto a look node and let go on the parameter.</li>
            <li>Delete removes · Ctrl+D duplicates · F fits the view · Alt-click cuts a wire · T taps the tempo.</li>
          </ul>
        </div>
      );
    }

    const n = selectedNode;
    const d = n.data;
    const spec = isLook(d.kind) ? specOf(n.id) : null;
    const driven = drivenBy(n);

    return (
      <div className="ne-inspector-body">
        <div className={`ne-inspector-head ne-kind-${d.kind}`}>
          <span className="ne-node-accent" />
          <span>{displayName(n)}</span>
          <span className="ne-node-sub">{subtitle(n)}</span>
        </div>

        {spec && (
          <div className="ne-viewer">
            <EffectThumbnail effect={spec.effect} params={spec.params} />
            <button className="ne-btn" onClick={() => preview.now(spec.effect, spec.params)} title="Put it on the rig now">
              ◉ On the rig
            </button>
          </div>
        )}

        {driven.length > 0 && (
          <div className="ne-driven">
            {driven.map(({ key, modifier }) => (
              <button key={key} className="ne-driven-row" onClick={() => setSelection({ kind: "node", id: modifier.id })}>
                <span className="ne-dot-value" />
                {paramMetaFor(key).label} ← {displayName(modifier)}
              </button>
            ))}
          </div>
        )}

        {d.kind === "effect" && (
          <>
            <input className="ne-input" value={d.name} onChange={(e) => patchData(n.id, { name: e.currentTarget.value })} placeholder="Name" />
            <ParamsForm
              effect={d.effect}
              params={d.params}
              onChange={(params) => {
                patchData(n.id, { params });
                if (!status?.name) preview.schedule(d.effect, params);
              }}
            />
          </>
        )}

        {d.kind === "mix" && (
          <>
            <div className="ne-section-title">Blend</div>
            <Chips options={BLENDS} value={d.blend} onChange={(blend) => patchData(n.id, { blend })} />
            <p className="ne-hint">{BLENDS.find((b) => b.value === d.blend)?.title}. "Over" goes on top of "Under".</p>
            <Slider label="Amount" value={d.opacity} onChange={(opacity) => patchData(n.id, { opacity })} />
          </>
        )}

        {d.kind === "beat" && (
          <>
            <div className="ne-section-title">Hits every</div>
            <Chips options={BEAT_EVERY} value={d.every} onChange={(every) => patchData(n.id, { every })} />
            <Slider label="Decay" value={d.decay} onChange={(decay) => patchData(n.id, { decay })} />
            <Slider label="Floor" value={d.floor} onChange={(floor) => patchData(n.id, { floor })} />
            <p className="ne-hint">Short decay is a strobe on the beat, long decay a pump. Floor keeps the look glowing between hits.</p>
          </>
        )}

        {isModifier(d.kind) && renderModifierInspector(n)}

        {isLook(d.kind) && (
          <div className="ne-preset-save">
            <div className="ne-section-title">Keep this look</div>
            <div className="ne-row">
              <input className="ne-input" value={presetName} onChange={(e) => setPresetName(e.currentTarget.value)} placeholder={displayName(n)} />
              <button className="ne-btn" onClick={() => saveAsPreset(n.id)}>
                Save preset
              </button>
            </div>
          </div>
        )}

        <div className="ne-row ne-node-actions">
          <button className="ne-btn" onClick={duplicateSelection}>
            Duplicate
          </button>
          <button className="ne-btn danger" onClick={deleteSelection}>
            Delete
          </button>
        </div>
      </div>
    );
  }

  // ----------------------------------------------------------------- layout

  const grid = 24 * view.zoom;

  return (
    <div className="ne-root">
      <header className="ne-topbar">
        <span className="ne-brand">
          KIWI<b>LIGHT</b> <i>NODES</i>
        </span>
        <nav className="ne-tabs">
          {sequences.map((s, i) => (
            <button
              key={i}
              className={`ne-tab${i === openIndex ? " on" : ""}${running === s.name ? " live" : ""}`}
              onClick={() => openShow(i)}
              title={s.graph ? "Built with nodes" : "Built in the Shows tab: opens here as clips"}
            >
              {s.graph ? "◆" : "◇"} {s.name}
            </button>
          ))}
          <button className="ne-tab ne-tab-new" onClick={newShow} title="A new show built with nodes">
            ＋
          </button>
        </nav>
        <div className="ne-transport">
          {isRunning ? (
            <button className="ne-btn ne-stop" onClick={stop}>
              ■ Stop
            </button>
          ) : (
            <button className="ne-btn ne-play" onClick={play} disabled={!compiled || compiled.steps.length === 0}>
              ▶ Play
            </button>
          )}
          <TempoBar />
        </div>
      </header>

      <div className="ne-main">
        <aside className="ne-library">
          <div className="ne-section-title">Combine</div>
          <div className="ne-tiles small">{library.combine.map(libTile)}</div>
          <div className="ne-section-title">Modifiers</div>
          <div className="ne-tiles small">{library.modifiers.map(libTile)}</div>
          <div className="ne-section-title">Presets</div>
          <div className="ne-tiles">{library.presets.map(libTile)}</div>
          {library.presets.length === 0 && <p className="ne-hint">Looks you save show up here.</p>}
          <div className="ne-section-title">Effects</div>
          <input className="ne-input" value={filter} onChange={(e) => setFilter(e.currentTarget.value)} placeholder="Search effects…" />
          {effectGroups.map(({ category, items }) => (
            <div key={category}>
              <div className="ne-group">{category}</div>
              <div className="ne-tiles">{items.map(libTile)}</div>
            </div>
          ))}
        </aside>

        <section className="ne-stage">
          {graph ? (
            <>
              <div className="ne-timeline-dock" style={{ height: timelineHeight }}>
                <Timeline
                  timeline={graph.timeline}
                  nodes={graph.nodes}
                  specOf={specOf}
                  selectedClip={selectedClip?.id ?? null}
                  linkedNode={linkedNode}
                  playhead={playhead}
                  dropHint={dropHint}
                  onChange={setTimeline}
                  onSelectClip={(id) => setSelection(id ? { kind: "clip", id } : null)}
                />
              </div>
              <div className="ne-splitter" onPointerDown={onSplitterDown} title="Drag to resize the timeline" />
              <div
                ref={canvasRef}
                className={`ne-canvas${pending ? ` connecting connecting-${pending.type} from-${pending.side}` : ""}${ghost ? " receiving" : ""}`}
                style={{
                  backgroundSize: `${grid}px ${grid}px, ${grid * 4}px ${grid * 4}px, ${grid * 4}px ${grid * 4}px`,
                  backgroundPosition: `${view.x}px ${view.y}px`,
                }}
                onPointerDown={onCanvasDown}
              >
                <div className="ne-world" style={{ transform: `translate(${view.x}px, ${view.y}px) scale(${view.zoom})` }}>
                  <svg className="ne-wires" width="1" height="1">
                    {renderWires()}
                    {renderPending()}
                  </svg>
                  {graph.nodes.map(renderNode)}
                </div>
                {graph.nodes.length === 0 && (
                  <div className="ne-canvas-empty">Looks dropped on the timeline land here. Combine them, and add modifiers.</div>
                )}
                {converted && <div className="ne-banner">Laid out from the Shows tab. Your first change here saves it as a node show.</div>}
                {notice && <div className="ne-toast">{notice}</div>}
              </div>
            </>
          ) : (
            <div className="ne-empty">
              <p>No show open.</p>
              <button className="ne-btn ne-play" onClick={newShow}>
                ＋ New node show
              </button>
            </div>
          )}
          <footer className="ne-status">
            <span className={compiled && compiled.problems.length > 0 ? "warn" : "ok"}>
              {compiled ? (compiled.problems.length === 0 ? "● Ready" : `▲ ${compiled.problems[0].message}`) : ""}
            </span>
            <span>{graph ? `${graph.timeline.clips.length} clips` : ""}</span>
            <span>{graph ? `${graph.nodes.length} nodes` : ""}</span>
            <span>{saving === "saving" ? "Saving…" : "Saved"}</span>
            <span className="ne-zoom" onClick={fit} title="Fit the view (F)">
              {Math.round(view.zoom * 100)}%
            </span>
          </footer>
        </section>

        <aside className="ne-inspector">{renderInspector()}</aside>
      </div>

      {ghost &&
        createPortal(
          <div className="ne-ghost" style={{ left: ghost.x, top: ghost.y }}>
            {ghost.item.thumb && <EffectThumbnail effect={ghost.item.thumb.effect} params={ghost.item.thumb.params ?? {}} />}
            <span>{ghost.item.label}</span>
          </div>,
          document.body,
        )}
    </div>
  );
}
