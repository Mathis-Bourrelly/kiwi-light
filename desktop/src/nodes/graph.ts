// The node graph behind a show built in the Nodes window, and how it turns
// into the plain sequence the engine plays.
//
// Two kinds of wire run through one graph:
//  - look wires carry a picture: effects feed Mix and Beat nodes, which feed
//    steps. They compile to nested `layers` and `beat` effects.
//  - flow wires carry time: Start → step → step → … A wire back to an earlier
//    step is a loop; a Go-to-cue node ends the show on a cue.
//
// The engine never sees the graph. It is stored beside the compiled steps so
// the editor can reopen it, and recompiled on every change.

export type Blend = "add" | "lighten" | "over" | "multiply";
export type PortType = "look" | "flow";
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
};
export type Sequence = { name: string; steps: Step[]; ending: Ending; graph?: Graph | null };

export type NodeData =
  | { kind: "effect"; name: string; effect: string; params: Record<string, unknown> }
  | { kind: "mix"; blend: Blend; opacity: number }
  | { kind: "beat"; every: number; decay: number; floor: number }
  | { kind: "start" }
  | { kind: "step"; name: string; hold: number | null; unit: "seconds" | "beats"; transition: Transition }
  | { kind: "cue"; cue: string };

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

export interface Graph {
  version: 1;
  nodes: GNode[];
  wires: Wire[];
  view: View;
}

export interface PortDef {
  id: string;
  type: PortType;
  label: string;
  /// An input that takes several wires: many steps can lead into one.
  multi?: boolean;
}

export interface Problem {
  node?: string;
  message: string;
}

export interface Compiled {
  steps: Step[];
  ending: Ending;
  /// Which node each compiled step came from, to light the playing one.
  stepNodes: string[];
  problems: Problem[];
}

export const BLACK = { r: 0, g: 0, b: 0, w: 0 };
const DARK: EffectSpec = { effect: "solid", params: { color: BLACK, intensity: 0 } };
/// The engine's limits: deeper or wider stacks are cut short there.
const MAX_LAYERS = 8;
const MAX_DEPTH = 6;

// --------------------------------------------------------------- layout

export const NODE_WIDTH = 184;
export const HEADER = 28;
export const PORT_ROW = 22;
export const THUMB = 44;

const PORTS: Record<NodeKind, { inputs: PortDef[]; outputs: PortDef[] }> = {
  effect: { inputs: [], outputs: [{ id: "look", type: "look", label: "Look" }] },
  mix: {
    inputs: [
      { id: "base", type: "look", label: "Under" },
      { id: "top", type: "look", label: "Over" },
    ],
    outputs: [{ id: "look", type: "look", label: "Look" }],
  },
  beat: {
    inputs: [{ id: "look", type: "look", label: "Look" }],
    outputs: [{ id: "look", type: "look", label: "On beat" }],
  },
  start: { inputs: [], outputs: [{ id: "next", type: "flow", label: "Go" }] },
  step: {
    inputs: [
      { id: "prev", type: "flow", label: "From", multi: true },
      { id: "look", type: "look", label: "Look" },
    ],
    outputs: [{ id: "next", type: "flow", label: "Then" }],
  },
  cue: { inputs: [{ id: "prev", type: "flow", label: "From", multi: true }], outputs: [] },
};

export function portsOf(kind: NodeKind) {
  return PORTS[kind];
}

export function hasThumb(kind: NodeKind) {
  return kind === "effect" || kind === "mix" || kind === "beat" || kind === "step";
}

function rows(kind: NodeKind) {
  const { inputs, outputs } = PORTS[kind];
  return Math.max(inputs.length, outputs.length, 1);
}

export function nodeHeight(kind: NodeKind) {
  return HEADER + 6 + rows(kind) * PORT_ROW + (hasThumb(kind) ? THUMB + 10 : 6) + (kind === "step" ? 20 : 0);
}

/// Where a port sits, relative to its node's top-left corner.
export function portOffset(kind: NodeKind, side: "in" | "out", portId: string) {
  const list = side === "in" ? PORTS[kind].inputs : PORTS[kind].outputs;
  const row = Math.max(0, list.findIndex((p) => p.id === portId));
  return { x: side === "in" ? 0 : NODE_WIDTH, y: HEADER + 6 + row * PORT_ROW + PORT_ROW / 2 };
}

export function portPoint(node: GNode, side: "in" | "out", portId: string) {
  const offset = portOffset(node.data.kind, side, portId);
  return { x: node.x + offset.x, y: node.y + offset.y };
}

export function portDef(kind: NodeKind, side: "in" | "out", portId: string) {
  return (side === "in" ? PORTS[kind].inputs : PORTS[kind].outputs).find((p) => p.id === portId);
}

// ------------------------------------------------------------ building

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
    case "start":
      return { kind };
    case "step":
      return { kind, name: "", hold: 8, unit: "beats", transition: { type: "cut" } };
    case "cue":
      return { kind, cue: "" };
    case "effect":
      return { kind, name: "Solid", effect: "solid", params: {} };
  }
}

