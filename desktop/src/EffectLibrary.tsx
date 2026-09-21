import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { defaultParamsFor, effectsByCategory, effectLabel, EFFECT_META } from "./effectDefaults";
import EffectThumbnail from "./EffectThumbnail";
import Panel from "./Panel";
import { useLivePreview } from "./livePreview";
import type { WorkbenchLoad } from "./Workbench";

type EffectSpec = { effect: string; params: Record<string, unknown> };
type PresetDetail = { name: string; effect: EffectSpec };

interface Props {
  effects: string[];
  /// Bumped whenever a preset is saved elsewhere, so this list reloads.
  presetsVersion: number;
  onLoadToWorkbench: (load: WorkbenchLoad) => void;
}

/// The library: a wall of effects and the saved presets, for *looking*.
///
/// Clicking anything here only borrows the rig to show it. Nothing here edits
/// anything — a look is built on the workbench, so browsing the library can
/// never cost you the one you are in the middle of building.
export default function EffectLibrary({ effects, presetsVersion, onLoadToWorkbench }: Props) {
  const [presets, setPresets] = useState<PresetDetail[]>([]);
  const [filter, setFilter] = useState("");
  /// What was last sent to the rig from here, so the list can show which one
  /// you are looking at.
  const [showing, setShowing] = useState<string | null>(null);

  const preview = useLivePreview();

  async function refresh() {
    setPresets(await invoke<PresetDetail[]>("get_presets_detailed"));
  }

  useEffect(() => {
    refresh();
  }, [presetsVersion]);

  function previewEffect(name: string) {
    setShowing(`effect:${name}`);
    preview.now(name, defaultParamsFor(name));
  }

  function previewPreset(index: number) {
    const preset = presets[index];
    setShowing(`preset:${index}`);
    preview.now(preset.effect.effect, preset.effect.params ?? {});
  }

  async function remove(index: number) {
    if (!window.confirm(`Delete preset "${presets[index].name}"?`)) return;
    if (await invoke<boolean>("remove_preset", { index })) await refresh();
  }

  async function duplicate(index: number) {
    if (await invoke<boolean>("duplicate_preset", { index })) await refresh();
  }

  const filteredEffects = effects.filter((n) => n.toLowerCase().includes(filter.toLowerCase()));
  const grouped = effectsByCategory(filteredEffects);

  return (
    <>
      <Panel id="effects.browser" title="Effects" badge={`${filteredEffects.length}`}>
        <p className="hint">
          Click one to see it on the rig. <strong>＋</strong> takes it to the workbench on the right to build on.
        </p>
        <input
          className="effect-filter"
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
          placeholder="Filter effects..."
        />
        <div className="category-groups">
          {grouped.map(({ category, effects: names }) => (
            <div key={category} className="category-group">
              <span className="category-label">{category}</span>
              <div className="effect-tiles">
                {names.map((n) => (
                  <div key={n} className="effect-tile-wrap">
                    <button
                      className={`effect-tile${showing === `effect:${n}` ? " active" : ""}`}
                      title={EFFECT_META[n]?.description}
                      onClick={() => previewEffect(n)}
                    >
                      <EffectThumbnail effect={n} params={defaultParamsFor(n)} />
                      <span className="effect-tile-name">{effectLabel(n)}</span>
                    </button>
                    <button
                      className="tile-to-workbench"
                      title={`Build on ${effectLabel(n)} in the workbench`}
                      onClick={() =>
                        onLoadToWorkbench({
                          name: effectLabel(n),
                          effect: n,
                          params: defaultParamsFor(n),
                          presetIndex: -1,
                        })
                      }
                    >
                      ＋
                    </button>
                  </div>
                ))}
              </div>
            </div>
          ))}
          {grouped.length === 0 && <p className="hint">No effects match "{filter}".</p>}
        </div>
      </Panel>

      <Panel id="effects.presets" title="Saved presets" badge={`${presets.length}`}>
        <ul className="cue-editor-list">
          {presets.map((preset, index) => (
            <li key={index} className={showing === `preset:${index}` ? "selected" : ""}>
              <button className="cue-editor-open" onClick={() => previewPreset(index)} title="Show it on the rig">
                <EffectThumbnail effect={preset.effect.effect} params={preset.effect.params ?? {}} />
                <span className="cue-editor-name">{preset.name}</span>
                <span className="cue-editor-meta">{effectLabel(preset.effect.effect)}</span>
              </button>
              <div className="cue-row-buttons">
                <button
                  onClick={() =>
                    onLoadToWorkbench({
                      name: preset.name,
                      effect: preset.effect.effect,
                      params: structuredClone(preset.effect.params ?? {}),
                      presetIndex: index,
                    })
                  }
                  title="Open it on the workbench"
                >
                  Edit
                </button>
                <button onClick={() => duplicate(index)}>Duplicate</button>
                <button onClick={() => remove(index)}>Delete</button>
              </div>
            </li>
          ))}
        </ul>
        {presets.length === 0 && (
          <p className="hint">No saved presets yet. Build a look on the workbench and save it here.</p>
        )}
      </Panel>
    </>
  );
}
