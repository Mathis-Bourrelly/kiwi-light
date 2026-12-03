import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { defaultParamsFor, effectLabel, effectsByCategory } from "../effectDefaults";
import EffectThumbnail from "../EffectThumbnail";
import ParamsForm from "../ParamsForm";
import TempoBar from "../TempoBar";
import { useLivePreview } from "../livePreview";
import {
  Blend,
  compile,
  connect,
  defaultData,
  displayName,
  EffectSpec,
  emptyGraph,
  GNode,
  Graph,
  graphFromSequence,
  hasThumb,
  HEADER,
  lookSpec,
  makeNode,
  NODE_WIDTH,
  nodeHeight,
  NodeData,
  NodeKind,
  portDef,
  portOffset,
  portPoint,
  portsOf,
  PortType,
  PORT_ROW,
  removeNode,
  THUMB,
  Sequence,
  View,
} from "./graph";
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

type Selection = { kind: "node"; id: string } | { kind: "wire"; id: string } | null;

/// Something in the library that becomes a node when dropped.
type LibItem = { key: string; label: string; title: string; make: () => NodeData; thumb?: EffectSpec };

/// A wire being drawn: one end is fixed on a port, the other follows the
/// pointer until it is let go over a port of the right kind.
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
const EVERY = [
  { value: 0.25, label: "¼" },
  { value: 0.5, label: "½" },
  { value: 1, label: "1" },
  { value: 2, label: "2" },
  { value: 4, label: "Bar" },
  { value: 8, label: "2 bars" },
];
const BEAT_HOLDS = [1, 2, 4, 8, 16, 32];
const SECOND_HOLDS = [1, 2, 4, 8, 16, 30];

function savedName(name: string) {
  return name.trim() || "Untitled";
}

function freshName(sequences: Sequence[]) {
  let n = sequences.length + 1;
  while (sequences.some((s) => s.name === `Show ${n}`)) n++;
  return `Show ${n}`;
}

function wirePath(a: { x: number; y: number }, b: { x: number; y: number }, type: PortType = "look") {
  // A time wire running backwards — a loop back to an earlier step — goes
  // round underneath instead of cutting back through the nodes it links.
  if (type === "flow" && b.x < a.x + 40) {
    const low = Math.max(a.y, b.y) + 150;
    const mid = (a.x + b.x) / 2;
    return `M ${a.x} ${a.y} C ${a.x + 90} ${a.y}, ${a.x + 90} ${low}, ${mid} ${low} C ${b.x - 90} ${low}, ${b.x - 90} ${b.y}, ${b.x} ${b.y}`;
  }
  const dx = Math.max(60, Math.abs(b.x - a.x) * 0.5);
  return `M ${a.x} ${a.y} C ${a.x + dx} ${a.y}, ${b.x - dx} ${b.y}, ${b.x} ${b.y}`;
}

function sameLook(a: Look, b: Look) {
  return a.name === b.name && JSON.stringify(a.effect) === JSON.stringify(b.effect);
}