export function emptyGraph(): Graph {
  return { version: 1, nodes: [makeNode({ kind: "start" }, 40, 220)], wires: [], view: { x: 60, y: 40, zoom: 1 } };
}

/// Lays an existing chain show out as nodes, so every show opens here.
export function graphFromSequence(sequence: Sequence): Graph {
  const start = makeNode({ kind: "start" }, 40, 260);
  const nodes: GNode[] = [start];
  const wires: Wire[] = [];
  let previous: { id: string; port: string } = { id: start.id, port: "next" };
  const stepIds: string[] = [];

  sequence.steps.forEach((step, index) => {
    const x = 300 + index * 250;
    const look = makeNode(
      { kind: "effect", name: step.name || step.effect.effect, effect: step.effect.effect, params: step.effect.params ?? {} },
      x - 20,
      40,
    );
    const beats = step.hold_beats ?? null;
    const node = makeNode(
      {
        kind: "step",
        name: step.name,
        hold: beats ?? step.hold_seconds,
        unit: beats !== null ? "beats" : "seconds",
        transition: step.transition,
      },
      x,
      260,
    );
    nodes.push(look, node);
    wires.push({ id: newId(), from: look.id, fromPort: "look", to: node.id, toPort: "look" });
    wires.push({ id: newId(), from: previous.id, fromPort: previous.port, to: node.id, toPort: "prev" });
    previous = { id: node.id, port: "next" };
    stepIds.push(node.id);
  });

  const last = stepIds[stepIds.length - 1];
  const ending = sequence.ending;
  if (last && ending.type === "loop") {
    wires.push({ id: newId(), from: last, fromPort: "next", to: stepIds[0], toPort: "prev" });
  } else if (last && ending.type === "loop_from") {
    const target = stepIds[Math.min(ending.step, stepIds.length - 1)];
    wires.push({ id: newId(), from: last, fromPort: "next", to: target, toPort: "prev" });
  } else if (last && ending.type === "go_to_cue") {
    const cue = makeNode({ kind: "cue", cue: ending.name }, 300 + stepIds.length * 250, 260);
    nodes.push(cue);
    wires.push({ id: newId(), from: last, fromPort: "next", to: cue.id, toPort: "prev" });
  }

  return { version: 1, nodes, wires, view: { x: 40, y: 40, zoom: 0.9 } };
}

// ---------------------------------------------------------- connecting

export function inputOf(graph: Graph, nodeId: string, port: string): GNode | undefined {
  const wire = graph.wires.find((w) => w.to === nodeId && w.toPort === port);
  return wire ? graph.nodes.find((n) => n.id === wire.from) : undefined;
}

function outputOf(graph: Graph, nodeId: string, port: string): GNode | undefined {
  const wire = graph.wires.find((w) => w.from === nodeId && w.fromPort === port);
  return wire ? graph.nodes.find((n) => n.id === wire.to) : undefined;
}

/// Everything feeding a node's picture, however far back.
function upstream(graph: Graph, nodeId: string, seen = new Set<string>()): Set<string> {
  for (const wire of graph.wires) {
    if (wire.to !== nodeId || seen.has(wire.from)) continue;
    const from = graph.nodes.find((n) => n.id === wire.from);
    if (!from || portDef(from.data.kind, "out", wire.fromPort)?.type !== "look") continue;
    seen.add(wire.from);
    upstream(graph, wire.from, seen);
  }
  return seen;
}

/// Plugs an output into an input, or explains why not. A single input, or a
/// flow output, keeps only the newest wire.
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
  const out = portDef(source.data.kind, "out", fromPort);
  const input = portDef(target.data.kind, "in", toPort);
  if (!out || !input) return { error: "" };
  if (out.type !== input.type) {
    return { error: out.type === "look" ? "A look goes into a Look input" : "Time wires go from step to step" };
  }
  if (out.type === "look" && (from === to || upstream(graph, from).has(to))) {
    return { error: "That would feed a look into itself" };
  }
  const wires = graph.wires.filter(
    (w) =>
      !(w.to === to && w.toPort === toPort && !input.multi) &&
      !(out.type === "flow" && w.from === from && w.fromPort === fromPort) &&
      !(w.from === from && w.fromPort === fromPort && w.to === to && w.toPort === toPort),
  );
  wires.push({ id: newId(), from, fromPort, to, toPort });
  return { graph: { ...graph, wires } };
}

export function removeNode(graph: Graph, id: string): Graph {
  return {
    ...graph,
    nodes: graph.nodes.filter((n) => n.id !== id),
    wires: graph.wires.filter((w) => w.from !== id && w.to !== id),
  };
}

// ----------------------------------------------------------- compiling

