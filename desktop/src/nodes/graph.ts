// The show behind the Nodes window, and how it turns into the plain sequence
// the engine plays.
//
// Time lives on the timeline: clips on tracks, counted in beats. Each clip
// is attached to a look node of the graph below it, and clips playing at
// the same moment on different tracks are stacked.
//
// The graph only makes pictures. Two kinds of wire run through it:
//  - look wires (amber): effects feed Mix and Beat nodes, which feed clips;
//  - value wires (green): modifiers (Alternate, Random, Wave) drive any
//    parameter of a look node — a speed, a colour, a mix amount — on the beat.
//
// The engine never sees the graph: the editor compiles it on every change
// and stores it beside the compiled steps, to reopen it.

import { defaultParamsFor, paramMetaFor, rangeFor } from "../effectDefaults";

export type Blend = "add" | "lighten" | "over" | "multiply";
export type PortType = "look" | "value";
export type ValueType = "number" | "color";
export type Color = { r: number; g: number; b: number; w: number };
export type ModValue = number | Color;
export type WaveShape = "sine" | "triangle" | "ramp" | "square";
export type EffectSpec = { effect: string; params: Record<string, unknown> };
export type Transition = { type: "cut" } | { type: "fade"; duration_seconds: number };
export type Ending =
  | { type: "loop" }
  | { type: "hold_last" }
  | { type: "go_to_cue"; name: string }
  | { type: "loop_from"; step: number };
export type Step = {
  name: string;
  effect: EffectSpec;
  transition: Transition;
  hold_seconds: number | null;
  hold_beats?: number | null;
  fade_beats?: number | null;
};
export type Sequence = { name: string; steps: Step[]; ending: Ending; graph?: unknown; show_clock?: boolean };

export type NodeData =
  | { kind: "effect"; name: string; effect: string; params: Record<string, unknown> }
  | { kind: "mix"; blend: Blend; opacity: number }
  | { kind: "beat"; every: number; decay: number; floor: number }
  | { kind: "alternate"; valueType: ValueType; values: ModValue[]; every: number }
  | { kind: "random"; valueType: ValueType; min: number; max: number; every: number }
  | { kind: "wave"; min: number; max: number; every: number; shape: WaveShape };

export type NodeKind = NodeData["kind"];

export interface GNode {
  id: string;
  x: number;
  y: number;
  data: NodeData;
}

export interface Wire {
  id: string;
  from: string;
  fromPort: string;
  to: string;
  toPort: string;
}

export interface View {
  x: number;
  y: number;
  zoom: number;
}

export interface Clip {
  id: string;
  track: number;
  /// In beats from the start of the show.
  start: number;
  length: number;
  /// The look node it plays, or null while nothing is attached.
  node: string | null;
  /// Fade in, in beats.
  fade: number;
}

export interface Timeline {
  tracks: number;
  loop: boolean;
  clips: Clip[];
  /// Horizontal zoom.
  pxPerBeat: number;
}

export interface Graph {
  version: 2;
  nodes: GNode[];
  wires: Wire[];
  view: View;
  timeline: Timeline;
}

export interface PortDef {
  id: string;
  type: PortType;
  label: string;
  valueType?: ValueType;
}

export interface Problem {
  node?: string;
  clip?: string;
  message: string;
}

export interface Segment {
  start: number;
  end: number;
}

export interface Compiled {
  steps: Step[];
  ending: Ending;
  /// Where each compiled step sits on the timeline, to place the playhead.
  segments: Segment[];
  problems: Problem[];
}

export const BLACK: Color = { r: 0, g: 0, b: 0, w: 0 };
const DARK: EffectSpec = { effect: "solid", params: { color: BLACK, intensity: 0 } };
const MAX_LAYERS = 8;
export const MAX_TRACKS = 6;
export const DEFAULT_CLIP_BEATS = 16;

export function isColor(value: unknown): value is Color {
  return typeof value === "object" && value !== null && "r" in value && "g" in value && "b" in value;
}

export function isModifier(kind: NodeKind) {
  return kind === "alternate" || kind === "random" || kind === "wave";
}

