// The show behind the Nodes window, and how it turns into the plain sequence
// the engine plays.
//
// Time lives on the timeline: clips on tracks, counted in seconds. Each clip
// is attached to a look node of the graph below it, and clips playing at
// the same moment on different tracks are stacked.
//
// The graph only makes pictures. Two kinds of wire run through it:
//  - look wires (amber): effects feed Mix nodes, colours paint shapes, and
//    looks feed clips;
//  - value wires (green): modifiers (Alternate, Random, Wave) drive any
//    parameter of a look node — a speed, a colour, a mix amount — over time.
//
// The engine never sees the graph: the editor compiles it on every change
// and stores it beside the compiled steps, to reopen it.

import { defaultParamsFor, effectLabel, isColorEffect, isHiddenParam, paramMetaFor, rangeFor } from "../effectDefaults";

export type Blend = "add" | "lighten" | "over" | "multiply" | "cut";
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
  /// The library look it plays, by id, instead of its own.
  look?: string | null;
};
export type Sequence = { name: string; steps: Step[]; ending: Ending; graph?: unknown; show_clock?: boolean };

export type NodeData =
  | { kind: "effect"; name: string; effect: string; params: Record<string, unknown> }
  | { kind: "mix"; blend: Blend; opacity: number }
  /// A look of the library, linked: it plays whatever that look is now.
  | { kind: "link"; id: string; name: string }
  | { kind: "alternate"; valueType: ValueType; values: ModValue[]; every: number }
  | { kind: "random"; valueType: ValueType; min: number; max: number; every: number }
  | { kind: "wave"; min: number; max: number; every: number; shape: WaveShape };

export type NodeKind = NodeData["kind"];

export interface GNode {
  id: string;
  x: number;
  y: number;
  data: NodeData;
  /// Hides the parameters nothing drives, to keep a big node small.
  folded?: boolean;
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
  /// In seconds from the start of the sequence.
  start: number;
  length: number;
  /// The look node it plays, or null while nothing is attached.
  node: string | null;
  /// Fade in, in seconds.
  fade: number;
}

export interface Timeline {
  tracks: number;
  loop: boolean;
  clips: Clip[];
  /// Horizontal zoom.
  pxPerSecond: number;
}

export interface Graph {
  version: 3;
  nodes: GNode[];
  wires: Wire[];
  view: View;
  /// A sequence's clips. A look's graph keeps an empty one.
  timeline: Timeline;
  /// In a look's graph, the node that is the look.
  output?: string | null;
}

/// A look of the library: what the engine plays, and the nodes it was made of.
export type Look = { id: string; name: string; effect: EffectSpec; graph?: unknown };