function Chips<T extends string | number | null>({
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

/// The Nodes window: shows built as a graph, with looks combined in space
/// (Mix, Beat) and steps chained in time, on the show's tempo.
export default function NodeEditor() {
  const [sequences, setSequences] = useState<Sequence[]>([]);
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const [name, setName] = useState("");
  const [graph, setGraph] = useState<Graph | null>(null);
  /// True while the open show is still the Shows chain, laid out here but not
  /// yet saved as a graph.
  const [converted, setConverted] = useState(false);
  const [view, setView] = useState<View>({ x: 60, y: 40, zoom: 1 });
  const [selection, setSelection] = useState<Selection>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [ghost, setGhost] = useState<{ item: LibItem; x: number; y: number } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saving, setSaving] = useState<"saved" | "saving">("saved");

  const [effects, setEffects] = useState<string[]>([]);
  const [looks, setLooks] = useState<Look[]>([]);
  const [cueNames, setCueNames] = useState<string[]>([]);
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState<Status | null>(null);
  const [presetName, setPresetName] = useState("");

  const canvasRef = useRef<HTMLDivElement | null>(null);
  const state = useRef({ graph, view, name, openIndex });
  state.current = { graph, view, name, openIndex };
  const saveTimer = useRef<number | null>(null);
  const dirty = useRef(false);

  const preview = useLivePreview();

  // ------------------------------------------------------------ loading

  async function loadSequences(): Promise<Sequence[]> {
    const loaded = await invoke<Sequence[]>("get_sequences");
    setSequences(loaded);
    return loaded;
  }

  async function loadLibrary() {
    const [names, presets, mine, cues] = await Promise.all([
      invoke<string[]>("list_effects"),
      invoke<Look[]>("get_presets_detailed"),
      invoke<Look[]>("get_my_presets"),
      invoke<string[]>("list_cues"),
    ]);
    setEffects(names.filter((n) => n !== "layers"));
    setLooks([...mine, ...presets.filter((p) => !mine.some((m) => sameLook(m, p)))]);
    setCueNames(cues);
  }

  function openFrom(list: Sequence[], index: number | null) {
    setSelection(null);
    if (index === null || !list[index]) {
      setOpenIndex(null);
      setGraph(null);
      return;
    }
    const sequence = list[index];
    const next = sequence.graph ? structuredClone(sequence.graph) : graphFromSequence(sequence);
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

    const timer = window.setInterval(async () => setStatus(await invoke<Status>("get_sequence_status")), 250);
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

  // ------------------------------------------------------------- saving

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

  function rename(next: string) {
    setName(next);
    state.current.name = next;
    scheduleSave();
  }

  // -------------------------------------------------------------- shows

  async function openShow(index: number) {
    await flush();
    openFrom(sequences, index);
  }

  async function newShow() {
    await flush();
    const sequence: Sequence = { name: freshName(sequences), steps: [], ending: { type: "hold_last" }, graph: emptyGraph() };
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

  // -------------------------------------------------------------- nodes

  function node(id: string) {
    return graph?.nodes.find((n) => n.id === id);
  }

  function patchData(id: string, changes: Partial<NodeData>) {
    if (!graph) return;
    commit({
      ...graph,
      nodes: graph.nodes.map((n) => (n.id === id ? { ...n, data: { ...n.data, ...changes } as NodeData } : n)),
    });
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
    if (!graph || !selection) return;
    if (selection.kind === "node") commit(removeNode(graph, selection.id));
    else commit({ ...graph, wires: graph.wires.filter((w) => w.id !== selection.id) });
    setSelection(null);
  }

  function duplicateSelection() {
    if (!graph || selection?.kind !== "node") return;
    const original = node(selection.id);
    if (!original || original.data.kind === "start") return;
    addNode(structuredClone(original.data), original.x + 30, original.y + 30);
  }

  function select(id: string) {
    setSelection({ kind: "node", id });
    const target = node(id);
    if (!graph || !target || status?.name) return;
    // Showing a look on the rig stops a playing show, so a click only does it
    // while nothing plays.
    const look =
      target.data.kind === "step"
        ? graph.wires.find((w) => w.to === id && w.toPort === "look")?.from
        : hasThumb(target.data.kind)
          ? id
          : undefined;
    if (look) {
      const spec = lookSpec(graph, look);
      preview.now(spec.effect, spec.params);
    }
  }

  // --------------------------------------------------------- the canvas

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

  function onPortDown(event: React.PointerEvent, id: string, port: string, side: "in" | "out") {
    if (event.button !== 0 || !graph) return;
    event.stopPropagation();
    event.preventDefault();
    const target = node(id)!;
    const def = portDef(target.data.kind, side, port)!;
    let fixed = { node: id, port, side };
    let working = graph;

    // Grabbing a plugged input picks its wire up from the far end, to plug it
    // somewhere else or drop it on nothing to unplug it.
    if (side === "in") {
      const wire = graph.wires.filter((w) => w.to === id && w.toPort === port).pop();
      if (wire) {
        working = { ...graph, wires: graph.wires.filter((w) => w.id !== wire.id) };
        setGraph(working);
        state.current.graph = working;
        fixed = { node: wire.from, port: wire.fromPort, side: "out" };
      }
    }

    const at = toWorld(event.clientX, event.clientY);
    setPending({ ...fixed, type: def.type, ...at });
    document.body.classList.add("ne-grabbing");

    track(
      (e) => setPending((p) => (p ? { ...p, ...toWorld(e.clientX, e.clientY) } : p)),
      (e) => {
        setPending(null);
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
        }
        if (next !== graph) commit(next);
      },
    );
  }

  function flash(message: string) {
    setNotice(message);
    window.setTimeout(() => setNotice((current) => (current === message ? null : current)), 2500);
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
    const bottom = Math.max(...graph.nodes.map((n) => n.y + nodeHeight(n.data.kind)));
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

  // ------------------------------------------------------------ library

  const library = useMemo(() => {
    const time: LibItem[] = [
      { key: "step", label: "Step", title: "One moment of the show: a look held for a few beats or seconds", make: () => defaultData("step") },
      { key: "cue", label: "Go to cue", title: "Ends the show by handing the rig to a cue", make: () => defaultData("cue") },
      { key: "start", label: "Start", title: "Where the show begins", make: () => defaultData("start") },
    ];
    const combine: LibItem[] = [
      { key: "mix", label: "Mix", title: "Puts one look over another: Add, Lighten, Over or Mask", make: () => defaultData("mix") },
      { key: "beat", label: "Beat", title: "Makes a look hit on the tempo: flashes, pumps or breathes", make: () => defaultData("beat") },
    ];
    const presets: LibItem[] = looks.map((look, i) => ({
      key: `preset-${i}`,
      label: look.name,
      title: `Preset · ${effectLabel(look.effect.effect)}`,
      thumb: look.effect,
      make: () => ({ kind: "effect", name: look.name, effect: look.effect.effect, params: structuredClone(look.effect.params ?? {}) }),
    }));
    return { time, combine, presets };
  }, [looks]);

  const effectGroups = useMemo(
    () =>
      effectsByCategory(effects.filter((n) => effectLabel(n).toLowerCase().includes(filter.toLowerCase()))).map(
        ({ category, effects: names }) => ({
          category,
          items: names.map<LibItem>((n) => ({
            key: `effect-${n}`,
            label: effectLabel(n),
            title: effectLabel(n),
            thumb: { effect: n, params: defaultParamsFor(n) },
            make: () => ({ kind: "effect", name: effectLabel(n), effect: n, params: defaultParamsFor(n) }),
          })),
        }),
      ),
    [effects, filter],
  );

  /// Drops a library item where the pointer is. A look let go over a step
  /// is plugged straight into it.
  function dropItem(item: LibItem, clientX: number, clientY: number) {
    const current = state.current.graph;
    if (!current || !overCanvas(clientX, clientY)) return;
    const data = item.make();
    const at = toWorld(clientX, clientY);
    const onNode = (document.elementFromPoint(clientX, clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-node-id]");
    const step = onNode ? current.nodes.find((n) => n.id === onNode.dataset.nodeId && n.data.kind === "step") : undefined;

    if (data.kind === "start" && current.nodes.some((n) => n.data.kind === "start")) {
      flash("A show has one Start");
      return;
    }
    if (step && data.kind === "effect") {
      const created = makeNode(data, step.x - 10, step.y - nodeHeight("effect") - 40);
      const withNode = { ...current, nodes: [...current.nodes, created] };
      const result = connect(withNode, created.id, "look", step.id, "look");
      commit("graph" in result ? result.graph : withNode);
      setSelection({ kind: "node", id: created.id });
      return;
    }
    addNode(data, at.x - NODE_WIDTH / 2, at.y - HEADER / 2);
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
      },
      (e) => {
        setGhost(null);
        if (started && e.type === "pointerup") dropItem(item, e.clientX, e.clientY);
        else if (!started && item.thumb) preview.now(item.thumb.effect, item.thumb.params);
      },
    );
  }

  function addAtCenter(item: LibItem) {
    const box = canvasRef.current?.getBoundingClientRect();
    if (!box) return;
    const offset = ((state.current.graph?.nodes.length ?? 0) % 6) * 24;
    dropItem(item, box.left + box.width / 2 + offset, box.top + box.height / 2 + offset);
  }

  function libTile(item: LibItem, kind?: NodeKind) {
    return (
      <div
        key={item.key}
        className={`ne-tile${kind ? ` ne-tile-${kind}` : ""}`}
        title={`${item.title}\nDrag onto the canvas · double-click to add`}
        onPointerDown={(e) => onItemDown(e, item)}
        onDoubleClick={() => addAtCenter(item)}
      >
        {item.thumb ? <EffectThumbnail effect={item.thumb.effect} params={item.thumb.params ?? {}} /> : <span className="ne-tile-dot" />}
        <span className="ne-tile-name">{item.label}</span>
      </div>
    );
  }

  // ---------------------------------------------------------- rendering

  const compiled = useMemo(() => (graph ? compile(graph) : null), [graph]);
  const running = status?.name ?? null;
  const isRunning = running !== null && running === savedName(name);
  const playingNode = isRunning && compiled && status?.step != null ? compiled.stepNodes[status.step] : null;
  const problemNodes = new Set(compiled?.problems.map((p) => p.node).filter(Boolean));
  const selectedNode = selection?.kind === "node" ? node(selection.id) : undefined;

  function thumbFor(n: GNode): EffectSpec | null {
    if (!graph) return null;
    if (n.data.kind === "step") {
      const look = graph.wires.find((w) => w.to === n.id && w.toPort === "look")?.from;
      return look ? lookSpec(graph, look) : null;
    }
    return hasThumb(n.data.kind) ? lookSpec(graph, n.id) : null;
  }

  function nodeSummary(n: GNode): string | null {
    const d = n.data;
    if (d.kind === "step") {
      const hold = d.hold === null ? "GO" : `${d.hold} ${d.unit === "beats" ? (d.hold === 1 ? "beat" : "beats") : "s"}`;
      const fade = d.transition.type === "fade" ? ` · fade ${d.transition.duration_seconds}s` : " · cut";
      return `⏱ ${hold}${fade}`;
    }
    return null;
  }

  function subtitle(n: GNode): string {
    const d = n.data;
    switch (d.kind) {
      case "effect":
        return effectLabel(d.effect);
      case "mix":
        return `${BLENDS.find((b) => b.value === d.blend)?.label} · ${Math.round(d.opacity * 100)}%`;
      case "beat":
        return `every ${EVERY.find((e) => e.value === d.every)?.label ?? d.every}`;
      case "start":
        return "the show begins";
      case "step": {
        const index = compiled?.stepNodes.indexOf(n.id) ?? -1;
        return index >= 0 ? `step ${index + 1}` : "not reached";
      }
      case "cue":
        return "ends on a cue";
    }
  }

  function renderNode(n: GNode) {
    const { inputs, outputs } = portsOf(n.data.kind);
    const spec = thumbFor(n);
    const summary = nodeSummary(n);
    const portsBottom = HEADER + 6 + Math.max(inputs.length, outputs.length, 1) * PORT_ROW;
    const thumbTop = portsBottom + (summary ? 20 : 0) + 2;
    const connected = (side: "in" | "out", port: string) =>
      graph!.wires.some((w) => (side === "in" ? w.to === n.id && w.toPort === port : w.from === n.id && w.fromPort === port));
    const classes = [
      "ne-node",
      `ne-kind-${n.data.kind}`,
      selection?.kind === "node" && selection.id === n.id ? "selected" : "",
      playingNode === n.id ? "playing" : "",
      problemNodes.has(n.id) ? "problem" : "",
    ].join(" ");

    return (
      <div
        key={n.id}
        data-node-id={n.id}
        className={classes}
        style={{ left: n.x, top: n.y, width: NODE_WIDTH, height: nodeHeight(n.data.kind) }}
        onPointerDown={(e) => onNodeDown(e, n.id)}
      >
        <div className="ne-node-head" style={{ height: HEADER }}>
          <span className="ne-node-accent" />
          <span className="ne-node-title">{displayName(n)}</span>
          <span className="ne-node-sub">{subtitle(n)}</span>
        </div>
        {[...inputs.map((p) => ({ p, side: "in" as const })), ...outputs.map((p) => ({ p, side: "out" as const }))].map(
          ({ p, side }) => {
            const offset = portOffset(n.data.kind, side, p.id);
            return (
              <div
                key={`${side}-${p.id}`}
                className={`ne-port-row ${side}`}
                style={{ top: offset.y - PORT_ROW / 2, height: PORT_ROW }}
              >
                <span
                  className={`ne-port ${p.type} ${side}${connected(side, p.id) ? " plugged" : ""}`}
                  data-port={p.id}
                  data-node={n.id}
                  data-side={side}
                  onPointerDown={(e) => onPortDown(e, n.id, p.id, side)}
                />
                <span className="ne-port-label">{p.label}</span>
              </div>
            );
          },
        )}
        {summary && (
          <div className="ne-node-summary" style={{ top: portsBottom }}>
            {summary}
          </div>
        )}
        {hasThumb(n.data.kind) && (
          <div className="ne-node-thumb" style={{ top: thumbTop, height: THUMB }}>
            {spec ? <EffectThumbnail effect={spec.effect} params={spec.params} /> : <span>no look</span>}
            {playingNode === n.id && status?.hold_seconds != null && status.elapsed_seconds != null && (
              <div className="ne-node-progress" style={{ width: `${Math.min(100, (status.elapsed_seconds / status.hold_seconds) * 100)}%` }} />
            )}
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
      const type = portDef(from.data.kind, "out", w.fromPort)?.type ?? "look";
      const d = wirePath(portPoint(from, "out", w.fromPort), portPoint(to, "in", w.toPort), type);
      const live = type === "flow" && playingNode !== null && w.to === playingNode;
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
          <path className={`ne-wire ${type}${selected ? " selected" : ""}${live ? " live" : ""}`} d={d} />
        </g>
      );
    });
  }

  function renderPending() {
    if (!pending || !graph) return null;
    const fixedNode = node(pending.node);
    if (!fixedNode) return null;
    const fixed = portPoint(fixedNode, pending.side, pending.port);
    const loose = { x: pending.x, y: pending.y };
    const d = pending.side === "out" ? wirePath(fixed, loose, pending.type) : wirePath(loose, fixed, pending.type);
    return <path className={`ne-wire ${pending.type} pending`} d={d} />;
  }

  // ---------------------------------------------------------- inspector

  async function saveAsPreset(id: string) {
    if (!graph) return;
    const target = node(id);
    if (!target) return;
    const spec = lookSpec(graph, id);
    const presetLabel = presetName.trim() || displayName(target);
    await invoke("add_preset", { name: presetLabel, effect: spec.effect, params: spec.params });
    emit(PRESETS_CHANGED);
    setPresetName("");
    flash(`Saved "${presetLabel}" in your presets`);
    loadLibrary();
  }

  function renderInspector() {
    if (!graph) return null;
    if (!selectedNode) {
      return (
        <div className="ne-inspector-body">
          <div className="ne-section-title">Show</div>
          <input className="ne-input" value={name} onChange={(e) => rename(e.currentTarget.value)} placeholder="Show name" />
          <p className="ne-hint">Give it the name of an OBS scene and that scene starts it.</p>
          <div className="ne-section-title">Check</div>
          {compiled && compiled.problems.length === 0 && <p className="ne-ok">Ready to play · {compiled.steps.length} steps</p>}
          {compiled?.problems.map((p, i) => (
            <button key={i} className="ne-problem" onClick={() => p.node && setSelection({ kind: "node", id: p.node })}>
              {p.message}
            </button>
          ))}
          <div className="ne-section-title">How it works</div>
          <ul className="ne-help">
            <li>Drag looks and nodes from the left onto the canvas.</li>
            <li>Drag from a port to another to wire them. Amber wires carry a look, blue ones carry time.</li>
            <li>Start → Step → Step… plays in order. Wire the last step back to an earlier one to loop.</li>
            <li>Mix and Beat combine looks before they go into a step.</li>
            <li>Drop a look straight onto a step to plug it in.</li>
            <li>Delete removes · Ctrl+D duplicates · F fits the view · Alt-click cuts a wire · T taps the tempo.</li>
          </ul>
        </div>
      );
    }

    const n = selectedNode;
    const d = n.data;
    const spec = thumbFor(n);
    const isLook = d.kind === "effect" || d.kind === "mix" || d.kind === "beat";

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

        {d.kind === "effect" && (
          <>
            <input className="ne-input" value={d.name} onChange={(e) => patchData(n.id, { name: e.currentTarget.value })} placeholder="Name" />
            <ParamsForm
              effect={d.effect}
              params={d.params}
              onChange={(params) => {
                patchData(n.id, { params });
                preview.schedule(d.effect, params);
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
            <Chips options={EVERY} value={d.every} onChange={(every) => patchData(n.id, { every })} />
            <Slider label="Decay" value={d.decay} onChange={(decay) => patchData(n.id, { decay })} />
            <Slider label="Floor" value={d.floor} onChange={(floor) => patchData(n.id, { floor })} />
            <p className="ne-hint">
              Short decay is a strobe on the beat, long decay a pump. Floor keeps the look glowing between hits.
            </p>
          </>
        )}

        {d.kind === "step" && (
          <>
            <input className="ne-input" value={d.name} onChange={(e) => patchData(n.id, { name: e.currentTarget.value })} placeholder="Name (the look's by default)" />
            <div className="ne-section-title">Lasts</div>
            <Chips
              options={[
                { value: "beats", label: "Beats", title: "Follows the tempo" },
                { value: "seconds", label: "Seconds" },
              ]}
              value={d.unit}
              onChange={(unit) => patchData(n.id, { unit, hold: d.hold === null ? null : unit === "beats" ? 8 : 4 })}
            />
            <Chips
              options={[
                ...(d.unit === "beats" ? BEAT_HOLDS : SECOND_HOLDS).map((v) => ({ value: v as number | null, label: String(v) })),
                { value: null, label: "GO", title: "Waits for the operator" },
              ]}
              value={d.hold}
              onChange={(hold) => patchData(n.id, { hold })}
            />
            <label className="ne-field">
              <span>Exact</span>
              <input
                className="ne-input"
                type="number"
                min={0}
                step={d.unit === "beats" ? 1 : 0.1}
                value={d.hold ?? ""}
                placeholder="GO"
                onChange={(e) => patchData(n.id, { hold: e.currentTarget.value === "" ? null : Number(e.currentTarget.value) })}
              />
              <span>{d.unit === "beats" ? "beats" : "s"}</span>
            </label>
            <div className="ne-section-title">Comes in</div>
            <Chips
              options={[
                { value: "cut", label: "Cut" },
                { value: "fade", label: "Fade" },
              ]}
              value={d.transition.type}
              onChange={(type) =>
                patchData(n.id, { transition: type === "fade" ? { type: "fade", duration_seconds: 1 } : { type: "cut" } })
              }
            />
            {d.transition.type === "fade" && (
              <label className="ne-field">
                <span>Fade</span>
                <input
                  className="ne-input"
                  type="number"
                  min={0}
                  step={0.1}
                  value={d.transition.duration_seconds}
                  onChange={(e) =>
                    patchData(n.id, { transition: { type: "fade", duration_seconds: Math.max(0, Number(e.currentTarget.value)) } })
                  }
                />
                <span>s</span>
              </label>
            )}
          </>
        )}

        {d.kind === "cue" && (
          <>
            <div className="ne-section-title">Ends on</div>
            <Chips options={cueNames.map((c) => ({ value: c, label: c }))} value={d.cue} onChange={(cue) => patchData(n.id, { cue })} />
          </>
        )}

        {d.kind === "start" && (
          <>
            <input className="ne-input" value={name} onChange={(e) => rename(e.currentTarget.value)} placeholder="Show name" />
            <p className="ne-hint">Wire Go into the first step. Give the show an OBS scene's name to start it from OBS.</p>
          </>
        )}

        {isLook && (
          <div className="ne-preset-save">
            <div className="ne-section-title">Keep this look</div>
            <div className="ne-row">
              <input
                className="ne-input"
                value={presetName}
                onChange={(e) => setPresetName(e.currentTarget.value)}
                placeholder={displayName(n)}
              />
              <button className="ne-btn" onClick={() => saveAsPreset(n.id)}>
                Save preset
              </button>
            </div>
          </div>
        )}

        <div className="ne-row ne-node-actions">
          {d.kind !== "start" && (
            <button className="ne-btn" onClick={duplicateSelection}>
              Duplicate
            </button>
          )}
          <button className="ne-btn danger" onClick={deleteSelection}>
            Delete
          </button>
        </div>
      </div>
    );
  }

  // -------------------------------------------------------------- layout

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
              title={s.graph ? "Built with nodes" : "Built in the Shows tab: opens as nodes"}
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
          <div className="ne-section-title">Time</div>
          <div className="ne-tiles small">{library.time.map((item) => libTile(item, item.key as NodeKind))}</div>
          <div className="ne-section-title">Combine</div>
          <div className="ne-tiles small">{library.combine.map((item) => libTile(item, item.key as NodeKind))}</div>
          <div className="ne-section-title">Presets</div>
          <div className="ne-tiles">{library.presets.map((item) => libTile(item))}</div>
          {library.presets.length === 0 && <p className="ne-hint">Looks you save show up here.</p>}
          <div className="ne-section-title">Effects</div>
          <input className="ne-input" value={filter} onChange={(e) => setFilter(e.currentTarget.value)} placeholder="Search effects…" />
          {effectGroups.map(({ category, items }) => (
            <div key={category}>
              <div className="ne-group">{category}</div>
              <div className="ne-tiles">{items.map((item) => libTile(item))}</div>
            </div>
          ))}
        </aside>

        <section className="ne-stage">
          {graph ? (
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
              {converted && (
                <div className="ne-banner">Laid out from the Shows tab. Your first change here saves it as a node show.</div>
              )}
              {notice && <div className="ne-toast">{notice}</div>}
            </div>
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
            <span>{compiled ? `${compiled.steps.length} steps` : ""}</span>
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

