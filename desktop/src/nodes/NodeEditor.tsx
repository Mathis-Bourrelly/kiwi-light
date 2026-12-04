import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { defaultParamsFor, EFFECT_META, effectLabel, effectsByCategory, isColorEffect } from "../effectDefaults";
import EffectThumbnail, { linkedLooksChanged } from "../EffectThumbnail";
import { useConfirm } from "../ConfirmDialog";
import ParamsForm from "../ParamsForm";
import { useLivePreview } from "../livePreview";
import {
  Blend,
  Clip,
  clipEnd,
  Color,
  compile,
  compileLook,
  connect,
  copyOfLook,
  DEFAULT_CLIP_SECONDS,
  defaultData,
  displayName,
  EffectSpec,
  emptyGraph,
  secondsLabel,
  adapt,
  GNode,
  Graph,
  graphFromSequence,
  graphOfLook,
  Look,
  HEADER,
  isColor,
  inputOf,
  isComposite,
  TRANSFORMS,
  isLook,
  isPainted,
  isShape,
  slotsOf,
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
  nodesFromSpec,
  paramLabel,
  paramPorts,
  placeBlock,
  separate,
  paramValue,
  PortDef,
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
  Wire,
} from "./graph";
import Timeline, { PlayheadClock, snap } from "./Timeline";
import { MiniRig } from "../RigView";
import type { Engine } from "../useEngine";
import "./nodes.css";
type Status = {
  name: string | null;
  step: number | null;
  steps: number | null;
  elapsed_seconds: number | null;
  hold_seconds: number | null;
  waiting_for_go: boolean;
};

type Selection = { kind: "node" | "wire" | "clip"; id: string } | null;

/// Nodes made in one go, and the one whose output stands for them all.
type Built = { nodes: GNode[]; wires: Wire[]; root: string };

/// Something in the library that becomes nodes when dropped: a preset opens
/// into the nodes it is made of, a look of the show comes in linked. One
/// with `open` opens when clicked instead of showing on the rig.
/// What each transform does to the look it is given, in a wire's menu.
const TRANSFORM_DETAIL: Record<string, string> = {
  move: "shifts it, or makes it travel",
  levels: "cuts its dim light away",
  dim: "turns it down",
};

type LibItem = {
  key: string;
  label: string;
  title: string;
  build: (x: number, y: number) => Built;
  thumb?: EffectSpec;
  kind: NodeKind;
  open?: () => void;
};

/// A wire let go on nothing: the menu of what fits on its free end.
type MenuItem = { key: string; label: string; detail?: string; kind?: NodeKind; thumb?: EffectSpec; swatch?: string; run: () => void };
type MenuSection = { title: string; items: MenuItem[] };
type Menu = { x: number; y: number; world: { x: number; y: number }; node: string; port: string; side: "in" | "out"; type: PortType };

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
  { value: "multiply", label: "Mask", title: "Keeps the bottom look only where the top one is lit: a white shape cuts it out" },
  { value: "cut", label: "Cut", title: "Punches a dark hole in the bottom look wherever the top one is lit" },
];
const MOD_EVERY = [0.25, 0.5, 1, 2, 4, 8, 16].map((value) => ({ value, label: secondsLabel(value) }));
const CLIP_LENGTHS = [2, 4, 8, 15, 30, 60].map((value) => ({ value, label: secondsLabel(value) }));
const CLIP_FADES = [0, 0.25, 0.5, 1, 2, 4].map((value) => ({ value, label: value === 0 ? "Cut" : secondsLabel(value) }));
const SHAPES: { value: WaveShape; label: string }[] = [
  { value: "sine", label: "Sine" },
  { value: "triangle", label: "Triangle" },
  { value: "ramp", label: "Ramp" },
  { value: "square", label: "Square" },
];
/// Where a look's unsaved changes wait: one at a time, the open look's.
const DRAFT_KEY = "kiwi.create.draft";
type LookDraft = { id: string; name: string; graph: Graph };

function readDraft(): LookDraft | null {
  try {
    const draft = JSON.parse(localStorage.getItem(DRAFT_KEY) ?? "null");
    return draft && typeof draft.id === "string" && draft.graph ? draft : null;
  } catch {
    return null;
  }
}


function savedName(name: string) {
  return name.trim() || "Untitled";
}

function freshName(taken: { name: string }[], base: string) {
  let n = taken.length + 1;
  while (taken.some((s) => s.name === `${base} ${n}`)) n++;
  return `${base} ${n}`;
}

function wirePath(a: { x: number; y: number }, b: { x: number; y: number }) {
  const dx = Math.max(60, Math.abs(b.x - a.x) * 0.5);
  return `M ${a.x} ${a.y} C ${a.x + dx} ${a.y}, ${b.x - dx} ${b.y}, ${b.x} ${b.y}`;
}