export function isLook(kind: NodeKind) {
  return kind === "effect" || kind === "mix" || kind === "beat";
}

export function modifierType(data: NodeData): ValueType {
  return data.kind === "alternate" || data.kind === "random" ? data.valueType : "number";
}

// ------------------------------------------------------------------ ports

/// Every parameter of a look node a modifier can drive.
export function paramPorts(node: GNode): PortDef[] {
  const d = node.data;
  if (d.kind === "effect") {
    const params = { ...defaultParamsFor(d.effect), ...d.params };
    return Object.entries(params).flatMap(([key, value]): PortDef[] =>
      typeof value === "number"
        ? [{ id: `p:${key}`, type: "value" as const, label: paramMetaFor(key).label, valueType: "number" as const }]
        : isColor(value)
          ? [{ id: `p:${key}`, type: "value" as const, label: paramMetaFor(key).label, valueType: "color" as const }]
          : [],
    );
  }
  if (d.kind === "mix") return [{ id: "p:opacity", type: "value", label: "Amount", valueType: "number" }];
  if (d.kind === "beat") {
    return [
      { id: "p:every", type: "value", label: "Every", valueType: "number" },
      { id: "p:decay", type: "value", label: "Decay", valueType: "number" },
      { id: "p:floor", type: "value", label: "Floor", valueType: "number" },
    ];
  }
  return [];
}

/// The current value of a parameter, to start a modifier from.
export function paramValue(node: GNode, key: string): unknown {
  const d = node.data;
  if (d.kind === "effect") return d.params[key] ?? defaultParamsFor(d.effect)[key];
  if (d.kind === "mix" && key === "opacity") return d.opacity;
  if (d.kind === "beat") return d[key as "every" | "decay" | "floor"];
  return undefined;
}

/// The ports a node shows. A look node shows only its driven parameters,
/// unless `reveal` asks for all of them — while a value wire is being drawn.
export function portsOf(node: GNode, graph: Graph, reveal: ValueType | "any" | null) {
  const d = node.data;
  const inputs: PortDef[] = [];
  const outputs: PortDef[] = [];
  if (d.kind === "mix") inputs.push({ id: "base", type: "look", label: "Under" }, { id: "top", type: "look", label: "Over" });
  if (d.kind === "beat") inputs.push({ id: "look", type: "look", label: "Look" });
  if (isLook(d.kind)) {
    outputs.push({ id: "look", type: "look", label: d.kind === "beat" ? "On beat" : "Look" });
    for (const port of paramPorts(node)) {
      const wired = graph.wires.some((w) => w.to === node.id && w.toPort === port.id);
      if (wired || reveal === "any" || reveal === port.valueType) inputs.push(port);
    }
  } else {
    outputs.push({ id: "value", type: "value", label: modifierType(d) === "color" ? "Colour" : "Value", valueType: modifierType(d) });
  }
  return { inputs, outputs };
}

// ----------------------------------------------------------------- layout

export const NODE_WIDTH = 190;
export const HEADER = 28;
export const PORT_ROW = 20;
export const THUMB = 40;
export const SUMMARY = 22;

export function nodeHeight(node: GNode, ports: { inputs: PortDef[]; outputs: PortDef[] }) {
  const rows = Math.max(ports.inputs.length, ports.outputs.length, 1);
  const extra = isLook(node.data.kind) ? THUMB + 10 : SUMMARY + 8;
  return HEADER + 6 + rows * PORT_ROW + extra;
}

export function portOffset(ports: { inputs: PortDef[]; outputs: PortDef[] }, side: "in" | "out", portId: string) {
  const list = side === "in" ? ports.inputs : ports.outputs;
  const row = Math.max(0, list.findIndex((p) => p.id === portId));
  return { x: side === "in" ? 0 : NODE_WIDTH, y: HEADER + 6 + row * PORT_ROW + PORT_ROW / 2 };
}

// --------------------------------------------------------------- building

export function newId() {
  return crypto.randomUUID().slice(0, 8);
}