export interface PortDef {
  id: string;
  type: PortType;
  label: string;
  valueType?: ValueType;
  /// A look input that stands for one of the node's colours also takes a
  /// colour modifier, which then drives that colour.
  accepts?: ValueType;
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
export const DEFAULT_CLIP_SECONDS = 8;

export function isColor(value: unknown): value is Color {
  return typeof value === "object" && value !== null && "r" in value && "g" in value && "b" in value;
}

export function isModifier(kind: NodeKind) {
  return kind === "alternate" || kind === "random" || kind === "wave";
}

export function isLook(kind: NodeKind) {
  return kind === "effect" || kind === "mix" || kind === "link";
}

/// Colours made of two colours, either of which can be a whole look
/// instead: the effect then fades between the two looks, pixel by pixel,
/// where it used to fade between the two colours — a gradient from a fire to
/// a sea, a noise cloud of both, a crossfade from one to the other.
const SLOT_KEYS: Record<string, [string, string]> = {
  noise: ["low", "high"],
  gradient: ["start", "end"],
  plasma: ["color_a", "color_b"],
  random: ["color_a", "color_b"],
  fade: ["from", "to"],
};

/// A setting's name on a node.
export function paramLabel(key: string) {
  return paramMetaFor(key).label.replace(/Color/, "Colour");
}

export const LOOK_SLOTS: Record<string, { key: string; label: string }[]> = Object.fromEntries(
  Object.entries(SLOT_KEYS).map(([effect, keys]) => [effect, keys.map((key) => ({ key, label: paramLabel(key) }))]),
);

export function slotsOf(node: GNode) {
  return node.data.kind === "effect" ? (LOOK_SLOTS[node.data.effect] ?? []) : [];
}

const WHITE: Color = { r: 255, g: 255, b: 255, w: 0 };

/// Bricks that take a whole look, plugged into their Look input, and change
/// it: move it, cut its dim light away, turn it down.
export const TRANSFORMS = ["move", "levels", "dim"];

export function isTransform(effect: string) {
  return TRANSFORMS.includes(effect);
}

/// An effect that draws a shape, which a colour can paint.
export function isShape(node: GNode) {
  return (
    node.data.kind === "effect" && !isColorEffect(node.data.effect) && !isComposite(node.data.effect) && !isTransform(node.data.effect)
  );
}

export function modifierType(data: NodeData): ValueType {
  return data.kind === "alternate" || data.kind === "random" ? data.valueType : "number";
}

// ------------------------------------------------------------------ ports

/// Whether a colour is plugged into a shape's Colour input.
export function isPainted(node: GNode, graph: Graph) {
  return isShape(node) && graph.wires.some((w) => w.to === node.id && w.toPort === "color");
}

/// Every parameter of a look node a modifier can drive, the ones that do
/// nothing as it stands left out (see `isHiddenParam`). With `all`, those too.
export function paramPorts(node: GNode, graph?: Graph, all = false): PortDef[] {
  const d = node.data;
  if (d.kind === "effect") {
    const params = { ...defaultParamsFor(d.effect), ...d.params };
    const painted = graph ? isPainted(node, graph) : false;
    return Object.entries(params)
      .filter(([key]) => (all || !isHiddenParam(d.effect, key, d.params, { painted })))
      .flatMap(([key, value]): PortDef[] =>
      typeof value === "number"
        ? [{ id: `p:${key}`, type: "value" as const, label: paramLabel(key), valueType: "number" as const }]
        : isColor(value)
          ? [{ id: `p:${key}`, type: "value" as const, label: paramLabel(key), valueType: "color" as const }]
          : [],
    );
  }
  if (d.kind === "mix") return [{ id: "p:opacity", type: "value", label: "Amount", valueType: "number" }];
  return [];
}

/// The current value of a parameter, to start a modifier from.
export function paramValue(node: GNode, key: string): unknown {
  const d = node.data;
  if (d.kind === "effect") return d.params[key] ?? defaultParamsFor(d.effect)[key];
  if (d.kind === "mix" && key === "opacity") return d.opacity;
  return undefined;
}

/// The ports a node shows: every parameter of a look node, or, when it is
/// folded, only the driven ones — unless `reveal` asks for the others while
/// a value wire is drawn.
export function portsOf(node: GNode, graph: Graph, reveal: ValueType | "any" | null) {
  const d = node.data;
  const inputs: PortDef[] = [];
  const outputs: PortDef[] = [];
  // Every look node has one output, the look; its look inputs come first,
  // then its settings.
  if (d.kind === "mix") inputs.push({ id: "base", type: "look", label: "Bottom" }, { id: "top", type: "look", label: "Top" });
  // A shape takes its colour from whatever is plugged in here; a two-colour
  // colour takes a whole look in place of either colour.
  const colours = d.kind === "effect" ? { ...defaultParamsFor(d.effect), ...d.params } : {};
  const lookInput = (id: string, label: string): PortDef => ({ id, type: "look", label, accepts: isColor(colours[id]) ? "color" : undefined });
  if (isShape(node)) inputs.push(lookInput("color", "Colour"));
  if (d.kind === "effect" && isTransform(d.effect)) inputs.push({ id: "source", type: "look", label: "Look" });
  for (const slot of slotsOf(node)) inputs.push(lookInput(slot.key, slot.label));
  // Such an input is also where that colour is set and driven: the colour
  // gets no row of its own.
  const lookInputs = new Set(inputs.filter((i) => i.accepts).map((i) => i.id));
  if (isLook(d.kind)) {
    outputs.push({ id: "look", type: "look", label: "Look" });
    const shown = new Set(paramPorts(node, graph).map((p) => p.id));
    for (const port of paramPorts(node, graph, true)) {
      const wired = graph.wires.some((w) => w.to === node.id && w.toPort === port.id);
      // A setting that does nothing as things stand shows only while driven.
      if (!shown.has(port.id) && !wired) continue;
      if (lookInputs.has(port.id.slice(2))) continue;
      if (!node.folded || wired || reveal === "any" || reveal === port.valueType) inputs.push(port);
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

/// A node is its header — with its one output on the right edge — then a
/// row per input, then its picture or its summary.
export function nodeHeight(node: GNode, ports: { inputs: PortDef[]; outputs: PortDef[] }) {
  const extra = isLook(node.data.kind) ? THUMB + 10 : SUMMARY + 8;
  return HEADER + 4 + ports.inputs.length * PORT_ROW + extra;
}

export function portOffset(ports: { inputs: PortDef[]; outputs: PortDef[] }, side: "in" | "out", portId: string) {
  if (side === "out") return { x: NODE_WIDTH, y: HEADER / 2 };
  // A driven colour lands on the look input that stands for it.
  const at = ports.inputs.findIndex((p) => p.id === portId);
  const row = Math.max(0, at >= 0 ? at : ports.inputs.findIndex((p) => p.accepts && `p:${p.id}` === portId));
  return { x: 0, y: HEADER + 4 + row * PORT_ROW + PORT_ROW / 2 };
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
    case "alternate":
      return { kind, valueType: "number", values: [0.5, 2], every: 2 };
    case "random":
      return { kind, valueType: "number", min: 0, max: 1, every: 0.5 };
    case "wave":
      return { kind, min: 0, max: 1, every: 4, shape: "sine" };
    case "effect":
      return { kind, name: "Solid", effect: "solid", params: {} };
    case "link":
      return { kind, id: "", name: "Look" };
  }
}

export function emptyTimeline(): Timeline {
  return { tracks: 2, loop: true, clips: [], pxPerSecond: 28 };
}

export function emptyGraph(): Graph {
  return { version: 3, nodes: [], wires: [], view: { x: 60, y: 40, zoom: 1 }, timeline: emptyTimeline() };
}

/// The look a look's graph makes: its output node's picture, dark until it
/// has one.
export function compileLook(graph: Graph): { effect: EffectSpec; problems: Problem[] } {
  const problems: Problem[] = [];
  const output = graph.output && graph.nodes.some((n) => n.id === graph.output) ? graph.output : null;
  if (!output) problems.push({ message: "Pick the look's output: drag a look node's output onto the Output bar" });
  const effect = output ? lookSpec(graph, output, problems) : DARK;
  for (const node of graph.nodes) {
    if (isModifier(node.data.kind) && !graph.wires.some((w) => w.from === node.id)) {
      problems.push({ node: node.id, message: `${displayName(node)} drives nothing: wire it into a parameter` });
    }
  }
  return { effect, problems };
}

/// A look's graph as it opens in the editor: its own nodes when it was made
/// with them, else the nodes its effect is made of.
export function graphOfLook(look: Look): Graph {
  if (look.graph) {
    const graph = migrate(structuredClone(look.graph));
    if (graph.output !== undefined) return graph;
  }
  const graph = emptyGraph();
  const built = nodesFromSpec(look.effect, look.name, 60, 60);
  return { ...graph, nodes: built.nodes, wires: built.wires, output: built.root };
}

/// Copies a look's nodes into another graph, new ids, laid out from (x, y):
/// what a link becomes when it is detached.
export function copyOfLook(look: Look, x: number, y: number): { nodes: GNode[]; wires: Wire[]; root: string } | null {
  const source = graphOfLook(look);
  if (!source.output) return null;
  const ids = new Map(source.nodes.map((n) => [n.id, newId()]));
  const xs = source.nodes.map((n) => n.x);
  const ys = source.nodes.map((n) => n.y);
  const [minX, minY] = [Math.min(...xs), Math.min(...ys)];
  return {
    nodes: source.nodes.map((n) => ({ ...structuredClone(n), id: ids.get(n.id)!, x: n.x - minX + x, y: n.y - minY + y })),
    wires: source.wires
      .filter((w) => ids.has(w.from) && ids.has(w.to))
      .map((w) => ({ ...w, id: newId(), from: ids.get(w.from)!, to: ids.get(w.to)! })),
    root: ids.get(source.output)!,
  };
}

/// Seconds a step lasted; one waiting for GO gets four.
function secondsOf(step: Step) {
  return step.hold_seconds != null && step.hold_seconds > 0 ? step.hold_seconds : 4;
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
    const length = secondsOf(step);
    const fade = step.transition.type === "fade" ? step.transition.duration_seconds : 0;
    graph.nodes.push(node);
    graph.timeline.clips.push({ id: newId(), track: 0, start: at, length, node: node.id, fade });
    at += length;
  });
  graph.timeline.loop = sequence.ending.type === "loop" || sequence.ending.type === "loop_from";
  return graph;
}

/// Seconds in a beat at the 120 BPM shows were made at when they counted beats.
const SECONDS_PER_BEAT = 0.5;

/// Opens a graph saved by any version of the editor. The first one chained
/// Start and Step nodes; those become clips, in order. The second counted
/// beats; the third counts seconds.
export function migrate(raw: unknown): Graph {
  const old = raw as { version?: number; nodes?: GNode[]; wires?: Wire[]; view?: View; timeline?: Timeline };
  if (old?.version === 3 && old.timeline) return old as Graph;
  if (old?.version === 2 && old.timeline) return fromBeats(old as unknown as BeatGraph);
  return fromBeats(fromChain(old));
}

type BeatGraph = Omit<Graph, "version" | "timeline"> & { version: 2; timeline: Omit<Timeline, "pxPerSecond"> & { pxPerBeat: number } };

/// What a held-to-the-beat effect becomes: the speed that made the same move
/// in the same time (see the engine's `settle`).
function settleParams(effect: string, params: Record<string, unknown>) {
  const sync = params.sync;
  if (typeof sync !== "number") return params;
  const next = { ...params };
  delete next.sync;
  if (sync > 0) {
    const speed = 1 / (sync * SECONDS_PER_BEAT * (effect === "bounce" ? 2 : 1));
    const key = ["speed", "rate", "frequency"].find((k) => k in next) ?? "speed";
    const sign = typeof next[key] === "number" && (next[key] as number) < 0 ? -1 : 1;
    next[key] = sign * speed;
  }
  return next;
}

/// A graph counted in beats, counted in seconds. Beat nodes go: what fed
/// one feeds what it fed.
function fromBeats(old: BeatGraph): Graph {
  type Any = { kind: string; [key: string]: unknown };
  const beats = new Set(old.nodes.filter((n) => (n.data as Any).kind === "beat").map((n) => n.id));
  const sourceOf = (id: string, seen = new Set<string>()): string | null => {
    const from = old.wires.find((w) => w.to === id && w.toPort === "look")?.from ?? null;
    if (from && beats.has(from) && !seen.has(from)) return sourceOf(from, seen.add(from));
    return from;
  };
  const wires: Wire[] = [];
  for (const w of old.wires) {
    if (beats.has(w.to)) continue;
    if (!beats.has(w.from)) {
      wires.push(w);
      continue;
    }
    const from = sourceOf(w.from);
    if (from) wires.push({ ...w, from });
  }
  const nodes = old.nodes
    .filter((n) => !beats.has(n.id))
    .map((n): GNode => {
      const d = n.data;
      if (d.kind === "effect") return { ...n, data: { ...d, params: settleParams(d.effect, d.params) } };
      if (isModifier(d.kind)) return { ...n, data: { ...d, every: (d as { every: number }).every * SECONDS_PER_BEAT } as NodeData };
      return n;
    });
  const clipNode = (id: string | null) => (id && beats.has(id) ? sourceOf(id) : id);
  const t = old.timeline;
  return {
    version: 3,
    nodes,
    wires,
    view: old.view,
    timeline: {
      tracks: t.tracks,
      loop: t.loop,
      clips: t.clips.map((c) => ({
        ...c,
        node: clipNode(c.node),
        start: c.start * SECONDS_PER_BEAT,
        length: c.length * SECONDS_PER_BEAT,
        fade: c.fade * SECONDS_PER_BEAT,
      })),
      pxPerSecond: (t.pxPerBeat ?? 14) / SECONDS_PER_BEAT,
    },
  };
}

/// The very first graphs: Start and Step nodes chained in order.
function fromChain(old: { nodes?: GNode[]; wires?: Wire[]; view?: View } | undefined): BeatGraph {
  type OldNode = { id: string; x: number; y: number; data: { kind: string; [key: string]: unknown } };
  const nodes = (old?.nodes ?? []) as unknown as OldNode[];
  const wires = old?.wires ?? [];
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const next = (id: string) => byId.get(wires.find((w) => w.from === id && w.fromPort === "next")?.to ?? "");
  const lookOf = (id: string) => wires.find((w) => w.to === id && w.toPort === "look")?.from ?? null;

  const timeline = { tracks: 2, loop: false, clips: [] as Clip[], pxPerBeat: 14 };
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
    version: 2 as const,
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
export function adapt(data: NodeData, target: GNode, key: string, type: ValueType): NodeData | string {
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
  const targetInputs = portsOf(target, graph, "any").inputs;
  let input = targetInputs.find((p) => p.id === toPort);
  // A modifier let go on a look input that stands for a colour drives that colour.
  const standsFor = targetInputs.find((p) => p.accepts && (p.id === toPort || `p:${p.id}` === toPort));
  if (out?.type === "value" && standsFor) {
    toPort = `p:${standsFor.id}`;
    input = { id: toPort, type: "value", label: standsFor.label, valueType: standsFor.accepts };
  }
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

/// A length of time as a node shows it: "0.5 s", "2 s", "1 min 30 s".
export function secondsLabel(seconds: number) {
  const s = Math.round(seconds * 100) / 100;
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  const rest = Math.round((s - m * 60) * 10) / 10;
  return rest ? `${m} min ${rest} s` : `${m} min`;
}

export function displayName(node: GNode): string {
  const d = node.data;
  switch (d.kind) {
    case "effect":
      return d.name || d.effect;
    case "mix":
      return "Mix";
    case "link":
      return d.name;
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
function bindingsOf(graph: Graph, nodeId: string, pathOf: (key: string) => string, keep: (key: string) => boolean = () => true): Binding[] {
  return graph.wires.flatMap((w) => {
    if (w.to !== nodeId || !w.toPort.startsWith("p:") || !keep(w.toPort.slice(2))) return [];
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
    {
      const slots = LOOK_SLOTS[d.effect] ?? [];
      if (slots.some((s) => inputOf(graph, nodeId, s.key))) {
        // Its cloud becomes a mask, white on black, that fades from the Low
        // look to the High one. A side with no look plugged in is its colour.
        const keys = slots.map((s) => s.key);
        const side = (key: string) => {
          const source = inputOf(graph, nodeId, key);
          if (source) return lookSpec(graph, source.id, problems, inner);
          const color = d.params[key] ?? defaultParamsFor(d.effect)[key] ?? BLACK;
          return wrap({ effect: "solid", params: { color } }, bindingsOf(graph, nodeId, () => "/color", (k) => k === key));
        };
        const mask = wrap(
          { effect: d.effect, params: { ...d.params, [keys[0]]: BLACK, [keys[1]]: WHITE, intensity: 1 } },
          bindingsOf(graph, nodeId, (key) => `/${key}`, (k) => !keys.includes(k) && k !== "intensity"),
        );
        const intensity = typeof d.params.intensity === "number" ? d.params.intensity : 1;
        return wrap(
          { effect: "between", params: { mask, low: side(keys[0]), high: side(keys[1]), intensity } },
          bindingsOf(graph, nodeId, () => "/intensity", (k) => k === "intensity"),
        );
      }
      if (isTransform(d.effect)) {
        // With nothing plugged in, there is nothing to move or turn down.
        const input = inputOf(graph, nodeId, "source");
        const source = input ? lookSpec(graph, input.id, problems, inner) : DARK;
        if (!input) problems.push({ node: nodeId, message: `${effectLabel(d.effect)} has no look plugged in` });
        return wrap({ effect: d.effect, params: { ...d.params, source } }, bindingsOf(graph, nodeId, (key) => `/${key}`));
      }
      const shape = wrap({ effect: d.effect, params: d.params }, bindingsOf(graph, nodeId, (key) => `/${key}`));
      const paint = inputOf(graph, nodeId, "color");
      return paint ? { effect: "paint", params: { shape, color: lookSpec(graph, paint.id, problems, inner) } } : shape;
    }
    case "link":
      return { effect: "look", params: { id: d.id } };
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
      transition: fade > 0 ? { type: "fade", duration_seconds: fade } : { type: "cut" },
      hold_seconds: t1 - t0,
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

// ------------------------------------------------------------ decomposing

/// Effects that are made of other looks, and open into nodes.
export function isComposite(effect: string) {
  return effect === "layers" || effect === "modulate" || effect === "paint" || effect === "between";
}

type Target = { node: string; port: string } | null;
type Opened = { root: string; resolve: (path: string) => Target };

const BLENDS: Blend[] = ["add", "lighten", "over", "multiply", "cut"];
const COLUMN = NODE_WIDTH + 70;
const GAP = 22;

function num(value: unknown, fallback: number) {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function modifierFrom(source: Record<string, unknown>): NodeData | null {
  const every = num(source.every, 1) > 0 ? num(source.every, 1) : 1;
  switch (source.type) {
    case "alternate": {
      const values = (Array.isArray(source.values) ? source.values : []).filter(
        (v): v is ModValue => typeof v === "number" || isColor(v),
      );
      if (values.length === 0) return null;
      return { kind: "alternate", valueType: isColor(values[0]) ? "color" : "number", values, every };
    }
    case "random":
      return { kind: "random", valueType: "number", min: num(source.min, 0), max: num(source.max, 1), every };
    case "random_color":
      return { kind: "random", valueType: "color", min: 0, max: 1, every };
    case "wave": {
      const shape = (["sine", "triangle", "ramp", "square"] as WaveShape[]).find((s) => s === source.shape) ?? "sine";
      return { kind: "wave", min: num(source.min, 0), max: num(source.max, 1), every, shape };
    }
    default:
      return null;
  }
}

/// Opens a look into the nodes that make it: a stack becomes its looks
/// joined by Mix nodes, and each value a modifier drove
/// a modifier node wired to that parameter. A plain effect is one node,
/// called `name`. The nodes come laid out from (x, y), sources on the left.
export function nodesFromSpec(spec: EffectSpec, name: string, x: number, y: number): { nodes: GNode[]; wires: Wire[]; root: string } {
  const nodes: GNode[] = [];
  const wires: Wire[] = [];
  const add = (data: NodeData) => {
    const node = makeNode(data, 0, 0);
    nodes.push(node);
    return node.id;
  };
  const wire = (from: string, fromPort: string, to: string, toPort: string) => wires.push({ id: newId(), from, fromPort, to, toPort });

  function plain(spec: EffectSpec, label: string): Opened {
    const id = add({ kind: "effect", name: label, effect: spec.effect, params: structuredClone(spec.params ?? {}) });
    return { root: id, resolve: (path) => (/^\/[^/]+$/.test(path) ? { node: id, port: `p:${path.slice(1)}` } : null) };
  }

  function open(spec: EffectSpec, label: string, depth: number): Opened {
    const p = (spec.params ?? {}) as Record<string, unknown>;
    if (depth > 6) return plain(spec, label);

    if (spec.effect === "layers" && Array.isArray(p.layers) && p.layers.length > 0) {
      let current: string | null = null;
      const background = p.background;
      if (isColor(background) && (background.r || background.g || background.b || background.w)) {
        current = add({ kind: "effect", name: "Background", effect: "solid", params: { color: background } });
      }
      const children: Opened[] = [];
      const mixes: (string | null)[] = [];
      (p.layers as Record<string, unknown>[]).forEach((layer) => {
        const effect = typeof layer.effect === "string" ? layer.effect : "solid";
        const child = open({ effect, params: (layer.params as Record<string, unknown>) ?? {} }, effectLabel(effect), depth + 1);
        const blend = BLENDS.find((b) => b === layer.blend) ?? "add";
        const opacity = num(layer.opacity, 1);
        children.push(child);
        // Over black, a full layer that adds, lightens or covers is just itself.
        if (current === null && opacity === 1 && blend !== "multiply") {
          current = child.root;
          mixes.push(null);
          return;
        }
        const mix = add({ kind: "mix", blend, opacity });
        if (current) wire(current, "look", mix, "base");
        wire(child.root, "look", mix, "top");
        current = mix;
        mixes.push(mix);
      });
      return {
        root: current!,
        resolve: (path) => {
          const match = /^\/layers\/(\d+)\/(opacity|params(\/.+))$/.exec(path);
          if (!match) return null;
          const i = Number(match[1]);
          if (match[2] === "opacity") return mixes[i] ? { node: mixes[i]!, port: "p:opacity" } : null;
          return children[i]?.resolve(match[3]) ?? null;
        },
      };
    }

    if (spec.effect === "between") {
      const part = (key: string) => {
        const look = (p[key] ?? {}) as Partial<EffectSpec>;
        return { effect: typeof look.effect === "string" ? look.effect : "solid", params: (look.params ?? {}) as Record<string, unknown> };
      };
      const maskSpec = part("mask");
      const mask = open(maskSpec, label, depth + 1);
      const root = nodes.find((n) => n.id === mask.root);
      const slots = root?.data.kind === "effect" ? (LOOK_SLOTS[root.data.effect] ?? []) : [];
      if (root && root.data.kind === "effect" && slots.length === 2) {
        const params = root.data.params;
        params.intensity = num(p.intensity, 1);
        for (const [i, key] of ["low", "high"].entries()) {
          const look = part(key);
          // A plain colour goes back into the setting; a look is its own node.
          if (look.effect === "solid" && isColor(look.params.color)) params[slots[i].key] = look.params.color;
          else wire(open(look, effectLabel(look.effect), depth + 1).root, "look", root.id, slots[i].key);
        }
      }
      return mask;
    }

    if (spec.effect === "paint") {
      const part = (key: string) => {
        const look = (p[key] ?? {}) as Partial<EffectSpec>;
        const effect = typeof look.effect === "string" ? look.effect : "solid";
        return { effect, params: look.params ?? {} };
      };
      const shapeSpec = part("shape");
      const shape = open(shapeSpec, label, depth + 1);
      const color = open(part("color"), effectLabel(part("color").effect), depth + 1);
      const root = nodes.find((n) => n.id === shape.root);
      if (root?.data.kind === "effect") wire(color.root, "look", shape.root, "color");
      return shape;
    }

    if (isTransform(spec.effect)) {
      const { source, ...rest } = p;
      const look = (source ?? {}) as Partial<EffectSpec>;
      const brick = plain({ effect: spec.effect, params: rest }, label);
      if (typeof look.effect === "string" && !(look.effect === "solid" && num((look.params as Record<string, unknown>)?.intensity, 1) === 0)) {
        wire(open({ effect: look.effect, params: look.params ?? {} }, effectLabel(look.effect), depth + 1).root, "look", brick.root, "source");
      }
      return brick;
    }

    if (spec.effect === "modulate") {
      const look = (p.look ?? {}) as Partial<EffectSpec>;
      const effect = typeof look.effect === "string" ? look.effect : "solid";
      const child = open({ effect, params: look.params ?? {} }, label, depth + 1);
      for (const binding of Array.isArray(p.bindings) ? (p.bindings as Record<string, unknown>[]) : []) {
        const target = typeof binding.path === "string" ? child.resolve(binding.path) : null;
        const data = binding.source ? modifierFrom(binding.source as Record<string, unknown>) : null;
        if (target && data) wire(add(data), "value", target.node, target.port);
      }
      return child;
    }

    return plain(spec, label);
  }

  const { root } = open(spec, name, 0);
  layout(nodes, wires, x, y);
  return { nodes, wires, root };
}

/// Columns from left to right: modifiers, then each look one column right of
/// what feeds it. In a column, nodes stack, each level with what feeds it.
function layout(nodes: GNode[], wires: Wire[], x: number, y: number) {
  const graph: Graph = { version: 3, nodes, wires, view: { x: 0, y: 0, zoom: 1 }, timeline: emptyTimeline() };
  const column = new Map<string, number>();
  const columnOf = (id: string, seen = new Set<string>()): number => {
    if (column.has(id)) return column.get(id)!;
    if (seen.has(id)) return 0;
    seen.add(id);
    const sources = wires.filter((w) => w.to === id && w.fromPort === "look").map((w) => w.from);
    const value = sources.length === 0 ? 1 : 1 + Math.max(...sources.map((s) => columnOf(s, seen)));
    column.set(id, value);
    return value;
  };
  for (const node of nodes) column.set(node.id, isModifier(node.data.kind) ? 0 : columnOf(node.id));
  const hasModifiers = nodes.some((n) => isModifier(n.data.kind));
  const cursor = new Map<number, number>();
  const ordered = [...nodes].sort((a, b) => column.get(a.id)! - column.get(b.id)!);
  for (const node of ordered) {
    const col = column.get(node.id)!;
    const fedBy = wires.filter((w) => w.to === node.id && w.fromPort === "look").map((w) => nodes.find((n) => n.id === w.from)!);
    const level = fedBy.length > 0 ? Math.max(...fedBy.map((n) => n.y)) : y;
    node.x = Math.round(x + (col - (hasModifiers ? 0 : 1)) * COLUMN);
    node.y = Math.round(Math.max(cursor.get(col) ?? y, level));
    cursor.set(col, node.y + nodeHeight(node, portsOf(node, graph, null)) + GAP);
  }
}

// ---------------------------------------------------------------- spacing

type Box = { x: number; y: number; h: number };
const MARGIN = 16;

function boxOf(node: GNode, graph: Graph): Box {
  return { x: node.x, y: node.y, h: nodeHeight(node, portsOf(node, graph, null)) };
}

function overlap(a: Box, b: Box) {
  return a.x < b.x + NODE_WIDTH + MARGIN && b.x < a.x + NODE_WIDTH + MARGIN && a.y < b.y + b.h + MARGIN && b.y < a.y + a.h + MARGIN;
}

/// Pushes nodes down until none covers another: nodes grow as they show
/// their parameters, and a show laid out before may now overlap.
export function separate(graph: Graph): Graph {
  const order = [...graph.nodes].sort((a, b) => a.y - b.y || a.x - b.x);
  const placed: Box[] = [];
  const moved = new Map<string, number>();
  for (const node of order) {
    const box = boxOf(node, graph);
    for (let again = true; again; ) {
      again = false;
      for (const other of placed) {
        if (overlap(box, other)) {
          box.y = other.y + other.h + MARGIN;
          again = true;
        }
      }
    }
    placed.push(box);
    if (box.y !== node.y) moved.set(node.id, box.y);
  }
  if (moved.size === 0) return graph;
  return { ...graph, nodes: graph.nodes.map((n) => (moved.has(n.id) ? { ...n, y: moved.get(n.id)! } : n)) };
}

/// Moves new nodes down together, as one block, until they cover none of
/// the nodes already there.
export function placeBlock(graph: Graph, block: GNode[]): GNode[] {
  const all: Graph = { ...graph, nodes: [...graph.nodes, ...block] };
  const existing = graph.nodes.map((n) => boxOf(n, all));
  let dy = 0;
  for (let again = true; again; ) {
    again = false;
    for (const node of block) {
      const box = { ...boxOf(node, all), y: node.y + dy };
      const hit = existing.find((other) => overlap(box, other));
      if (hit) {
        dy += hit.y + hit.h + MARGIN - box.y;
        again = true;
      }
    }
  }
  return dy === 0 ? block : block.map((n) => ({ ...n, y: n.y + dy }));
}