function toHex({ r, g, b }: Color) {
  return `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;
}

function fromHex(hex: string, w = 0): Color {
  const n = parseInt(hex.slice(1), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255, w };
}

function single(data: NodeData, x: number, y: number): Built {
  const node = makeNode(data, x, y);
  return { nodes: [node], wires: [], root: node.id };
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

/// The Create page: the looks and sequences of the show on the left, the
/// nodes of the one open in the middle. A look is a graph with an output; a
/// sequence adds a timeline of clips on top, each playing a look.
export default function NodeEditor({ engine }: { engine?: Engine }) {
  const [confirmDialog, confirm] = useConfirm();
  const [sequences, setSequences] = useState<Sequence[]>([]);
  const [openIndex, setOpenIndex] = useState<number | null>(null);
  /// The look open instead of a sequence, by id.
  const [lookId, setLookId] = useState<string | null>(null);
  /// The show's looks: what cues and sequences link to.
  const [showLooks, setShowLooks] = useState<Look[]>([]);
  const [quick, setQuick] = useState<{ shape: string; colour: string } | null>(null);
  const [name, setName] = useState("");
  const [graph, setGraph] = useState<Graph | null>(null);
  /// True while the open show is still the Shows-tab version, laid out here
  /// but not yet saved as a node show.
  const [converted, setConverted] = useState(false);
  const [view, setView] = useState<View>({ x: 60, y: 40, zoom: 1 });
  const [selection, setSelection] = useState<Selection>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [ghost, setGhost] = useState<{ item: LibItem; x: number; y: number } | null>(null);
  const [dropHint, setDropHint] = useState<{ track: number; time: number; length: number } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [saving, setSaving] = useState<"saved" | "saving">("saved");
  const [timelineHeight, setTimelineHeight] = useState(() => Number(localStorage.getItem("kiwi.nodes.timeline")) || 220);

  const [effects, setEffects] = useState<string[]>([]);
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState<Status | null>(null);
  const [presetName, setPresetName] = useState("");
  const [menu, setMenu] = useState<Menu | null>(null);
  const [menuFilter, setMenuFilter] = useState("");
  const [dragHint, setDragHint] = useState<{ x: number; y: number; text: string; ok: boolean } | null>(null);

  const canvasRef = useRef<HTMLDivElement | null>(null);
  const state = useRef({ graph, view, name, openIndex, lookId });
  state.current = { graph, view, name, openIndex, lookId };
  const saveTimer = useRef<number | null>(null);
  const dirty = useRef(false);
  /// A look saves only when asked (Save, Save as): until then its changes are
  /// a draft, kept in storage so a page switch or a restart loses nothing.
  const [lookChanged, setLookChanged] = useState(false);
  const changed = useRef(false);
  const draftTimer = useRef<number | null>(null);
  const [saveAsName, setSaveAsName] = useState<string | null>(null);

  const preview = useLivePreview();

  // ---------------------------------------------------------------- loading

  async function loadSequences(): Promise<Sequence[]> {
    const loaded = await invoke<Sequence[]>("get_sequences");
    setSequences(loaded);
    return loaded;
  }

  async function loadLibrary(): Promise<Look[]> {
    const [names, presets] = await Promise.all([invoke<string[]>("list_effects"), invoke<Look[]>("get_presets_detailed")]);
    setEffects(names.filter((n) => n !== "layers"));
    setShowLooks(presets);
    return presets;
  }

  function openLookNow(look: Look, draft?: LookDraft) {
    setSelection(null);
    changed.current = Boolean(draft);
    setLookChanged(Boolean(draft));
    if (!draft) localStorage.removeItem(DRAFT_KEY);
    const next = separate(draft ? migrate(structuredClone(draft.graph)) : graphOfLook(look));
    setOpenIndex(null);
    setLookId(look.id);
    state.current.lookId = look.id;
    setName(draft ? draft.name : look.name);
    setGraph(next);
    setView(next.view);
    setConverted(false);
    localStorage.setItem("kiwi.create.open", `look:${look.id}`);
  }

  async function openLook(look: Look) {
    if (!(await leave())) return;
    openLookNow(look);
  }

  function openFrom(list: Sequence[], index: number | null) {
    setSelection(null);
    setLookId(null);
    state.current.lookId = null;
    if (index === null || !list[index]) {
      setOpenIndex(null);
      setGraph(null);
      return;
    }
    localStorage.setItem("kiwi.create.open", `sequence:${list[index].name}`);
    const sequence = list[index];
    const next = separate(sequence.graph ? migrate(structuredClone(sequence.graph)) : graphFromSequence(sequence));
    setOpenIndex(index);
    setName(sequence.name);
    setGraph(next);
    setView(next.view);
    setConverted(!sequence.graph);
  }

  useEffect(() => {
    (async () => {
      const [list, presets] = await Promise.all([loadSequences(), loadLibrary()]);
      // Back to what was open last, else the first sequence, else the first look.
      const last = localStorage.getItem("kiwi.create.open") ?? "";
      const look = last.startsWith("look:") ? presets.find((p) => `look:${p.id}` === last) : undefined;
      const sequence = last.startsWith("sequence:") ? list.findIndex((s) => `sequence:${s.name}` === last) : -1;
      const draft = readDraft();
      const drafted = draft && presets.find((p) => p.id === draft.id);
      if (draft && drafted) {
        openLookNow(drafted, draft);
        if (drafted !== look) flash(`"${savedName(draft.name)}" has unsaved changes: Save or Save as to keep them`);
      } else if (look) openLookNow(look);
      else if (sequence >= 0) openFrom(list, sequence);
      else if (list.length > 0) openFrom(list, 0);
      else if (presets.length > 0) openLookNow(presets[0]);
    })();

    const timer = window.setInterval(async () => {
      setStatus(await invoke<Status>("get_sequence_status"));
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
      writeDraft();
      flush();
    };
  }, []);

  // ----------------------------------------------------------------- saving

  async function flush() {
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = null;
    if (!dirty.current) return;
    dirty.current = false;
    const { graph: g, view: v, name: n, openIndex: index, lookId: id } = state.current;
    // Sequences save by themselves; a look only on Save or Save as.
    if (id || !g || index === null) return;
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

  // ----------------------------------------------------------- look saving

  function writeDraft() {
    if (draftTimer.current !== null) window.clearTimeout(draftTimer.current);
    draftTimer.current = null;
    const { graph: g, view: v, name: n, lookId: id } = state.current;
    if (id && g && changed.current) localStorage.setItem(DRAFT_KEY, JSON.stringify({ id, name: n, graph: { ...g, view: v } }));
  }

  function forgetDraft() {
    if (draftTimer.current !== null) window.clearTimeout(draftTimer.current);
    draftTimer.current = null;
    changed.current = false;
    setLookChanged(false);
    localStorage.removeItem(DRAFT_KEY);
  }

  /// Save: the look as it is now replaces the saved one; cues and
  /// sequences linked to it change with it.
  async function saveLook() {
    const { graph: g, view: v, name: n, lookId: id } = state.current;
    if (!g || !id) return;
    const look: Look = { id, name: savedName(n), effect: compileLook(g).effect, graph: { ...g, view: v } };
    await invoke("save_look", { ...look });
    setShowLooks((list) => list.map((l) => (l.id === id ? look : l)));
    forgetDraft();
    linkedLooksChanged();
    emit(PRESETS_CHANGED);
    flash(`Saved "${look.name}"`);
  }

  /// Save as: the look as it is now becomes a new look under another name,
  /// and opens; the saved one stays as it was.
  async function saveLookAs(newName: string) {
    setSaveAsName(null);
    const { graph: g, view: v } = state.current;
    if (!g) return;
    const named = newName.trim() || freshName(showLooks, "Look");
    const id = await invoke<string>("save_look", { id: "", name: named, effect: compileLook(g).effect, graph: { ...g, view: v } });
    forgetDraft();
    const presets = await loadLibrary();
    emit(PRESETS_CHANGED);
    const look = presets.find((p) => p.id === id);
    if (look) openLookNow(look);
    flash(`Saved as "${named}"`);
  }

  /// Before leaving a look with unsaved changes: Save, Don't save, or stay.
  async function leaveLook(): Promise<boolean> {
    if (!state.current.lookId || !changed.current) return true;
    const answer = await confirm({
      title: "UNSAVED LOOK",
      message: (
        <>
          <p>Save the changes to "{savedName(state.current.name)}"?</p>
          <p className="ne-hint">Cues and sequences linked to it only change when it is saved.</p>
        </>
      ),
      confirm: "Save",
      alternative: "Don't save",
    });
    if (answer === "alternative") {
      forgetDraft();
      return true;
    }
    if (answer !== true) return false;
    await saveLook();
    return true;
  }

  /// Ready to open something else: a look asked about, a sequence saved.
  async function leave(): Promise<boolean> {
    if (!(await leaveLook())) return false;
    await flush();
    return true;
  }

  /// Panning and zooming: kept with a sequence, but no reason to call a
  /// look changed — it is kept with the look's next save.
  function saveView() {
    if (!state.current.lookId) scheduleSave();
  }

  function scheduleSave() {
    if (state.current.lookId) {
      changed.current = true;
      setLookChanged(true);
      if (draftTimer.current !== null) window.clearTimeout(draftTimer.current);
      draftTimer.current = window.setTimeout(writeDraft, 400);
      return;
    }
    dirty.current = true;
    setSaving("saving");
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(flush, SAVE_DELAY_MS);
  }

  function commit(next: Graph) {
    // A look's first look node is its output until another is picked.
    if (state.current.lookId && !next.nodes.some((n) => n.id === next.output)) {
      next = { ...next, output: next.nodes.find((n) => isLook(n.data.kind))?.id ?? null };
    }
    setGraph(next);
    state.current.graph = next;
    scheduleSave();
    if (state.current.lookId && next.output && !status?.name) {
      const spec = lookSpec(next, next.output);
      preview.schedule(spec.effect, spec.params);
    }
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
    if (!(await leave())) return;
    openFrom(sequences, index);
  }

  async function newShow() {
    if (!(await leave())) return;
    const sequence: Sequence = {
      name: freshName(sequences, "Sequence"),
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

  async function removeSequence() {
    if (openIndex === null) return;
    const sure = await confirm({ title: "DELETE SEQUENCE", message: <p>Delete the sequence "{savedName(name)}"?</p>, confirm: "Delete", danger: true });
    if (!sure) return;
    dirty.current = false;
    await invoke("remove_sequence", { index: openIndex });
    const list = await loadSequences();
    openFrom(list, null);
    emit(SEQUENCES_CHANGED);
  }

  async function duplicateSequence() {
    if (openIndex === null) return;
    await flush();
    await invoke("duplicate_sequence", { index: openIndex });
    const list = await loadSequences();
    openFrom(list, list.length - 1);
    emit(SEQUENCES_CHANGED);
  }

  // ------------------------------------------------------------------ looks

  /// Saves a new look and opens it.
  async function createLook(name: string, graphNow: Graph) {
    if (!(await leave())) return;
    const effect = compileLook(graphNow).effect;
    const id = await invoke<string>("save_look", { id: "", name, effect, graph: graphNow });
    const presets = await loadLibrary();
    emit(PRESETS_CHANGED);
    const look = presets.find((p) => p.id === id);
    if (look) openLookNow(look);
  }

  async function newLook() {
    await createLook(freshName(showLooks, "Look"), { ...emptyGraph(), output: null });
  }

  /// A shape painted with a colour: the two nodes, wired, the shape the output.
  async function quickLook(shape: string, colour: string) {
    setQuick(null);
    const colourNode = makeNode({ kind: "effect", name: effectLabel(colour), effect: colour, params: defaultParamsFor(colour) }, 40, 150);
    const shapeNode = makeNode({ kind: "effect", name: effectLabel(shape), effect: shape, params: defaultParamsFor(shape) }, 310, 60);
    const g: Graph = {
      ...emptyGraph(),
      nodes: [colourNode, shapeNode],
      wires: [{ id: newId(), from: colourNode.id, fromPort: "look", to: shapeNode.id, toPort: "color" }],
      output: shapeNode.id,
    };
    await createLook(`${effectLabel(shape)} ${effectLabel(colour).toLowerCase()}`, separate(g));
  }

  /// Deletes a look of the show, open or not, after saying what uses it.
  async function removeLook(id: string | null = lookId) {
    const look = showLooks.find((l) => l.id === id);
    if (!id || !look) return;
    const cues = engine?.cueList.filter((c) => c.look === id).length ?? 0;
    const linked = `"id":"${id}"`;
    const users = [
      cues > 0 && `${cues} cue${cues > 1 ? "s" : ""}`,
      ...sequences.filter((s) => s.steps.some((st) => st.look === id) || JSON.stringify(s.graph ?? {}).includes(linked)).map((s) => `"${s.name}"`),
      ...showLooks.filter((l) => l.id !== id && JSON.stringify(l).includes(linked)).map((l) => `"${l.name}"`),
    ].filter(Boolean);
    const sure = await confirm({
      title: "DELETE LOOK",
      message: (
        <>
          <p>Delete the look "{look.name}"?</p>
          {users.length > 0 && <p className="confirm-warn">Used by {users.join(", ")}: those parts go dark.</p>}
        </>
      ),
      confirm: "Delete",
      danger: true,
    });
    if (!sure) return;
    if (id === lookId) {
      forgetDraft();
      setLookId(null);
      state.current.lookId = null;
      setGraph(null);
    }
    await invoke("remove_look", { id });
    await loadLibrary();
    emit(PRESETS_CHANGED);
  }

  /// A copy of a look with its own nodes, opened.
  async function duplicateLook(original: string | null = lookId) {
    if (!original) return;
    if (!(await leave())) return;
    const id = await invoke<string | null>("duplicate_look", { id: original });
    const presets = await loadLibrary();
    emit(PRESETS_CHANGED);
    const look = presets.find((p) => p.id === id);
    if (look) openLookNow(look);
  }


  /// Replaces a link by a copy of the nodes of the look it points at: from
  /// then on it is this graph's own, and edits to the look no longer reach it.
  function detach(id: string) {
    const current = state.current.graph;
    const target = node(id);
    if (!current || !target || target.data.kind !== "link") return;
    const linkId = target.data.id;
    const look = showLooks.find((l) => l.id === linkId);
    const built = look ? copyOfLook(look, 0, 0) : null;
    if (!built) {
      flash("That look no longer exists");
      return;
    }
    const root = built.nodes.find((n) => n.id === built.root)!;
    const [dx, dy] = [target.x - root.x, target.y - root.y];
    built.nodes.forEach((n) => {
      n.x += dx;
      n.y += dy;
    });
    commit(
      separate({
        ...current,
        nodes: [...current.nodes.filter((n) => n.id !== id), ...built.nodes],
        wires: [...current.wires.filter((w) => w.to !== id).map((w) => (w.from === id ? { ...w, from: built.root } : w)), ...built.wires],
        timeline: { ...current.timeline, clips: current.timeline.clips.map((c) => (c.node === id ? { ...c, node: built.root } : c)) },
        output: current.output === id ? built.root : current.output,
      }),
    );
    setSelection({ kind: "node", id: built.root });
    flash(`Detached: ${built.nodes.length} nodes of its own`);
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

  function withBuilt(g: Graph, built: Built): Graph {
    return { ...g, nodes: [...g.nodes, ...placeBlock(g, built.nodes)], wires: [...g.wires, ...built.wires] };
  }

  /// Replaces a stacked, beating or modulated effect node by the nodes it is
  /// made of, its output standing where it stood.
  function openIntoNodes(id: string) {
    const current = state.current.graph;
    const target = node(id);
    if (!current || !target || target.data.kind !== "effect") return;
    const built = nodesFromSpec({ effect: target.data.effect, params: target.data.params }, target.data.name, 0, 0);
    const root = built.nodes.find((n) => n.id === built.root)!;
    const dx = target.x - root.x;
    const dy = target.y - root.y;
    built.nodes.forEach((n) => {
      n.x += dx;
      n.y += dy;
    });
    const wires = current.wires
      .filter((w) => w.to !== id)
      .map((w) => (w.from === id ? { ...w, from: built.root } : w));
    commit(
      separate({
        ...current,
        nodes: [...current.nodes.filter((n) => n.id !== id), ...built.nodes],
        wires: [...wires, ...built.wires],
        timeline: { ...current.timeline, clips: current.timeline.clips.map((c) => (c.node === id ? { ...c, node: built.root } : c)) },
      }),
    );
    setSelection({ kind: "node", id: built.root });
    flash(`Opened into ${built.nodes.length} nodes`);
  }

  function toggleFold(id: string) {
    const current = state.current.graph;
    if (!current) return;
    commit(separate({ ...current, nodes: current.nodes.map((n) => (n.id === id ? { ...n, folded: !n.folded } : n)) }));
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

  /// The time under the pointer on a timeline lane, snapped to half seconds.
  function laneAt(clientX: number, clientY: number) {
    const lane = (document.elementFromPoint(clientX, clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-lane]");
    const current = state.current.graph;
    if (!lane || !current) return null;
    const box = lane.getBoundingClientRect();
    const time = Math.max(0, snap((clientX - box.left) / current.timeline.pxPerSecond, false));
    return { track: Number(lane.dataset.lane), time };
  }

  function clipAt(clientX: number, clientY: number) {
    const el = (document.elementFromPoint(clientX, clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-clip]");
    return el?.dataset.clip ?? null;
  }

  function outputAt(clientX: number, clientY: number) {
    return !!(document.elementFromPoint(clientX, clientY) as HTMLElement | null)?.closest("[data-output]");
  }

  /// Where a look can be let go to play: a sequence's timeline, or a look's
  /// Output bar.
  function overPlayTarget(clientX: number, clientY: number) {
    return state.current.lookId ? outputAt(clientX, clientY) : !!(clipAt(clientX, clientY) || laneAt(clientX, clientY));
  }

  /// Puts a look on the timeline: onto a clip it replaces that clip's look,
  /// onto an empty lane it starts a new clip there. In a look, let go on the
  /// Output bar it becomes the look's output.
  function placeOnTimeline(graphNow: Graph, nodeId: string, clientX: number, clientY: number): Graph | null {
    if (state.current.lookId) return outputAt(clientX, clientY) ? { ...graphNow, output: nodeId } : null;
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
    const clip: Clip = { id: newId(), track: lane.track, start: lane.time, length: DEFAULT_CLIP_SECONDS, node: nodeId, fade: 0 };
    setSelection({ kind: "clip", id: clip.id });
    return { ...graphNow, timeline: { ...graphNow.timeline, clips: [...graphNow.timeline.clips, clip] } };
  }

  function updateDropHint(clientX: number, clientY: number) {
    if (state.current.lookId) return;
    const lane = clipAt(clientX, clientY) ? null : laneAt(clientX, clientY);
    setDropHint(lane ? { ...lane, length: DEFAULT_CLIP_SECONDS } : null);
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
        else saveView();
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

  function onPortDown(event: React.PointerEvent, id: string, port: string, side: "in" | "out", portType: PortType) {
    if (event.button !== 0 || !graph) return;
    event.stopPropagation();
    event.preventDefault();
    let fixed = { node: id, port, side };
    let working = graph;
    let type = portType;

    // Grabbing a plugged input picks its wire up from the far end, to plug it
    // somewhere else or drop it on nothing to unplug it. A colour input may
    // hold a look or, failing that, the modifier driving its colour.
    if (side === "in") {
      const wire =
        graph.wires.find((w) => w.to === id && w.toPort === port) ?? graph.wires.find((w) => w.to === id && w.toPort === `p:${port}`);
      if (wire) {
        working = { ...graph, wires: graph.wires.filter((w) => w.id !== wire.id) };
        setGraph(working);
        state.current.graph = working;
        fixed = { node: wire.from, port: wire.fromPort, side: "out" };
        type = wire.fromPort === "value" ? "value" : "look";
      }
    }

    setPending({ ...fixed, type, ...toWorld(event.clientX, event.clientY) });
    document.body.classList.add("ne-grabbing");

    const onTimeline = (x: number, y: number) => type === "look" && fixed.side === "out" && overPlayTarget(x, y);

    track(
      (e) => {
        setPending((p) => (p ? { ...p, ...toWorld(e.clientX, e.clientY) } : p));
        if (type === "look" && fixed.side === "out") updateDropHint(e.clientX, e.clientY);
        const hit = (document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null)?.closest<HTMLElement>("[data-port]");
        let hint: { text: string; ok: boolean };
        if (hit && hit.dataset.node !== fixed.node) {
          const fits = hit.dataset.type === type || (type === "value" && fixed.side === "out" && !!hit.dataset.accepts);
          const ok = hit.dataset.side !== fixed.side && fits;
          hint = { text: ok ? `→ ${hit.dataset.title}` : `✕ ${hit.dataset.title} takes ${hit.dataset.type === "look" ? "a look" : "a modifier"}`, ok };
        } else if (onTimeline(e.clientX, e.clientY)) {
          hint = {
            text: state.current.lookId ? "Make it the look's output" : clipAt(e.clientX, e.clientY) ? "Play it in this clip" : "Play it here",
            ok: true,
          };
        } else {
          hint = { text: "Let go to see what fits here", ok: true };
        }
        setDragHint({ x: e.clientX, y: e.clientY, ...hint });
      },
      (e) => {
        setPending(null);
        setDropHint(null);
        setDragHint(null);
        if (e.type !== "pointerup") {
          if (working !== graph) commit(working);
          return;
        }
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
        } else if (onTimeline(e.clientX, e.clientY)) {
          next = placeOnTimeline(working, fixed.node, e.clientX, e.clientY) ?? working;
        } else if (overCanvas(e.clientX, e.clientY)) {
          // Let go on nothing: offer what fits on this end.
          setMenuFilter("");
          setMenu({ x: e.clientX, y: e.clientY, world: toWorld(e.clientX, e.clientY), ...fixed, type });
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
    saveView();
  }

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key.toLowerCase() === "s" && (event.ctrlKey || event.metaKey) && state.current.lookId) {
        event.preventDefault();
        if (event.shiftKey) setSaveAsName(`${savedName(state.current.name)} copy`);
        else saveLook();
        return;
      }
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      if (saveAsName !== null) return;
      if (event.key === "Delete" || event.key === "Backspace") {
        event.preventDefault();
        deleteSelection();
      } else if (event.key === "d" && (event.ctrlKey || event.metaKey)) {
        event.preventDefault();
        duplicateSelection();
      } else if (event.key === "f" && !event.ctrlKey) {
        fit();
      } else if (event.key === "Escape") {
        if (menu) setMenu(null);
        else setSelection(null);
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
    const item = (kind: NodeKind, label: string, title: string): LibItem => ({
      key: kind,
      kind,
      label,
      title,
      build: (x, y) => single(defaultData(kind), x, y),
    });
    const combine = [
      item("mix", "Mix", "Puts one look over another: Add, Lighten, Over, Mask or Cut"),
    ];
    const modifiers = [
      item("alternate", "Alternate", "Switches a parameter between values every few seconds: fast/slow, red/blue"),
      item("random", "Random", "A new random number or colour every few seconds"),
      item("wave", "Wave", "Swings a number between two values over a few seconds"),
    ];
    // Bricks that change a whole look: effects, without a picture of their
    // own until something is plugged in.
    const transforms = TRANSFORMS.map<LibItem>((n) => ({
      key: `effect-${n}`,
      kind: "effect",
      label: effectLabel(n),
      title: `${effectLabel(n)} · ${EFFECT_META[n]?.description ?? ""}`,
      build: (x, y) => single({ kind: "effect", name: effectLabel(n), effect: n, params: defaultParamsFor(n) }, x, y),
    }));
    return { combine, modifiers, transforms };
  }, []);

  /// The show's looks: clicked, one opens; dragged into another look or a
  /// sequence, it comes in linked.
  const showItems: LibItem[] = useMemo(
    () =>
      showLooks.map((look) => ({
        key: `look-${look.id}`,
        kind: "link" as NodeKind,
        label: look.name,
        title: "Click to edit · drag into a sequence or another look to use it, linked",
        thumb: { effect: "look", params: { id: look.id } },
        build: (x: number, y: number) => single({ kind: "link", id: look.id, name: look.name }, x, y),
        open: () => openLook(look),
      })),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [showLooks],
  );

  function effectItem(n: string): LibItem {
    return {
      key: `effect-${n}`,
      kind: "effect",
      label: effectLabel(n),
      title: isColorEffect(n) ? `${effectLabel(n)} · a colour: plug it into a shape's Colour` : `${effectLabel(n)} · a shape: plug a colour into its Colour`,
      thumb: { effect: n, params: defaultParamsFor(n) },
      build: (x, y) => single({ kind: "effect", name: effectLabel(n), effect: n, params: defaultParamsFor(n) }, x, y),
    };
  }

  /// A gradient laid by brightness: plugged into a shape, its dim light
  /// takes the first colour and its bright light the second, like a flame.
  const byBrightness: LibItem = useMemo(() => {
    const params = { ...defaultParamsFor("gradient"), ramp: "brightness", start: { r: 200, g: 0, b: 0, w: 0 }, end: { r: 255, g: 210, b: 60, w: 0 } };
    return {
      key: "by-brightness",
      kind: "effect",
      label: "By brightness",
      title: "A Gradient laid by brightness · plugged into a shape's Colour, its dim light takes Start and its bright light End",
      thumb: { effect: "gradient", params },
      build: (x, y) => single({ kind: "effect", name: "By brightness", effect: "gradient", params: structuredClone(params) }, x, y),
    };
  }, []);

  /// Effects are colours, which fill the rig, or shapes, which a colour paints.
  const effectLists = useMemo(() => {
    const matches = (n: string) => effectLabel(n).toLowerCase().includes(filter.toLowerCase());
    const extra = "by brightness".includes(filter.toLowerCase()) ? [byBrightness] : [];
    return {
      colours: [...effects.filter((n) => isColorEffect(n) && matches(n)).map(effectItem), ...extra],
      shapes: effectsByCategory(effects.filter((n) => !isColorEffect(n) && matches(n))).map(({ category, effects: names }) => ({
        category,
        items: names.map(effectItem),
      })),
    };
  }, [effects, filter, byBrightness]);
  const allColours = useMemo(() => [byBrightness, ...effects.filter(isColorEffect).map(effectItem)], [effects, byBrightness]);
  const allShapes = useMemo(() => effects.filter((n) => !isColorEffect(n)).map(effectItem), [effects]);

  /// Drops a library item where the pointer is: on the canvas it becomes a
  /// node; a look let go on the timeline also becomes a clip playing it.
  function dropItem(item: LibItem, clientX: number, clientY: number) {
    const current = state.current.graph;
    if (!current) return;
    if (isLook(item.kind) && overPlayTarget(clientX, clientY)) {
      const spot = freeSpot();
      const built = item.build(spot.x, spot.y);
      const placed = placeOnTimeline(withBuilt(current, built), built.root, clientX, clientY);
      if (placed) commit(placed);
      return;
    }
    if (!overCanvas(clientX, clientY)) return;
    const at = toWorld(clientX, clientY);
    const built = item.build(at.x - NODE_WIDTH / 2, at.y - HEADER / 2);
    commit(withBuilt(current, built));
    setSelection({ kind: "node", id: built.root });
  }

  /// Double-click: a look goes at the end of the first track, anything else
  /// in the middle of the canvas.
  function addQuickly(item: LibItem) {
    const current = state.current.graph;
    if (!current) return;
    const spot = freeSpot();
    const built = item.build(spot.x, spot.y);
    if (!isLook(item.kind) || state.current.lookId) {
      commit(withBuilt(current, built));
      setSelection({ kind: "node", id: built.root });
      return;
    }
    commit(appendClip(withBuilt(current, built), built.root));
  }

  /// Plays a look at the end of the first track.
  function appendClip(g: Graph, nodeId: string): Graph {
    const start = Math.max(0, ...g.timeline.clips.filter((c) => c.track === 0).map(clipEnd));
    const clip: Clip = { id: newId(), track: 0, start, length: DEFAULT_CLIP_SECONDS, node: nodeId, fade: 0 };
    setSelection({ kind: "clip", id: clip.id });
    return { ...g, timeline: { ...g.timeline, clips: [...g.timeline.clips, clip] } };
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
        else if (!started && item.open) item.open();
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

  const compiled = useMemo(() => (graph && !lookId ? compile(graph) : null), [graph, lookId]);
  const lookCheck = useMemo(() => (graph && lookId ? compileLook(graph) : null), [graph, lookId]);
  const problems = (lookId ? lookCheck?.problems : compiled?.problems) ?? [];
  const running = status?.name ?? null;
  const isRunning = running !== null && running === savedName(name);
  const problemNodes = new Set(problems.map((p) => p.node).filter(Boolean));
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
    return { time: segment.start + status.elapsed_seconds, at: performance.now() };
  }, [status, isRunning, compiled]);

  const specCache = useMemo(() => new Map<string, EffectSpec>(), [graph]);
  function specOf(id: string): EffectSpec | null {
    if (!graph) return null;
    if (!specCache.has(id)) specCache.set(id, lookSpec(graph, id));
    return specCache.get(id)!;
  }

  function subtitle(n: GNode): string {
    const d = n.data;
    switch (d.kind) {
      case "effect": {
        return effectLabel(d.effect) === d.name ? "" : effectLabel(d.effect);
      }
      case "mix":
        return `${BLENDS.find((b) => b.value === d.blend)?.label} · ${Math.round(d.opacity * 100)}%`;
      case "link":
        return showLooks.some((l) => l.id === d.id) ? "linked look" : "missing look";
      case "alternate":
      case "random":
      case "wave":
        return `every ${secondsLabel(d.every)}`;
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

  /// What a parameter row shows on its right: the modifier driving it, or
  /// its value.
  function paramReadout(n: GNode, port: PortDef) {
    const driver = graph!.wires.find((w) => w.to === n.id && w.toPort === port.id);
    if (driver) {
      const modifier = node(driver.from);
      return <span className="ne-port-value driven">{modifier ? displayName(modifier) : ""}</span>;
    }
    const value = paramValue(n, port.id.slice(2));
    if (isColor(value)) return <span className="ne-swatch small" style={{ background: toHex(value) }} />;
    if (typeof value === "number") return <span className="ne-port-value">{formatValue(value)}</span>;
    return null;
  }

  /// What feeds an effect's look input — a shape's Colour, a Noise's Low or
  /// High — or what stands in while nothing does.
  function slotReadout(n: GNode, port: string) {
    const source = inputOf(graph!, n.id, port);
    if (source) return <span className="ne-port-value painted">{displayName(source)}</span>;
    const driver = inputOf(graph!, n.id, `p:${port}`);
    if (driver) return <span className="ne-port-value driven">{displayName(driver)}</span>;
    const own = n.data.kind === "effect" ? paramValue(n, port) : undefined;
    if (isColor(own)) return <span className="ne-swatch small" style={{ background: toHex(own) }} />;
    return <span className="ne-port-value">own</span>;
  }

  function renderNode(n: GNode) {
    const ports = portsOf(n, graph!, reveal);
    const height = nodeHeight(n, ports);
    const look = isLook(n.data.kind);
    const bodyTop = HEADER + 4 + ports.inputs.length * PORT_ROW + 2;
    const connected = (side: "in" | "out", port: string) =>
      graph!.wires.some((w) =>
        side === "in" ? w.to === n.id && (w.toPort === port || w.toPort === `p:${port}`) : w.from === n.id && w.fromPort === port,
      );
    const classes = [
      "ne-node",
      `ne-kind-${n.data.kind}`,
      selection?.kind === "node" && selection.id === n.id ? "selected" : "",
      attachedNode === n.id ? "attached" : "",
      problemNodes.has(n.id) ? "problem" : "",
      n.data.kind === "effect" && isColorEffect(n.data.effect) ? "ne-role-color" : "",
      lookId && graph!.output === n.id ? "output" : "",
    ].join(" ");
    const spec = look ? specOf(n.id) : null;
    const foldable = look && paramPorts(n, graph!).length > 0;
    // An effect's look inputs: a shape's Colour, a Noise's Low and High.
    const slot = (p: PortDef) => n.data.kind === "effect" && p.type === "look";
    const composite = n.data.kind === "effect" && isComposite(n.data.effect);
    const out = ports.outputs[0];
    const portProps = (p: PortDef, side: "in" | "out") => ({
      "data-port": p.id,
      "data-node": n.id,
      "data-side": side,
      "data-type": p.type,
      "data-accepts": p.accepts ?? "",
      "data-title": `${displayName(n)} › ${p.label}`,
      onPointerDown: (e: React.PointerEvent) => onPortDown(e, n.id, p.id, side, p.type),
    });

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
          {lookId && graph!.output === n.id && <span className="ne-output-badge">OUT</span>}
          {n.data.kind === "link" && (
            <button
              className="ne-node-tool"
              title="Edit the look it links to"
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => {
                const target = showLooks.find((l) => n.data.kind === "link" && l.id === n.data.id);
                if (target) openLook(target);
              }}
            >
              ↗
            </button>
          )}
          {composite && (
            <button
              className="ne-node-tool"
              title="Open into the looks it is made of"
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => openIntoNodes(n.id)}
            >
              ⊞
            </button>
          )}
          {foldable && (
            <button
              className="ne-node-tool"
              title={n.folded ? "Show every parameter" : "Show only the driven parameters"}
              onPointerDown={(e) => e.stopPropagation()}
              onClick={() => toggleFold(n.id)}
            >
              {n.folded ? "▸" : "▾"}
            </button>
          )}
        </div>
        {out && (
          <div className="ne-port-row out" style={{ top: 0, height: HEADER }}>
            <span className={`ne-port ${out.type} ${out.valueType ?? ""} out${connected("out", out.id) ? " plugged" : ""}`} {...portProps(out, "out")} />
          </div>
        )}
        {ports.inputs.map((p) => {
          const offset = portOffset(ports, "in", p.id);
          return (
            <div key={p.id} className="ne-port-row in" style={{ top: offset.y - PORT_ROW / 2, height: PORT_ROW }}>
              <span
                className={`ne-port ${p.type} ${p.valueType ?? ""} in${slot(p) ? " paint" : ""}${connected("in", p.id) ? " plugged" : ""}`}
                {...portProps(p, "in")}
              />
              <span className={`ne-port-label${p.type === "value" ? " param" : ""}${slot(p) ? " paint" : ""}`}>{p.label}</span>
              {slot(p) && slotReadout(n, p.id)}
              {p.type === "value" && paramReadout(n, p)}
            </div>
          );
        })}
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

  // ------------------------------------------------------------------ menu

  /// What can go on the free end of a wire let go on nothing.
  function menuSections(m: Menu): MenuSection[] {
    const g = graph!;
    const from = node(m.node);
    if (!from) return [];
    const sections: MenuSection[] = [];
    // A new node goes right of a wire's source, left of where it plugs in.
    const spot = m.side === "out" ? { x: m.world.x + 20, y: m.world.y - HEADER / 2 } : { x: m.world.x - NODE_WIDTH - 20, y: m.world.y - HEADER / 2 };

    const finish = (next: Graph, select?: string) => {
      commit(next);
      if (select) setSelection({ kind: "node", id: select });
      setMenu(null);
    };
    const plug = (base: Graph, a: string, ap: string, b: string, bp: string, select?: string) => {
      const result = connect(base, a, ap, b, bp);
      if ("graph" in result) finish(result.graph, select);
      else {
        if (result.error) flash(result.error);
        setMenu(null);
      }
    };
    /// New nodes, then the wire between them and this end.
    const create = (built: Built, port: string) => {
      const base = withBuilt(g, built);
      if (m.side === "out") plug(base, m.node, m.port, built.root, port, built.root);
      else plug(base, built.root, port, m.node, m.port, built.root);
    };

    if (m.type === "look" && m.side === "out") {
      sections.push({
        title: "Send it into",
        items: [
          { key: "mix-base", label: "Mix · bottom", detail: "another look goes on top", kind: "mix", run: () => create(single(defaultData("mix"), spot.x, spot.y), "base") },
          { key: "mix-top", label: "Mix · top", detail: "goes on top of another look", kind: "mix", run: () => create(single(defaultData("mix"), spot.x, spot.y), "top") },
          ...library.transforms.map<MenuItem>((item) => ({
            key: item.key,
            label: item.label,
            detail: TRANSFORM_DETAIL[item.key.slice(7)] ?? "",
            kind: item.kind,
            run: () => create(item.build(spot.x, spot.y), "source"),
          })),
          lookId
            ? { key: "output", label: "The look's output", detail: "this is the look", run: () => finish({ ...g, output: m.node }) }
            : { key: "timeline", label: "The timeline", detail: "a clip at the end of track 1", run: () => finish(appendClip(g, m.node)) },
        ],
      });
      const inputs = g.nodes
        .filter((n) => n.id !== m.node)
        .flatMap((n) =>
          portsOf(n, g, null)
            .inputs.filter((p) => p.type === "look")
            .map<MenuItem>((p) => {
              const plugged = g.wires.find((w) => w.to === n.id && w.toPort === p.id);
              const was = plugged ? node(plugged.from) : undefined;
              return {
                key: `${n.id}-${p.id}`,
                label: `${displayName(n)} › ${p.label}`,
                detail: was ? `instead of ${displayName(was)}` : "free",
                kind: n.data.kind,
                run: () => plug(g, m.node, m.port, n.id, p.id),
              };
            }),
        );
      if (inputs.length) sections.push({ title: "Plug into", items: inputs });
      if (from.data.kind === "effect" && isColorEffect(from.data.effect)) {
        sections.unshift({
          title: "Paint a new shape with it",
          items: allShapes.map((item) => ({ key: item.key, label: item.label, thumb: item.thumb, run: () => create(item.build(spot.x, spot.y), "color") })),
        });
      }
    }

    if (m.type === "look" && m.side === "in") {
      const looks = g.nodes
        .filter((n) => n.id !== m.node && isLook(n.data.kind))
        .map<MenuItem>((n) => ({
          key: n.id,
          label: displayName(n),
          detail: subtitle(n),
          kind: n.data.kind,
          thumb: specOf(n.id) ?? undefined,
          run: () => plug(g, n.id, "look", m.node, m.port),
        }));
      const asItems = (list: LibItem[]) =>
        list.map<MenuItem>((item) => ({ key: item.key, label: item.label, thumb: item.thumb, run: () => create(item.build(spot.x, spot.y), "look") }));
      const colours = { title: "Colours", items: asItems(allColours) };
      const shapes = { title: "Shapes", items: asItems(allShapes) };
      const already = { title: "Already in the show", items: looks };
      const fresh = {
        title: "Combine",
        items: [
          { key: "mix", label: "Mix", detail: "two looks together", kind: "mix" as NodeKind, run: () => create(single(defaultData("mix"), spot.x, spot.y), "look") },
          ...library.transforms.map<MenuItem>((item) => ({
            key: item.key,
            label: item.label,
            detail: TRANSFORM_DETAIL[item.key.slice(7)] ?? "",
            kind: item.kind,
            run: () => create(item.build(spot.x, spot.y), "look"),
          })),
        ],
      };
      const presets = {
        title: "Looks (linked)",
        items: showItems
          .filter((item) => item.key !== `look-${state.current.lookId}`)
          .map((item) => ({ key: item.key, label: item.label, thumb: item.thumb, run: () => create(item.build(spot.x, spot.y), "look") })),
      };
      const param = portsOf(from, g, null).inputs.find((p) => p.id === m.port);
      const drive = {
        title: "Or change its colour over time",
        items: param?.accepts
          ? (["random", "alternate"] as NodeKind[]).map<MenuItem>((kind) => ({
              key: `drive-${kind}`,
              label: kind === "random" ? "Random colour" : "Alternate colours",
              detail: kind === "random" ? "a new colour every few seconds" : "colours in turn",
              kind,
              run: () => {
                const data = adapt(defaultData(kind), from, m.port, "color");
                if (typeof data !== "string") create(single(data, spot.x, spot.y), "value");
              },
            }))
          : [],
      };
      // A shape's Colour wants a colour first; any look can still paint it.
      if (from.data.kind === "effect") sections.push(colours, drive, already, presets, shapes, fresh);
      else sections.push(already, fresh, presets, shapes, colours);
    }

    if (m.type === "value" && m.side === "in") {
      const key = m.port.slice(2);
      const param = portsOf(from, g, "any").inputs.find((p) => p.id === m.port);
      const valueType: ValueType = param?.valueType ?? "number";
      const kinds: { kind: NodeKind; label: string; detail: string }[] = [
        { kind: "alternate", label: "Alternate", detail: "values in turn, every few seconds" },
        { kind: "random", label: "Random", detail: valueType === "color" ? "a new colour every few seconds" : "a new value every few seconds" },
        ...(valueType === "number" ? [{ kind: "wave" as NodeKind, label: "Wave", detail: "swings smoothly between two values" }] : []),
      ];
      sections.push({
        title: `Drive ${param?.label ?? key} with`,
        items: kinds.map(({ kind, label, detail }) => ({
          key: kind,
          label,
          detail,
          kind,
          run: () => {
            const data = adapt(defaultData(kind), from, key, valueType);
            if (typeof data !== "string") create(single(data, spot.x, spot.y), "value");
          },
        })),
      });
      const existing = g.nodes
        .filter((n) => isModifier(n.data.kind))
        .filter((n) => {
          const drives = g.wires.some((w) => w.from === n.id);
          const type = n.data.kind === "alternate" || n.data.kind === "random" ? n.data.valueType : "number";
          return type === valueType || (!drives && !(n.data.kind === "wave" && valueType === "color"));
        })
        .map<MenuItem>((n) => ({ key: n.id, label: displayName(n), detail: subtitle(n), kind: n.data.kind, run: () => plug(g, n.id, "value", m.node, m.port) }));
      if (existing.length) sections.push({ title: "A modifier already here", items: existing });
    }

    if (m.type === "value" && m.side === "out") {
      const drives = g.wires.some((w) => w.from === m.node);
      const type = from.data.kind === "alternate" || from.data.kind === "random" ? from.data.valueType : "number";
      for (const n of g.nodes.filter((x) => isLook(x.data.kind))) {
        const items = paramPorts(n, g)
          .filter((p) => (drives || from.data.kind === "wave" ? p.valueType === type : true))
          .map<MenuItem>((p) => {
            const value = paramValue(n, p.id.slice(2));
            return {
              key: `${n.id}-${p.id}`,
              label: p.label,
              detail: typeof value === "number" ? formatValue(value) : undefined,
              swatch: isColor(value) ? toHex(value) : undefined,
              kind: n.data.kind,
              run: () => plug(g, m.node, m.port, n.id, p.id),
            };
          });
        if (items.length) sections.push({ title: displayName(n), items });
      }
    }
    return sections;
  }

  function renderMenu() {
    if (!menu || !graph) return null;
    const filter = menuFilter.trim().toLowerCase();
    const sections = menuSections(menu)
      .map((s) => ({ ...s, items: filter ? s.items.filter((i) => `${s.title} ${i.label}`.toLowerCase().includes(filter)) : s.items }))
      .filter((s) => s.items.length > 0);
    const first = sections[0]?.items[0];
    const width = 280;
    const left = Math.min(menu.x + 8, window.innerWidth - width - 8);
    const top = Math.min(menu.y - 12, window.innerHeight - 420);
    return createPortal(
      <div className="ne-menu-backdrop" onPointerDown={() => setMenu(null)}>
        <div className="ne-menu" style={{ left, top: Math.max(8, top), width }} onPointerDown={(e) => e.stopPropagation()}>
          <input
            className="ne-input"
            autoFocus
            value={menuFilter}
            placeholder="What goes here? Type to search…"
            onChange={(e) => setMenuFilter(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && first) first.run();
              if (e.key === "Escape") setMenu(null);
            }}
          />
          <div className="ne-menu-list">
            {sections.length === 0 && <p className="ne-hint">Nothing fits here.</p>}
            {sections.map((section) => (
              <div key={section.title}>
                <div className="ne-menu-title">{section.title}</div>
                {section.items.map((item) => (
                  <button key={item.key} className={`ne-menu-item${item.kind ? ` ne-kind-${item.kind}` : ""}`} onClick={item.run}>
                    {item.thumb ? (
                      <EffectThumbnail effect={item.thumb.effect} params={item.thumb.params ?? {}} />
                    ) : item.swatch ? (
                      <span className="ne-swatch" style={{ background: item.swatch }} />
                    ) : (
                      <span className="ne-tile-dot" />
                    )}
                    <span className="ne-menu-label">{item.label}</span>
                    {item.detail && <span className="ne-menu-detail">{item.detail}</span>}
                  </button>
                ))}
              </div>
            ))}
          </div>
        </div>
      </div>,
      document.body,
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
    flash(`"${label}" is now a look of the show`);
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
        return target ? [`${displayName(target)} · ${paramLabel(w.toPort.slice(2))}`] : [];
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
            track {clip.track + 1} · at {secondsLabel(clip.start)}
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
        <NumberField label="Seconds" value={clip.length} onChange={(length) => length > 0 && patchClip(clip.id, { length })} />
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
          <div className="ne-section-title">{lookId ? "Look" : "Sequence"}</div>
          <input className="ne-input" value={name} onChange={(e) => rename(e.currentTarget.value)} placeholder="Name" />
          {lookId ? (
            <p className="ne-hint">Cues and sequences that use this look follow every change made here.</p>
          ) : (
            <p className="ne-hint">A cue plays it from the top. Give it the name of an OBS scene and that scene starts it.</p>
          )}
          <div className="ne-row ne-node-actions">
            <button className="ne-btn" onClick={lookId ? () => duplicateLook() : duplicateSequence} title="A copy of its own, linked to nothing">
              Duplicate
            </button>
            <button className="ne-btn danger" onClick={lookId ? () => removeLook() : removeSequence}>
              Delete
            </button>
          </div>
          <div className="ne-section-title">Check</div>
          {problems.length === 0 && <p className="ne-ok">{lookId ? "Ready" : "Ready to play"}</p>}
          {problems.map((p, i) => (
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
            <li>A look is nodes with an output. A sequence puts looks on a timeline, in seconds.</li>
            <li>A look saves when you say so: Save (Ctrl+S) replaces it, and what links to it follows; Save as (Ctrl+Shift+S) keeps a new copy. A sequence saves by itself.</li>
            <li>Drag a look from the list on the left into a sequence: it comes in linked, and follows the look. Detach it to make it a copy.</li>
            <li>Drop looks and effects on the timeline: each becomes a clip, and a node below.</li>
            <li>Shapes draw white light; colours fill the rig. Plug a colour into a shape's Colour and the shape takes its colours.</li>
            <li>Gradient, Noise, Plasma, Color Noise and Fade take whole looks in place of their two colours, and fade between them.</li>
            <li>Mix lays a Top look on a Bottom one: Add, Lighten, Over, Mask, or Cut to punch a hole.</li>
            <li>Clips on several tracks at the same time play stacked.</li>
            <li>Build looks below: Mix combines them. Drag a look's output onto a clip to make it play there.</li>
            <li>Transforms take the look plugged into their Look input and change it: Move shifts it or makes it travel, Levels cuts its dim light away, Dim turns it down.</li>
            <li>Modifiers change a parameter over time: drag from a modifier onto a look node and let go on the parameter.</li>
            <li>Delete removes · Ctrl+D duplicates · F fits the view · Alt-click cuts a wire.</li>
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
                {paramLabel(key)} ← {displayName(modifier)}
              </button>
            ))}
          </div>
        )}

        {d.kind === "effect" && isShape(n) && (() => {
          const painter = inputOf(graph, n.id, "color");
          return painter ? (
            <button className="ne-driven-row ne-painted" onClick={() => setSelection({ kind: "node", id: painter.id })}>
              <span className="ne-dot-paint" />
              Coloured by {displayName(painter)} — its own colours are set aside, only its brightness counts
            </button>
          ) : (
            <p className="ne-hint">
              A shape, in white light. Plug a colour into its Colour input — Gradient, Rainbow, Plasma… — and it takes those colours; By
              brightness colours its dim and bright parts apart, like a flame. To put something behind it, use a Mix.
            </p>
          );
        })()}

        {d.kind === "effect" && slotsOf(n).length > 0 && (
          <p className="ne-hint">
            Plug a look into {slotsOf(n).map((s) => s.label).join(" or ")}: it then fades between whole looks — a fire and a sea — instead
            of two colours. A side left empty keeps its colour.
          </p>
        )}

        {lookId && isLook(d.kind) && graph.output !== n.id && (
          <button className="ne-btn" onClick={() => commit({ ...graph, output: n.id })}>
            Make this the look's output
          </button>
        )}

        {d.kind === "link" && (
          <>
            <p className="ne-hint">
              {showLooks.some((l) => l.id === d.id)
                ? `Linked to the look "${d.name}": it plays whatever that look is now.`
                : "The look it linked to was deleted: it plays dark."}
            </p>
            <div className="ne-row ne-node-actions">
              <button
                className="ne-btn"
                onClick={() => {
                  const target = showLooks.find((l) => l.id === d.id);
                  if (target) openLook(target);
                }}
                disabled={!showLooks.some((l) => l.id === d.id)}
              >
                Edit the look
              </button>
              <button className="ne-btn" onClick={() => detach(n.id)} title="Copy its nodes here: edits to the look no longer reach it">
                Detach
              </button>
            </div>
          </>
        )}

        {d.kind === "effect" && isComposite(d.effect) && (
          <button className="ne-btn ne-open" onClick={() => openIntoNodes(n.id)}>
            ⊞ Open into its looks — one node each, every setting showing
          </button>
        )}

        {d.kind === "effect" && (
          <>
            <input className="ne-input" value={d.name} onChange={(e) => patchData(n.id, { name: e.currentTarget.value })} placeholder="Name" />
            <ParamsForm
              effect={d.effect}
              params={d.params}
              nodes={{ painted: isPainted(n, graph) }}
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
            <p className="ne-hint">{BLENDS.find((b) => b.value === d.blend)?.title}. The Top look is laid on the Bottom one.</p>
            <Slider label="Amount" value={d.opacity} onChange={(opacity) => patchData(n.id, { opacity })} />
          </>
        )}

        {isModifier(d.kind) && renderModifierInspector(n)}

        {isLook(d.kind) && (
          <div className="ne-preset-save">
            <div className="ne-section-title">Make it a look of its own</div>
            <div className="ne-row">
              <input className="ne-input" value={presetName} onChange={(e) => setPresetName(e.currentTarget.value)} placeholder={displayName(n)} />
              <button className="ne-btn" onClick={() => saveAsPreset(n.id)}>
                Save as look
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

  // ------------------------------------------------------------- quick look

  /// A shape and a colour: the quickest way to a look.
  function renderQuickLook() {
    if (!quick) return null;
    const shapes = effects.filter((n) => !isColorEffect(n));
    const colours = effects.filter(isColorEffect);
    const tile = (n: string, on: boolean, pick: () => void) => (
      <button key={n} className={`ne-quick-tile${on ? " on" : ""}`} onClick={pick} title={effectLabel(n)}>
        <EffectThumbnail effect={n} params={defaultParamsFor(n)} />
        <span>{effectLabel(n)}</span>
      </button>
    );
    // Inside the editor rather than portalled out, so it keeps the editor's look.
    return (
      <div className="ne-quick-overlay" onPointerDown={() => setQuick(null)}>
        <div className="ne-quick" onPointerDown={(e) => e.stopPropagation()}>
          <div className="ne-quick-head">
            <span>Quick look</span>
            <button className="ne-btn" onClick={() => setQuick(null)}>
              ✕
            </button>
          </div>
          <div className="ne-section-title">1 · A shape</div>
          <div className="ne-quick-grid">{shapes.map((n) => tile(n, quick.shape === n, () => setQuick({ ...quick, shape: n })))}</div>
          <div className="ne-section-title">2 · A colour</div>
          <div className="ne-quick-grid">{colours.map((n) => tile(n, quick.colour === n, () => setQuick({ ...quick, colour: n })))}</div>
          <div className="ne-row ne-quick-foot">
            <span className="ne-hint">
              {quick.shape && quick.colour
                ? `${effectLabel(quick.shape)}, painted with ${effectLabel(quick.colour)}: two nodes, wired, ready to tweak.`
                : "Pick one of each."}
            </span>
            <button className="ne-btn ne-play" disabled={!quick.shape || !quick.colour} onClick={() => quickLook(quick.shape, quick.colour)}>
              Create
            </button>
          </div>
        </div>
      </div>
    );
  }

  // ----------------------------------------------------------------- layout

  const grid = 24 * view.zoom;

  return (
    <div className="ne-root">
      {confirmDialog}
      {saveAsName !== null &&
        createPortal(
          <div className="modal-overlay" onMouseDown={() => setSaveAsName(null)} onKeyDown={(e) => e.stopPropagation()}>
            <form
              className="modal confirm-dialog"
              onMouseDown={(e) => e.stopPropagation()}
              onSubmit={(e) => {
                e.preventDefault();
                saveLookAs(saveAsName);
              }}
            >
              <div className="modal-header">
                <span>SAVE LOOK AS</span>
              </div>
              <div className="modal-body confirm-dialog-body">
                <p>A new look with these nodes. "{showLooks.find((l) => l.id === lookId)?.name ?? savedName(name)}" stays as it was saved.</p>
                <input
                  autoFocus
                  value={saveAsName}
                  onFocus={(e) => e.currentTarget.select()}
                  onChange={(e) => setSaveAsName(e.currentTarget.value)}
                  onKeyDown={(e) => e.key === "Escape" && setSaveAsName(null)}
                  placeholder="Name of the new look"
                  style={{ width: "100%" }}
                />
              </div>
              <div className="confirm-dialog-actions">
                <button type="button" className="btn" onClick={() => setSaveAsName(null)}>
                  Cancel
                </button>
                <button type="submit" className="btn btn-primary">
                  Save
                </button>
              </div>
            </form>
          </div>,
          document.body,
        )}
      <header className="ne-topbar">
        {graph && (
          <>
            <span className={`ne-doc-kind ${lookId ? "look" : "sequence"}`}>{lookId ? "Look" : "Sequence"}</span>
            <input className="ne-input ne-doc-name" value={name} onChange={(e) => rename(e.currentTarget.value)} placeholder="Name" />
            {lookId && (
              <>
                <button
                  className={lookChanged ? "ne-btn ne-save on" : "ne-btn ne-save"}
                  onClick={saveLook}
                  disabled={!lookChanged}
                  title="Replace the saved look with this version (Ctrl+S): cues and sequences linked to it follow"
                >
                  Save
                </button>
                <button className="ne-btn" onClick={() => setSaveAsName(`${savedName(name)} copy`)} title="Keep this version as a new look (Ctrl+Shift+S)">
                  Save as…
                </button>
                {lookChanged && <span className="ne-unsaved">● unsaved</span>}
              </>
            )}
          </>
        )}
        <span className="ne-topbar-spacer" />
        <div className="ne-transport">
          {lookId && graph && (
            <button
              className="ne-btn ne-play"
              onClick={() => lookCheck && preview.now(lookCheck.effect.effect, lookCheck.effect.params)}
              title="Show this look on the rig"
            >
              ◉ Show on rig
            </button>
          )}
          {!lookId &&
            graph &&
            (isRunning ? (
              <button className="ne-btn ne-stop" onClick={stop}>
                ■ Stop
              </button>
            ) : (
              <button className="ne-btn ne-play" onClick={play} disabled={!compiled || compiled.steps.length === 0}>
                ▶ Play
              </button>
            ))}
        </div>
      </header>

      <div className="ne-main">
        <aside className="ne-docs">
          <div className="ne-docs-head">
            <span className="ne-section-title">Looks</span>
            <button className="ne-chip" onClick={() => setQuick({ shape: "", colour: "" })} title="A shape and a colour, in two clicks">
              ⚡ Quick
            </button>
            <button className="ne-chip" onClick={newLook} title="An empty look">
              ＋
            </button>
          </div>
          <div className="ne-doc-list">
            {showItems.map((item) => (
              <div
                key={item.key}
                className={`ne-doc${item.key === `look-${lookId}` ? " on" : ""}`}
                title={item.title}
                onPointerDown={(e) => onItemDown(e, item)}
              >
                {item.thumb && <EffectThumbnail effect={item.thumb.effect} params={item.thumb.params ?? {}} />}
                <span>{item.label}</span>
                <button
                  className="ne-doc-action remove"
                  title={`Delete the look "${item.label}"`}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    removeLook(item.key.slice("look-".length));
                  }}
                >
                  ✕
                </button>
              </div>
            ))}
            {showItems.length === 0 && <p className="ne-hint">No looks yet: make one with ⚡ Quick.</p>}
          </div>
          <div className="ne-docs-head">
            <span className="ne-section-title">Sequences</span>
            <button className="ne-chip" onClick={newShow} title="A new sequence: a timeline of looks">
              ＋
            </button>
          </div>
          <div className="ne-doc-list">
            {sequences.map((s, i) => (
              <button
                key={i}
                className={`ne-doc ne-doc-seq${!lookId && i === openIndex ? " on" : ""}${running === s.name ? " live" : ""}`}
                onClick={() => openShow(i)}
                title={running === s.name ? "Playing" : "Click to edit"}
              >
                <span className="ne-doc-icon">{running === s.name ? "▶" : "≡"}</span>
                <span>{s.name}</span>
              </button>
            ))}
            {sequences.length === 0 && <p className="ne-hint">No sequences yet.</p>}
          </div>
        </aside>

        <aside className="ne-library">
          <div className="ne-section-title">Combine</div>
          <div className="ne-tiles small">{library.combine.map(libTile)}</div>
          <div className="ne-section-title">Modifiers</div>
          <div className="ne-tiles small">{library.modifiers.map(libTile)}</div>
          <div className="ne-section-title">Transform</div>
          <div className="ne-tiles small">{library.transforms.map(libTile)}</div>
          <input className="ne-input ne-search" value={filter} onChange={(e) => setFilter(e.currentTarget.value)} placeholder="Search colours and shapes…" />
          {effectLists.colours.length > 0 && (
            <>
              <div className="ne-section-title ne-title-colours">Colours</div>
              <p className="ne-hint">Fill the rig with colour. Plug one into a shape's Colour to paint it.</p>
              <div className="ne-tiles">{effectLists.colours.map(libTile)}</div>
            </>
          )}
          {effectLists.shapes.length > 0 && <div className="ne-section-title">Shapes</div>}
          {effectLists.shapes.map(({ category, items }) => (
            <div key={category}>
              <div className="ne-group">{category}</div>
              <div className="ne-tiles">{items.map(libTile)}</div>
            </div>
          ))}
        </aside>

        <section className="ne-stage">
          {graph && lookId ? (
            <div className="ne-output-dock" data-output="1">
              <span className="ne-section-title">Output</span>
              {graph.output && node(graph.output) ? (
                <>
                  {lookCheck && <EffectThumbnail effect={lookCheck.effect.effect} params={lookCheck.effect.params} />}
                  <button className="ne-btn" onClick={() => setSelection({ kind: "node", id: graph.output! })}>
                    {displayName(node(graph.output)!)}
                  </button>
                  <span className="ne-hint">is the look. Drag another node's output here to change it.</span>
                </>
              ) : (
                <span className="ne-hint">Drag a look node's output here: that node is the look.</span>
              )}
            </div>
          ) : null}
          {graph ? (
            <>
              {!lookId && (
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
              </>
              )}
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
                  <div className="ne-canvas-empty">
                    {lookId
                      ? "Drag a shape and a colour here, and plug the colour into the shape's Colour."
                      : "Looks dropped on the timeline land here. Combine them, and add modifiers."}
                  </div>
                )}
                {converted && <div className="ne-banner">Laid out from its steps. Your first change saves it with nodes.</div>}
                {notice && <div className="ne-toast">{notice}</div>}
              </div>
            </>
          ) : (
            <div className="ne-empty">
              <p>Open a look or a sequence on the left, or start one.</p>
              <div className="ne-row">
                <button className="ne-btn ne-play" onClick={() => setQuick({ shape: "", colour: "" })}>
                  ⚡ Quick look
                </button>
                <button className="ne-btn" onClick={newLook}>
                  ＋ Look
                </button>
                <button className="ne-btn" onClick={newShow}>
                  ＋ Sequence
                </button>
              </div>
            </div>
          )}
          <footer className="ne-status">
            <span className={problems.length > 0 ? "warn" : "ok"}>{graph ? (problems.length === 0 ? "● Ready" : `▲ ${problems[0].message}`) : ""}</span>
            <span>{graph && !lookId ? `${graph.timeline.clips.length} clips` : ""}</span>
            <span>{graph ? `${graph.nodes.length} nodes` : ""}</span>
            <span>{lookId ? (lookChanged ? "Unsaved changes" : "Saved") : saving === "saving" ? "Saving…" : "Saved"}</span>
            <span className="ne-zoom" onClick={fit} title="Fit the view (F)">
              {Math.round(view.zoom * 100)}%
            </span>
          </footer>
        </section>

        <aside className="ne-inspector">
          {engine && <MiniRig engine={engine} />}
          {renderInspector()}
        </aside>
      </div>

      {quick && renderQuickLook()}

      {renderMenu()}
      {dragHint &&
        createPortal(
          <div className={`ne-drag-hint${dragHint.ok ? "" : " bad"}`} style={{ left: dragHint.x + 16, top: dragHint.y + 14 }}>
            {dragHint.text}
          </div>,
          document.body,
        )}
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