export function makeNode(data: NodeData, x: number, y: number): GNode {
  return { id: newId(), x: Math.round(x), y: Math.round(y), data };
}

export function defaultData(kind: NodeKind): NodeData {
  switch (kind) {
    case "mix":
      return { kind, blend: "add", opacity: 1 };
    case "beat":
      return { kind, every: 1, decay: 0.5, floor: 0 };
    case "alternate":
      return { kind, valueType: "number", values: [0.5, 2], every: 4 };
    case "random":
      return { kind, valueType: "number", min: 0, max: 1, every: 1 };
    case "wave":
      return { kind, min: 0, max: 1, every: 8, shape: "sine" };
    case "effect":
      return { kind, name: "Solid", effect: "solid", params: {} };
  }
}

export function emptyTimeline(): Timeline {
  return { tracks: 2, loop: true, clips: [], pxPerBeat: 14 };
}

export function emptyGraph(): Graph {
  return { version: 2, nodes: [], wires: [], view: { x: 60, y: 40, zoom: 1 }, timeline: emptyTimeline() };
}

/// Beats a step of an older show lasted: its beats, else its seconds at 120
/// BPM, else (a step waiting for GO) two bars.
function beatsOf(step: Step) {
  if (step.hold_beats != null && step.hold_beats > 0) return step.hold_beats;
  if (step.hold_seconds != null && step.hold_seconds > 0) return Math.max(1, Math.round(step.hold_seconds * 2));
  return 8;
}

/// Lays a show from the Shows tab out as clips, one look node per step.
export function graphFromSequence(sequence: Sequence): Graph {
  const graph = emptyGraph();
  let at = 0;
  sequence.steps.forEach((step, index) => {
    const node = makeNode(
      { kind: "effect", name: step.name || step.effect.effect, effect: step.effect.effect, params: step.effect.params ?? {} },
      40 + (index % 4) * 230,
      30 + Math.floor(index / 4) * 130,
    );
    const length = beatsOf(step);
    const fade = step.transition.type === "fade" ? Math.round(step.transition.duration_seconds * 2 * 4) / 4 : 0;
    graph.nodes.push(node);
    graph.timeline.clips.push({ id: newId(), track: 0, start: at, length, node: node.id, fade });
    at += length;
  });
  graph.timeline.loop = sequence.ending.type === "loop" || sequence.ending.type === "loop_from";
  return graph;
}

