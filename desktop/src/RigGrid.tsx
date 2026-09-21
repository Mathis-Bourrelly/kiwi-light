import { computeColumns, type BarPosition } from "./Rig2D";

type Pixel = { r: number; g: number; b: number; w: number };

interface Props {
  barLayout: BarPosition[];
  pixelsPerBar: number;
  frame: Pixel[];
  selectedBar: number | null;
  onSelectBar: (index: number | null) => void;
  /** Side of one cell, in screen pixels. */
  pixelSize: number;
}

const TOP_MARGIN = 16;
const SIDE_MARGIN = 16;
const LABEL_STRIP = 22;

function pixelToCss(p: Pixel): string {
  const clamp = (v: number) => Math.min(255, v);
  return `rgb(${clamp(p.r + p.w)}, ${clamp(p.g + p.w)}, ${clamp(p.b + p.w)})`;
}

/// The whole rig as one tight matrix: a vertical strip per logical column,
/// strips packed side by side, each running from its column's base at the
/// bottom to its tip at the top. Bars stacked into one fixture are contiguous
/// with no seam, which is what makes this the view for checking an effect
/// treats a 2m fixture as one continuous run rather than two.
export default function RigGrid({ barLayout, pixelsPerBar, frame, selectedBar, onSelectBar, pixelSize }: Props) {
  const columns = computeColumns(barLayout);
  const cell = pixelSize;
  const tallestColumn = Math.max(...columns.map((indices) => indices.length), 1) * pixelsPerBar;

  const width = SIDE_MARGIN * 2 + columns.length * cell;
  const height = TOP_MARGIN + tallestColumn * cell + LABEL_STRIP;
  const baseY = TOP_MARGIN + tallestColumn * cell;
  const labelSize = Math.min(Math.max(cell * 0.9, 9), 13);

  return (
    <div className="riggrid-scroll">
      <svg className="riggrid" width={width} height={height} viewBox={`0 0 ${width} ${height}`}>
        {columns.map((indices, columnIndex) => {
          const x = SIDE_MARGIN + columnIndex * cell;

          return (
            <g key={columnIndex}>
              {indices.map((barIndex, positionInColumn) => {
                const base = barIndex * pixelsPerBar;
                // Bars stack upward without a gap: the one above starts exactly
                // where the one below ended.
                const barBottom = baseY - positionInColumn * pixelsPerBar * cell;
                const isSelected = barIndex === selectedBar;

                return (
                  <g
                    key={barIndex}
                    className={isSelected ? "riggrid-bar selected" : "riggrid-bar"}
                    onPointerDown={() => onSelectBar(barIndex)}
                  >
                    {/* Pixel 0 is the bar's base, so cells are drawn bottom-up. */}
                    {Array.from({ length: pixelsPerBar }, (_, local) => {
                      const pixel = frame[base + local];
                      return (
                        <rect
                          key={local}
                          x={x}
                          y={barBottom - (local + 1) * cell}
                          width={Math.max(cell - 1, 1)}
                          height={Math.max(cell - 1, 1)}
                          fill={pixel ? pixelToCss(pixel) : "#000000"}
                        />
                      );
                    })}

                    {isSelected && (
                      <rect
                        x={x - 1}
                        y={barBottom - pixelsPerBar * cell - 1}
                        width={cell + 1}
                        height={pixelsPerBar * cell + 1}
                        className="riggrid-bar-outline"
                      />
                    )}
                  </g>
                );
              })}

              <text
                x={x + cell / 2}
                y={baseY + LABEL_STRIP - 6}
                className="riggrid-label"
                fontSize={labelSize}
                textAnchor="middle"
              >
                {columnIndex + 1}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}
