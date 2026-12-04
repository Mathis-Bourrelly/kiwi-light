import { useRef, useState } from "react";

export type BarPosition = { x: number; y: number; z: number; rotation: number };
type Pixel = { r: number; g: number; b: number; w: number };

interface Props {
  barLayout: BarPosition[];
  pixelsPerBar: number;
  frame: Pixel[];
  selectedBar: number | null;
  onSelectBar: (index: number | null) => void;
  onMoveBar: (index: number, x: number, y: number, z: number, rotation: number) => void;
  snapping: boolean;
  /** Side of one LED square, in real screen pixels — the view's zoom. */
  pixelSize: number;
  /** Bars can be selected but not dragged. */
  locked?: boolean;
}

// Kept in step with Simulator3D: bars are 1m, so a bar at y = 1.0 sits exactly
// on top of the one below it. The tripod isn't drawn to scale here — this view
// is a pixel grid, and the stand is only a cue for "stands on its own base".
const BAR_LENGTH = 1.0;
// Same tolerance the Rust side uses to decide two bars share a floor position
// and therefore form one column (lighting-core: STACK_EPSILON).
const STACK_EPSILON = 0.01;
const SNAP_RANGE = 0.18;
const FREE_GRID = 0.05;

// A schematic pixel grid: one square cell per LED, drawn at the zoom level
// rather than squeezed to fit, so cells stay readable however tall the rig
// gets — the view scrolls instead of shrinking.
const BASE_GAP = 10;
const TOP_MARGIN = 26;
const FLOOR_STRIP = 26;
// Horizontal placement stays proportional to real x but on its own scale:
// tying it to the pixel pitch would make a 10-bar rig thousands of pixels
// wide, since one bar is 60 rows tall but only 0.5m from its neighbour.
const X_PX_PER_METER = 150;
const SIDE_MARGIN = 54;
// Comfortable grab area for dragging, independent of how wide a bar draws.
const HIT_WIDTH = 34;

function pixelToCss(p: Pixel): string {
  const clamp = (v: number) => Math.min(255, v);
  return `rgb(${clamp(p.r + p.w)}, ${clamp(p.g + p.w)}, ${clamp(p.b + p.w)})`;
}

function stackKey(bar: BarPosition): string {
  return `${Math.round(bar.x / STACK_EPSILON)}:${Math.round(bar.z / STACK_EPSILON)}`;
}

/** Groups bars into columns exactly the way `Rig::logical_grid` does, so what
 * this view draws is how the effects engine will actually read the rig. */
export function computeColumns(layout: BarPosition[]): number[][] {
  const groups = new Map<string, number[]>();
  layout.forEach((bar, index) => {
    const key = stackKey(bar);
    const existing = groups.get(key);
    if (existing) existing.push(index);
    else groups.set(key, [index]);
  });
  return [...groups.values()]
    .map((indices) => [...indices].sort((a, b) => layout[a].y - layout[b].y))
    .sort((a, b) => layout[a[0]].x - layout[b[0]].x || layout[a[0]].z - layout[b[0]].z);
}