/// Opens a graph saved by any version of the editor. The first one chained
/// Start and Step nodes; those become clips, in order.
export function migrate(raw: unknown): Graph {
  const old = raw as { version?: number; nodes?: GNode[]; wires?: Wire[]; view?: View; timeline?: Timeline };
  if (old?.version === 2 && old.timeline) return old as Graph;

  type OldNode = { id: string; x: number; y: number; data: { kind: string; [key: string]: unknown } };
  const nodes = (old?.nodes ?? []) as unknown as OldNode[];
  const wires = old?.wires ?? [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const next = (id: string) => byId.get(wires.find((w) => w.from === id && w.fromPort === "next")?.to ?? "");
  const lookOf = (id: string) => wires.find((w) => w.to === id && w.toPort === "look")?.from ?? null;

  const timeline = emptyTimeline();
  timeline.loop = false;
  const start = nodes.find((n) => n.data.kind === "start");
  const seen = new Set<string>();
  let at = 0;
  let current = start ? next(start.id) : undefined;
  while (current && current.data.kind === "step") {
    if (seen.has(current.id)) {
      timeline.loop = true;
      break;
    }
    seen.add(current.id);
    const d = current.data as unknown as { hold: number | null; unit: string; transition: Transition };
    const length = d.hold == null ? 8 : d.unit === "beats" ? d.hold : Math.max(1, Math.round(d.hold * 2));
    const fade = d.transition?.type === "fade" ? Math.round(d.transition.duration_seconds * 8) / 4 : 0;
    timeline.clips.push({ id: newId(), track: 0, start: at, length, node: lookOf(current.id), fade });
    at += length;
    current = next(current.id);
  }

  const timeNodes = new Set(nodes.filter((n) => ["start", "step", "cue"].includes(n.data.kind)).map((n) => n.id));
  return {
    version: 2,
    nodes: nodes.filter((n) => !timeNodes.has(n.id)) as unknown as GNode[],
    wires: wires.filter((w) => !timeNodes.has(w.from) && !timeNodes.has(w.to)),
    view: old?.view ?? { x: 60, y: 40, zoom: 1 },
    timeline,
  };
}

// ------------------------------------------------------------- connecting

export function inputOf(graph: Graph, nodeId: string, port: string): GNode | undefined {
  const wire = graph.wires.find((w) => w.to === nodeId && w.toPort === port);
  return wire ? graph.nodes.find((n) => n.id === wire.from) : undefined;
}

/// Everything feeding a node's picture, however far back.
function upstream(graph: Graph, nodeId: string, seen = new Set<string>()): Set<string> {
  for (const wire of graph.wires) {
    if (wire.to !== nodeId || seen.has(wire.from) || wire.fromPort !== "look") continue;
    seen.add(wire.from);
    upstream(graph, wire.from, seen);
  }
  return seen;
}

/// A modifier made to drive a parameter of another kind takes that kind,
/// starting from the parameter's own value. Only while it drives nothing.
function adapt(data: NodeData, target: GNode, key: string, type: ValueType): NodeData | string {
  const current = paramValue(target, key);
  const range = rangeFor(key);
  if (type === "color") {
    const base = isColor(current) ? { ...current, w: current.w ?? 0 } : { r: 255, g: 0, b: 80, w: 0 };
    if (data.kind === "alternate") return { ...data, valueType: "color", values: [base, { r: 0, g: 120, b: 255, w: 0 }] };
    if (data.kind === "random") return { ...data, valueType: "color" };
    return "A Wave drives numbers: use Alternate or Random for a colour";
  }
  const value = typeof current === "number" ? current : range.min;
  const high = Math.min(range.max, value === 0 ? range.max : value * 2);
  const low = Math.max(range.min, value / 2);
  if (data.kind === "alternate") return { ...data, valueType: "number", values: [value, high] };
  if (data.kind === "random") return { ...data, valueType: "number", min: low, max: high };
  if (data.kind === "wave") return { ...data, min: low, max: high };
  return data;
}

/// Plugs an output into an input, or explains why not. An input keeps only
/// its newest wire.
export function connect(
  graph: Graph,
  from: string,
  fromPort: string,
  to: string,
  toPort: string,
): { graph: Graph } | { error: string } {
  const source = graph.nodes.find((n) => n.id === from);
  const target = graph.nodes.find((n) => n.id === to);
  if (!source || !target || from === to) return { error: "" };
  const out = portsOf(source, graph, null).outputs.find((p) => p.id === fromPort);
  const input = portsOf(target, graph, "any").inputs.find((p) => p.id === toPort);
  if (!out || !input) return { error: "" };
  if (out.type !== input.type) {
    return { error: out.type === "look" ? "A look goes into a Look input or onto the timeline" : "A modifier goes into a parameter" };
  }
  let nodes = graph.nodes;
  if (out.type === "look" && upstream(graph, from).has(to)) return { error: "That would feed a look into itself" };
  if (out.type === "value" && out.valueType !== input.valueType) {
    const drives = graph.wires.some((w) => w.from === from && w.fromPort === fromPort);
    if (drives) return { error: `This modifier drives ${out.valueType === "color" ? "colours" : "numbers"}` };
    const adapted = adapt(source.data, target, toPort.slice(2), input.valueType!);
    if (typeof adapted === "string") return { error: adapted };
    nodes = nodes.map((n) => (n.id === from ? { ...n, data: adapted } : n));
  }
  const wires = graph.wires.filter((w) => !(w.to === to && w.toPort === toPort));
  wires.push({ id: newId(), from, fromPort, to, toPort });
  return { graph: { ...graph, nodes, wires } };
}

export function removeNode(graph: Graph, id: string): Graph {
  return {
    ...graph,
    nodes: graph.nodes.filter((n) => n.id !== id),
    wires: graph.wires.filter((w) => w.from !== id && w.to !== id),
    timeline: { ...graph.timeline, clips: graph.timeline.clips.map((c) => (c.node === id ? { ...c, node: null } : c)) },
  };
}

// -------------------------------------------------------------- compiling

const EVERY_LABELS: Record<number, string> = { 0.25: "¼", 0.5: "½", 1: "1 beat", 2: "2 beats", 4: "1 bar", 8: "2 bars", 16: "4 bars" };

export function everyLabel(beats: number) {
  return EVERY_LABELS[beats] ?? `${beats} beats`;
}

export function displayName(node: GNode): string {
  const d = node.data;
  switch (d.kind) {
    case "effect":
      return d.name || d.effect;
    case "mix":
      return "Mix";
    case "beat":
      return "Beat";
    case "alternate":
      return "Alternate";
    case "random":
      return d.valueType === "color" ? "Random colour" : "Random";
    case "wave":
      return "Wave";
  }
}

function hash(text: string) {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  return h >>> 0;
}

/// What a modifier sends the engine.
export function sourceOf(node: GNode): Record<string, unknown> | null {
  const d = node.data;
  const salt = hash(node.id);
  switch (d.kind) {
    case "alternate":
      return { type: "alternate", values: d.values, every: d.every };
    case "random":
      return d.valueType === "color"
        ? { type: "random_color", every: d.every, salt }
        : { type: "random", min: d.min, max: d.max, every: d.every, salt };
    case "wave":
      return { type: "wave", min: d.min, max: d.max, every: d.every, shape: d.shape };
    default:
      return null;
  }
}

type Binding = { path: string; source: Record<string, unknown> };

/// The node's driven parameters, each at the path `pathOf` gives it.
function bindingsOf(graph: Graph, nodeId: string, pathOf: (key: string) => string): Binding[] {
  return graph.wires.flatMap((w) => {
    if (w.to !== nodeId || !w.toPort.startsWith("p:")) return [];
    const modifier = graph.nodes.find((n) => n.id === w.from);
    const source = modifier ? sourceOf(modifier) : null;
    return source ? [{ path: pathOf(w.toPort.slice(2)), source }] : [];
  });
}

function wrap(spec: EffectSpec, bindings: Binding[]): EffectSpec {
  return bindings.length === 0 ? spec : { effect: "modulate", params: { look: spec, bindings } };
}

type Layer = EffectSpec & { blend: Blend; opacity: number };

/// The picture a look node puts out, as an effect the engine can build.
export function lookSpec(graph: Graph, nodeId: string, problems: Problem[] = [], seen = new Set<string>()): EffectSpec {
  const node = graph.nodes.find((n) => n.id === nodeId);
  if (!node || seen.has(nodeId)) return DARK;
  const inner = new Set(seen).add(nodeId);
  const d = node.data;

  switch (d.kind) {
    case "effect":
      return wrap({ effect: d.effect, params: d.params }, bindingsOf(graph, nodeId, (key) => `/${key}`));
    case "beat": {
      const source = inputOf(graph, nodeId, "look");
      if (!source) problems.push({ node: nodeId, message: "Beat has nothing plugged into its Look input" });
      const look = source ? lookSpec(graph, source.id, problems, inner) : DARK;
      const spec = { effect: "beat", params: { every: d.every, decay: d.decay, floor: d.floor, look } };
      return wrap(spec, bindingsOf(graph, nodeId, (key) => `/${key}`));
    }
    case "mix": {
      const bindings: Binding[] = [];
      const layers = stack(graph, nodeId, problems, inner, bindings);
      if (layers.length > MAX_LAYERS) {
        problems.push({ node: nodeId, message: `${layers.length} looks in one mix: only the first ${MAX_LAYERS} play` });
      }
      return wrap({ effect: "layers", params: { background: BLACK, layers } }, bindings);
    }
    default:
      return DARK;
  }
}

/// A chain of mixes flattens into one stack, bottom first: one level of
/// nesting in the engine instead of one per mix. A driven amount points at
/// its layer in that stack.
function stack(graph: Graph, mixId: string, problems: Problem[], seen: Set<string>, bindings: Binding[]): Layer[] {
  const mix = graph.nodes.find((n) => n.id === mixId);
  if (!mix || mix.data.kind !== "mix") return [];
  const base = inputOf(graph, mixId, "base");
  const top = inputOf(graph, mixId, "top");
  const layers: Layer[] = [];

  if (base && base.data.kind === "mix" && !seen.has(base.id)) {
    layers.push(...stack(graph, base.id, problems, new Set(seen).add(base.id), bindings));
  } else if (base) {
    layers.push({ ...lookSpec(graph, base.id, problems, seen), blend: "add", opacity: 1 });
  }
  if (top) {
    const index = layers.length;
    layers.push({ ...lookSpec(graph, top.id, problems, seen), blend: mix.data.blend, opacity: mix.data.opacity });
    bindings.push(...bindingsOf(graph, mixId, () => `/layers/${index}/opacity`));
  }
  if (!base && !top) problems.push({ node: mixId, message: "Mix has nothing plugged in" });
  return layers;
}

export function clipEnd(clip: Clip) {
  return clip.start + clip.length;
}

/// Cuts the timeline wherever a clip starts or ends, and stacks the clips
/// playing in each piece, bottom track first.
export function compile(graph: Graph): Compiled {
  const problems: Problem[] = [];
  const clips = graph.timeline.clips;
  if (clips.length === 0) problems.push({ message: "The timeline is empty: drag a look onto it" });

  for (const clip of clips) {
    if (!clip.node || !graph.nodes.some((n) => n.id === clip.node)) {
      problems.push({ clip: clip.id, message: "A clip has no look attached: drag a look output onto it" });
    }
  }

  const end = Math.max(0, ...clips.map(clipEnd));
  const cuts = [...new Set([0, ...clips.map((c) => c.start), ...clips.map(clipEnd)])]
    .filter((t) => t >= 0 && t <= end)
    .sort((a, b) => a - b);

  const specs = new Map<string, EffectSpec>();
  const specOf = (clip: Clip) => {
    if (!clip.node) return DARK;
    if (!specs.has(clip.node)) specs.set(clip.node, lookSpec(graph, clip.node, problems));
    return specs.get(clip.node)!;
  };

  const steps: Step[] = [];
  const segments: Segment[] = [];
  for (let i = 0; i + 1 < cuts.length; i++) {
    const [t0, t1] = [cuts[i], cuts[i + 1]];
    const active = clips.filter((c) => c.start <= t0 && clipEnd(c) > t0).sort((a, b) => a.track - b.track);
    const looks = active.map(specOf);
    const effect: EffectSpec =
      looks.length === 0
        ? DARK
        : looks.length === 1
          ? looks[0]
          : { effect: "layers", params: { background: BLACK, layers: looks.map((l) => ({ ...l, blend: "add", opacity: 1 })) } };
    const fade = Math.max(0, ...active.filter((c) => c.start === t0).map((c) => c.fade));
    const names = active.map((c) => {
      const node = graph.nodes.find((n) => n.id === c.node);
      return node ? displayName(node) : "Nothing";
    });
    steps.push({
      name: names.join(" + ") || "Dark",
      effect,
      transition: fade > 0 ? { type: "fade", duration_seconds: 1 } : { type: "cut" },
      hold_seconds: null,
      hold_beats: t1 - t0,
      fade_beats: fade > 0 ? fade : null,
    });
    segments.push({ start: t0, end: t1 });
  }

  for (const node of graph.nodes) {
    if (!isModifier(node.data.kind)) continue;
    if (!graph.wires.some((w) => w.from === node.id)) {
      problems.push({ node: node.id, message: `${displayName(node)} drives nothing: wire it into a parameter` });
    }
  }

  return { steps, ending: graph.timeline.loop ? { type: "loop" } : { type: "hold_last" }, segments, problems };
}
