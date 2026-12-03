import {
  DEFAULT_PARAMS,
  ENUM_LABELS,
  ENUM_PARAMS,
  QUICK_COLORS,
  defaultParamsFor,
  effectLabel,
  effectsByCategory,
  followsTempo,
  isHiddenParam,
  paramMetaFor,
  tempoMove,
} from "./effectDefaults";
import EffectThumbnail from "./EffectThumbnail";

type ColorValue = { r: number; g: number; b: number; w: number };

interface Props {
  effect: string;
  params: Record<string, unknown>;
  onChange: (params: Record<string, unknown>) => void;
  /// In the Nodes window: a shape's background is a Mix's job there, and a
  /// painted shape's own colours no longer show.
  nodes?: { painted: boolean };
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


const SYNC_CHOICES = [0, 0.5, 1, 2, 4, 8];

function syncLabel(beats: number) {
  if (beats === 0) return "Free";
  if (beats === 0.5) return "½ beat";
  if (beats === 1) return "1 beat";
  if (beats === 4) return "1 bar";
  if (beats === 8) return "2 bars";
  return `${beats} beats`;
}

/// Holds a moving effect to the music: each move takes so many beats.
function TempoField({ effect, sync, onChange }: { effect: string; sync: number; onChange: (beats: number) => void }) {
  const choices = SYNC_CHOICES.includes(sync) ? SYNC_CHOICES : [...SYNC_CHOICES, sync].sort((a, b) => a - b);
  return (
    <div className="params-field tempo-field">
      <div className="params-label-block">
        <label>On the beat</label>
        <p className="params-description">
          {sync > 0
            ? `${tempoMove(effect)} every ${syncLabel(sync).toLowerCase()}, landing on the beat. The tempo sets its speed.`
            : "Free: it runs at its own speed. Pick a length to lock it to the tempo."}
        </p>
      </div>
      <div className="params-control">
        <div className="tempo-chips">
          {choices.map((beats) => (
            <button key={beats} type="button" className={beats === sync ? "tempo-chip on" : "tempo-chip"} onClick={() => onChange(beats)}>
              {syncLabel(beats)}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

type LayerSpec = { effect: string; params: Record<string, unknown>; blend: string; opacity: number };

function isLayerStack(key: string, value: unknown): value is LayerSpec[] {
  return key === "layers" && Array.isArray(value);
}

function newLayer(effect: string): LayerSpec {
  return { effect, params: defaultParamsFor(effect), blend: "add", opacity: 1 };
}

// Effects offered as a layer. A stack inside a stack is something the engine
// will play — up to a depth — but editing one here would be a hall of mirrors,
// so it is not offered.
const LAYERABLE = effectsByCategory(Object.keys(DEFAULT_PARAMS).filter((name) => name !== "layers"));

/// The layer stack editor: effects playing at once, bottom of the list first.
function LayerStack({ value, onChange }: { value: LayerSpec[]; onChange: (next: LayerSpec[]) => void }) {
  function patch(index: number, changes: Partial<LayerSpec>) {
    onChange(value.map((layer, i) => (i === index ? { ...layer, ...changes } : layer)));
  }

  function move(index: number, direction: -1 | 1) {
    const target = index + direction;
    if (target < 0 || target >= value.length) return;
    const next = [...value];
    [next[index], next[target]] = [next[target], next[index]];
    onChange(next);
  }

  return (
    <div className="layer-stack">
      {value.length === 0 && <p className="hint">No layers yet — add one and it plays on its own.</p>}

      {value.map((layer, index) => (
        <div key={index} className="layer-row">
          <div className="layer-head">
            <span className="layer-number">{index + 1}</span>
            <EffectThumbnail effect={layer.effect} params={layer.params} />
            <select
              value={layer.effect}
              onChange={(e) => patch(index, { effect: e.currentTarget.value, params: defaultParamsFor(e.currentTarget.value) })}
            >
              {LAYERABLE.map(({ category, effects }) => (
                <optgroup key={category} label={category}>
                  {effects.map((name) => (
                    <option key={name} value={name}>
                      {effectLabel(name)}
                    </option>
                  ))}
                </optgroup>
              ))}
            </select>
            <select value={layer.blend} onChange={(e) => patch(index, { blend: e.currentTarget.value })} title="How this layer mixes in">
              {ENUM_PARAMS.blend.map((option) => (
                <option key={option} value={option}>
                  {ENUM_LABELS[option] ?? option}
                </option>
              ))}
            </select>
            <div className="cue-row-buttons">
              <button type="button" onClick={() => move(index, 1)} disabled={index === value.length - 1} title="Bring forward">
                ↑
              </button>
              <button type="button" onClick={() => move(index, -1)} disabled={index === 0} title="Send back">
                ↓
              </button>
              <button
                type="button"
                onClick={() => onChange([...value.slice(0, index + 1), structuredClone(layer), ...value.slice(index + 1)])}
                title="Duplicate this layer"
              >
                Duplicate
              </button>
              <button type="button" onClick={() => onChange(value.filter((_, i) => i !== index))}>
                Delete
              </button>
            </div>
          </div>

          <div className="layer-opacity">
            <label>Opacity</label>
            <input
              type="range"
              min={0}
              max={1}
              step={0.01}
              value={layer.opacity}
              onChange={(e) => patch(index, { opacity: Number(e.currentTarget.value) })}
            />
            <span className="params-value">{Math.round(layer.opacity * 100)}%</span>
          </div>

          <details>
            <summary>{effectLabel(layer.effect)} settings</summary>
            <ParamsForm effect={layer.effect} params={layer.params} onChange={(params) => patch(index, { params })} />
          </details>
        </div>
      ))}

      <button type="button" onClick={() => onChange([...value, newLayer("sparkle")])}>
        Add layer
      </button>
    </div>
  );
}

// A code-free form generated from the *shape* of a params object, enriched
// with metadata from effectDefaults.ts (labels, help text, units, ranges) so
// each field explains what it does instead of showing a bare JSON key and a
// generic slider.
export default function ParamsForm({ effect, params, onChange, nodes }: Props) {
  function update(key: string, value: unknown) {
    onChange({ ...params, [key]: value });
  }

  function resetField(key: string) {
    const defaults = DEFAULT_PARAMS[effect];
    if (defaults && key in defaults) {
      update(key, structuredClone(defaults[key]));
    }
  }

  const sync = typeof params.sync === "number" ? params.sync : 0;
  const tempo = followsTempo(effect);
  // Held to the tempo, the effect's own speed no longer counts.
  // Settings added to an effect since a look was saved show at their default.
  const defaults = DEFAULT_PARAMS[effect] ?? {};
  const keys = [...Object.keys(params), ...Object.keys(defaults).filter((key) => !(key in params))].filter(
    (key) => key !== "sync" && !isHiddenParam(effect, key, params, nodes),
  );
  if (keys.length === 0 && !tempo) {
    return <p className="hint">This effect has no parameters.</p>;
  }

  function setSync(beats: number) {
    const next = { ...params };
    if (beats > 0) next.sync = beats;
    else delete next.sync;
    onChange(next);
  }

  return (
    <div className="params-form">
      {tempo && <TempoField effect={effect} sync={sync} onChange={setSync} />}
      {keys.map((key) => {
        const value = key in params ? params[key] : defaults[key];
        const meta = paramMetaFor(key);
        return (
          <div key={key} className={isLayerStack(key, value) ? "params-field layers-field" : "params-field"}>
            <div className="params-label-block">
              <label>
                {meta.label}
                {meta.unit && <span className="params-unit"> ({meta.unit})</span>}
              </label>
              {meta.description && <p className="params-description">{meta.description}</p>}
            </div>

            <div className="params-control">
              {isLayerStack(key, value) ? (
                <LayerStack value={value} onChange={(next) => update(key, next)} />
              ) : isColor(value) ? (
                <div className="color-field">
                  <input type="color" value={toHex(value)} onChange={(e) => update(key, fromHex(e.currentTarget.value, value.w))} />
                  <div className="color-swatches">
                    {QUICK_COLORS.map((c) => (
                      <button
                        key={c.name}
                        type="button"
                        className="color-swatch"
                        title={c.name}
                        style={{ backgroundColor: `rgb(${c.r}, ${c.g}, ${c.b})` }}
                        onClick={() => update(key, { r: c.r, g: c.g, b: c.b, w: value.w })}
                      />
                    ))}
                  </div>
                  <div className="number-field">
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
                </div>
              ) : typeof value === "number" ? (
                <div className="number-field">
                  <input
                    type="range"
                    min={meta.min}
                    max={meta.max}
                    step={meta.step}
                    value={value}
                    onChange={(e) => update(key, Number(e.currentTarget.value))}
                  />
                  <input type="number" step={meta.step} value={value} onChange={(e) => update(key, Number(e.currentTarget.value))} />
                </div>
              ) : typeof value === "string" && ENUM_PARAMS[key] ? (
                <select value={value} onChange={(e) => update(key, e.currentTarget.value)}>
                  {ENUM_PARAMS[key].map((option) => (
                    <option key={option} value={option}>
                      {ENUM_LABELS[option] ?? option}
                    </option>
                  ))}
                </select>
              ) : typeof value === "string" ? (
                <input value={value} onChange={(e) => update(key, e.currentTarget.value)} />
              ) : typeof value === "boolean" ? (
                <label className="params-toggle">
                  <input type="checkbox" checked={value} onChange={(e) => update(key, e.currentTarget.checked)} />
                  <span>{value ? "On" : "Off"}</span>
                </label>
              ) : (
                <span className="hint">unsupported value type</span>
              )}
            </div>

            <button type="button" className="params-reset" title="Reset to default" onClick={() => resetField(key)}>
              ↺
            </button>
          </div>
        );
      })}
    </div>
  );
}