export default function Rig2D({
  barLayout,
  pixelsPerBar,
  frame,
  selectedBar,
  onSelectBar,
  onMoveBar,
  locked = false,
  snapping,
  pixelSize,
}: Props) {
  const svgRef = useRef<SVGSVGElement>(null);
  // While a bar is being dragged its position lives here only — committing on
  // every pointermove would round-trip through Tauri on each frame.
  const [draft, setDraft] = useState<{ index: number; x: number; y: number; z: number } | null>(null);
  const dragOffset = useRef({ x: 0, y: 0 });

  const layout = barLayout.map((bar, index) =>
    draft && draft.index === index ? { ...bar, x: draft.x, y: draft.y, z: draft.z } : bar,
  );
  const columns = computeColumns(layout);

  // How many pixel-rows up from the stand a bar's base sits: a bar stacked one
  // bar-length up starts exactly where the one below it ended.
  const rowOffset = (bar: BarPosition) => (bar.y / BAR_LENGTH) * pixelsPerBar;
  const maxRows = Math.max(...layout.map((bar) => rowOffset(bar) + pixelsPerBar));

  const canvasHeight = TOP_MARGIN + maxRows * pixelSize + BASE_GAP + FLOOR_STRIP;
  const floorY = canvasHeight - FLOOR_STRIP;
  const standTop = floorY - BASE_GAP;

  const xs = layout.map((b) => b.x);
  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  const canvasWidth = (maxX - minX) * X_PX_PER_METER + SIDE_MARGIN * 2;

  const toScreenX = (meters: number) => SIDE_MARGIN + (meters - minX) * X_PX_PER_METER;
  const toWorldX = (px: number) => (px - SIDE_MARGIN) / X_PX_PER_METER + minX;
  /** Screen y of a bar's base, from its height in pixel-rows. */
  const barBaseY = (bar: BarPosition) => standTop - rowOffset(bar) * pixelSize;
  /** Inverse, in meters, so a drag can be turned back into a stack height. */
  const toWorldY = (px: number) => (((standTop - px) / pixelSize) * BAR_LENGTH) / pixelsPerBar;

  function pointerToWorld(event: React.PointerEvent): { x: number; y: number } {
    // The SVG is drawn at its natural size (the stage scrolls rather than
    // scaling it), so client coordinates map straight onto viewBox units.
    const rect = svgRef.current!.getBoundingClientRect();
    return { x: toWorldX(event.clientX - rect.left), y: toWorldY(event.clientY - rect.top) };
  }

  /** Pulls a dragged bar onto the floor or onto the top of a nearby column. */
  function applySnap(index: number, x: number, y: number): { x: number; y: number; z: number } {
    if (!snapping) {
      return {
        x: Math.round(x / FREE_GRID) * FREE_GRID,
        y: Math.max(0, Math.round(y / FREE_GRID) * FREE_GRID),
        z: barLayout[index].z,
      };
    }

    // Look for a free slot on top of a nearby column. Only an actual stack
    // position counts: adopting a neighbour's x while staying on the floor
    // would drop this bar straight through the one already standing there.
    let best: { x: number; y: number; z: number; distance: number } | null = null;
    for (let other = 0; other < barLayout.length; other++) {
      if (other === index) continue;
      const column = barLayout[other];
      if (Math.abs(column.x - x) > SNAP_RANGE) continue;

      const top = barLayout
        .filter((bar, i) => i !== index && Math.abs(bar.x - column.x) < STACK_EPSILON)
        .reduce((highest, bar) => Math.max(highest, bar.y + BAR_LENGTH), 0);
      const distance = Math.abs(top - y);
      if (distance <= SNAP_RANGE && (!best || distance < best.distance)) {
        best = { x: column.x, y: top, z: column.z, distance };
      }
    }
    if (best) return { x: best.x, y: best.y, z: best.z };

    // Otherwise it's a free-standing bar: snap to the grid, and to the floor
    // if it's close enough.
    const snappedX = Math.round(x / FREE_GRID) * FREE_GRID;
    const snappedY = y < SNAP_RANGE ? 0 : Math.round(y / FREE_GRID) * FREE_GRID;
    return { x: snappedX, y: Math.max(0, snappedY), z: barLayout[index].z };
  }

  function onBarPointerDown(event: React.PointerEvent, index: number) {
    event.preventDefault();
    onSelectBar(index);
    if (locked) return;
    const world = pointerToWorld(event);
    dragOffset.current = { x: world.x - barLayout[index].x, y: world.y - barLayout[index].y };
    setDraft({ index, x: barLayout[index].x, y: barLayout[index].y, z: barLayout[index].z });
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }

  function onPointerMove(event: React.PointerEvent) {
    if (!draft) return;
    const world = pointerToWorld(event);
    const snapped = applySnap(draft.index, world.x - dragOffset.current.x, world.y - dragOffset.current.y);
    setDraft({ index: draft.index, ...snapped });
  }

  function onPointerUp() {
    if (!draft) return;
    const bar = barLayout[draft.index];
    const moved =
      Math.abs(bar.x - draft.x) > 1e-6 || Math.abs(bar.y - draft.y) > 1e-6 || Math.abs(bar.z - draft.z) > 1e-6;
    if (moved) onMoveBar(draft.index, draft.x, draft.y, draft.z, bar.rotation);
    setDraft(null);
  }

  const labelSize = 15;

  return (
    <div className="rig2d-scroll">
    <svg
      ref={svgRef}
      className="rig2d"
      width={canvasWidth}
      height={canvasHeight}
      viewBox={`0 0 ${canvasWidth} ${canvasHeight}`}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerLeave={onPointerUp}
      onPointerDown={(e) => {
        if (e.target === svgRef.current) onSelectBar(null);
      }}
    >
      <line x1={0} x2={canvasWidth} y1={floorY} y2={floorY} className="rig2d-floor" />

      {columns.map((indices, columnIndex) => {
        const first = layout[indices[0]];
        const top = Math.min(...indices.map((i) => barBaseY(layout[i]) - pixelsPerBar * pixelSize));
        return (
          <text
            key={`col${columnIndex}`}
            x={toScreenX(first.x)}
            y={top - 7}
            className="rig2d-column-label"
            fontSize={labelSize}
            textAnchor="middle"
          >
            col {columnIndex + 1}
            {indices.length > 1 ? ` · ${indices.length} bars` : ""}
          </text>
        );
      })}

      {layout.map((bar, index) => {
        const x = toScreenX(bar.x);
        const left = x - pixelSize / 2;
        const baseY = barBaseY(bar);
        const topY = baseY - pixelsPerBar * pixelSize;
        const isSelected = index === selectedBar;
        const isDragging = draft?.index === index;
        const base = index * pixelsPerBar;

        return (
          <g
            key={index}
            className={`rig2d-bar${isSelected ? " selected" : ""}${isDragging ? " dragging" : ""}`}
            onPointerDown={(e) => onBarPointerDown(e, index)}
          >
            {/* Grab area, at least as wide as the bar itself. */}
            <rect
              x={x - Math.max(HIT_WIDTH, pixelSize) / 2}
              y={topY}
              width={Math.max(HIT_WIDTH, pixelSize)}
              height={baseY - topY}
              fill="transparent"
            />

            <rect
              x={left - 1.5}
              y={topY - 1.5}
              width={pixelSize + 3}
              height={pixelsPerBar * pixelSize + 3}
              className="rig2d-housing"
            />

            {/* One square cell per LED. Pixel 0 is the bar's base, so rows are
                drawn bottom-up; the 1-unit inset keeps neighbouring cells from
                merging into a continuous smear. */}
            {Array.from({ length: pixelsPerBar }, (_, local) => {
              const pixel = frame[base + local];
              return (
                <rect
                  key={local}
                  x={left}
                  y={baseY - (local + 1) * pixelSize}
                  width={pixelSize}
                  height={Math.max(pixelSize - 1, 1)}
                  fill={pixel ? pixelToCss(pixel) : "#000000"}
                />
              );
            })}

            <text x={x} y={floorY + labelSize} className="rig2d-bar-label" fontSize={labelSize} textAnchor="middle">
              {index + 1}
            </text>
          </g>
        );
      })}
    </svg>
    </div>
  );
}