export function displayName(node: GNode): string {
  const data = node.data;
  switch (data.kind) {
    case "effect":
      return data.name || data.effect;
    case "mix":
      return "Mix";
    case "beat":
      return "Beat";
    case "start":
      return "Start";
    case "step":
      return data.name || "Step";
    case "cue":
      return data.cue ? `Cue ${data.cue}` : "Go to cue";
  }
}

type Layer = EffectSpec & { blend: Blend; opacity: number };

/// The picture a look node puts out, as an effect the engine can build.
export function lookSpec(graph: Graph, nodeId: string, problems: Problem[] = [], depth = 0, seen = new Set<string>()): EffectSpec {
  const node = graph.nodes.find((n) => n.id === nodeId);
  if (!node || seen.has(nodeId)) return DARK;
  const inner = new Set(seen).add(nodeId);
  const data = node.data;

  if (depth > MAX_DEPTH) {
    problems.push({ node: nodeId, message: "Nested too deep: the engine stops following it here" });
    return DARK;
  }

  switch (data.kind) {
    case "effect":
      return { effect: data.effect, params: data.params };
    case "beat": {
      const source = inputOf(graph, nodeId, "look");
      if (!source) problems.push({ node: nodeId, message: "Beat has nothing plugged into its Look input" });
      const look = source ? lookSpec(graph, source.id, problems, depth + 1, inner) : DARK;
      return { effect: "beat", params: { every: data.every, decay: data.decay, floor: data.floor, look } };
    }
    case "mix": {
      const layers = stack(graph, nodeId, problems, depth, inner);
      if (layers.length > MAX_LAYERS) {
        problems.push({ node: nodeId, message: `${layers.length} looks in one mix: only the first ${MAX_LAYERS} play` });
      }
      return { effect: "layers", params: { background: BLACK, layers } };
    }
    default:
      return DARK;
  }
}

/// A chain of mixes flattens into one stack, bottom first: one level of
/// nesting in the engine instead of one per mix.
function stack(graph: Graph, mixId: string, problems: Problem[], depth: number, seen: Set<string>): Layer[] {
  const mix = graph.nodes.find((n) => n.id === mixId);
  if (!mix || mix.data.kind !== "mix") return [];
  const base = inputOf(graph, mixId, "base");
  const top = inputOf(graph, mixId, "top");
  const layers: Layer[] = [];

  if (base && base.data.kind === "mix" && !seen.has(base.id)) {
    layers.push(...stack(graph, base.id, problems, depth, new Set(seen).add(base.id)));
  } else if (base) {
    layers.push({ ...lookSpec(graph, base.id, problems, depth + 1, seen), blend: "add", opacity: 1 });
  }
  if (top) {
    layers.push({ ...lookSpec(graph, top.id, problems, depth + 1, seen), blend: mix.data.blend, opacity: mix.data.opacity });
  }
  if (!base && !top) problems.push({ node: mixId, message: "Mix has nothing plugged in" });
  return layers;
}

/// Follows the time wires from Start and builds the steps the engine plays.
export function compile(graph: Graph): Compiled {
  const problems: Problem[] = [];
  const start = graph.nodes.find((n) => n.data.kind === "start");
  const order: string[] = [];
  let ending: Ending = { type: "hold_last" };

  if (!start) {
    problems.push({ message: "No Start node: add one and wire it to the first step" });
  } else {
    let current = outputOf(graph, start.id, "next");
    while (current) {
      if (current.data.kind === "cue") {
        if (current.data.cue) ending = { type: "go_to_cue", name: current.data.cue };
        else problems.push({ node: current.id, message: "Pick the cue it goes to" });
        break;
      }
      if (current.data.kind !== "step") break;
      const seenAt = order.indexOf(current.id);
      if (seenAt >= 0) {
        ending = seenAt === 0 ? { type: "loop" } : { type: "loop_from", step: seenAt };
        break;
      }
      order.push(current.id);
      current = outputOf(graph, current.id, "next");
    }
  }

  const steps: Step[] = order.map((id, index) => {
    const node = graph.nodes.find((n) => n.id === id)!;
    const data = node.data as Extract<NodeData, { kind: "step" }>;
    const look = inputOf(graph, id, "look");
    if (!look) problems.push({ node: id, message: `Step ${index + 1} has no look plugged in` });
    const effect = look ? lookSpec(graph, look.id, problems) : DARK;
    const beats = data.unit === "beats";
    return {
      name: data.name || (look ? displayName(look) : `Step ${index + 1}`),
      effect,
      transition: data.transition,
      hold_seconds: beats ? null : data.hold,
      hold_beats: beats ? data.hold : null,
    };
  });

  for (const node of graph.nodes) {
    if (node.data.kind === "step" && !order.includes(node.id)) {
      problems.push({ node: node.id, message: `"${displayName(node)}" is not reached from Start, so it never plays` });
    }
  }
  if (start && order.length === 0) problems.push({ node: start.id, message: "Wire Start into a step" });

  return { steps, ending, stepNodes: order, problems };
}
