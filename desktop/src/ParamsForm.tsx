import { ENUM_PARAMS, rangeFor } from "./effectDefaults";

type ColorValue = { r: number; g: number; b: number; w: number };

interface Props {
  params: Record<string, unknown>;
  onChange: (params: Record<string, unknown>) => void;
}

function isColor(value: unknown): value is ColorValue {
  return (
    typeof value === "object" &&
    value !== null &&
    "r" in value &&
    "g" in value &&
    "b" in value &&
    "w" in value
  );
}

function toHex({ r, g, b }: ColorValue): string {
  const byte = (n: number) => n.toString(16).padStart(2, "0");
  return `#${byte(r)}${byte(g)}${byte(b)}`;
}

function fromHex(hex: string, w: number): ColorValue {
  return {
    r: parseInt(hex.slice(1, 3), 16) || 0,
    g: parseInt(hex.slice(3, 5), 16) || 0,
    b: parseInt(hex.slice(5, 7), 16) || 0,
    w,
  };
}

// A code-free form generated from the *shape* of a params object: color
// swatches for {r,g,b,w} values, sliders for numbers, selects for known
// string enums (e.g. "direction"), plain text otherwise. Works across all
// effect types without a hand-built form per effect.
export default function ParamsForm({ params, onChange }: Props) {
  function update(key: string, value: unknown) {
    onChange({ ...params, [key]: value });
  }

  const keys = Object.keys(params);
  if (keys.length === 0) {
    return <p className="hint">This effect has no parameters.</p>;
  }

  return (
    <div className="params-form">
      {keys.map((key) => {
        const value = params[key];
        return (
          <div key={key} className="params-field">
            <label>{key}</label>
            {isColor(value) ? (
              <div className="color-field">
                <input type="color" value={toHex(value)} onChange={(e) => update(key, fromHex(e.currentTarget.value, value.w))} />
                <input
                  type="range"
                  min={0}
                  max={255}
                  value={value.w}
                  onChange={(e) => update(key, { ...value, w: Number(e.currentTarget.value) })}
                  title="White channel"
                />
                <span className="params-value">W {value.w}</span>
              </div>
            ) : typeof value === "number" ? (
              (() => {
                const { min, max, step } = rangeFor(key);
                return (
                  <div className="number-field">
                    <input type="range" min={min} max={max} step={step} value={value} onChange={(e) => update(key, Number(e.currentTarget.value))} />
                    <input type="number" step={step} value={value} onChange={(e) => update(key, Number(e.currentTarget.value))} />
                  </div>
                );
              })()
            ) : typeof value === "string" && ENUM_PARAMS[key] ? (
              <select value={value} onChange={(e) => update(key, e.currentTarget.value)}>
                {ENUM_PARAMS[key].map((option) => (
                  <option key={option} value={option}>
                    {option}
                  </option>
                ))}
              </select>
            ) : typeof value === "string" ? (
              <input value={value} onChange={(e) => update(key, e.currentTarget.value)} />
            ) : (
              <span className="hint">unsupported value type</span>
            )}
          </div>
        );
      })}
    </div>
  );
}
