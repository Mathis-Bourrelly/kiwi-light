import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { defaultParamsFor } from "./effectDefaults";
import ParamsForm from "./ParamsForm";

type EffectSpec = { effect: string; params: Record<string, unknown> };
type PresetDetail = { name: string; effect: EffectSpec };

interface Props {
  effects: string[];
}

export default function EffectLibrary({ effects }: Props) {
  const [presets, setPresets] = useState<PresetDetail[]>([]);
  const [filter, setFilter] = useState("");
  const [editingIndex, setEditingIndex] = useState<number | null>(null); // -1 = new
  const [name, setName] = useState("");
  const [effectType, setEffectType] = useState("solid");
  const [params, setParams] = useState<Record<string, unknown>>(defaultParamsFor("solid"));
  const [codeText, setCodeText] = useState(JSON.stringify(defaultParamsFor("solid"), null, 2));
  const [codeError, setCodeError] = useState<string | null>(null);

  async function refresh() {
    setPresets(await invoke<PresetDetail[]>("get_presets_detailed"));
  }

  useEffect(() => {
    refresh();
  }, []);

  function setParamsAndCode(next: Record<string, unknown>) {
    setParams(next);
    setCodeText(JSON.stringify(next, null, 2));
    setCodeError(null);
  }

  function applyCode() {
    try {
      const parsed = JSON.parse(codeText);
      setParams(parsed);
      setCodeError(null);
    } catch {
      setCodeError("Invalid JSON");
    }
  }

  function openNew() {
    setName("");
    setEffectType("solid");
    setParamsAndCode(defaultParamsFor("solid"));
    setEditingIndex(-1);
  }

  function openEdit(index: number) {
    const preset = presets[index];
    setName(preset.name);
    setEffectType(preset.effect.effect);
    setParamsAndCode(preset.effect.params ?? {});
    setEditingIndex(index);
  }

  function closeForm() {
    setEditingIndex(null);
    setCodeError(null);
  }

  function changeEffectType(effect: string) {
    setEffectType(effect);
    setParamsAndCode(defaultParamsFor(effect));
  }

  async function previewCurrent() {
    await invoke("preview_effect", { name: effectType, params });
  }

  async function previewPreset(preset: PresetDetail) {
    await invoke("preview_effect", { name: preset.effect.effect, params: preset.effect.params });
  }

  async function save() {
    const payload = { name: name.trim() || "Untitled", effect: effectType, params };
    if (editingIndex === -1) {
      await invoke("add_preset", payload);
    } else if (editingIndex !== null) {
      await invoke("update_preset", { index: editingIndex, ...payload });
    }
    closeForm();
    await refresh();
  }

  async function remove(index: number) {
    if (!window.confirm(`Delete preset "${presets[index].name}"?`)) return;
    const ok = await invoke<boolean>("remove_preset", { index });
    if (ok) await refresh();
  }

  async function duplicate(index: number) {
    const ok = await invoke<boolean>("duplicate_preset", { index });
    if (ok) await refresh();
  }

  const filteredEffects = effects.filter((n) => n.toLowerCase().includes(filter.toLowerCase()));

  return (
    <>
      <section>
        <h2>Quick preview</h2>
        <input className="effect-filter" value={filter} onChange={(e) => setFilter(e.currentTarget.value)} placeholder="Filter effects..." />
        <div className="effect-picker">
          {filteredEffects.map((n) => (
            <button key={n} onClick={() => invoke("preview_effect", { name: n, params: null })}>
              {n}
            </button>
          ))}
        </div>
      </section>

      <section>
        <h2>Saved presets</h2>
        <ul className="cue-editor-list">
          {presets.map((preset, index) => (
            <li key={index}>
              <span className="cue-editor-name">{preset.name}</span>
              <span className="cue-editor-meta">{preset.effect.effect}</span>
              <div className="cue-row-buttons">
                <button onClick={() => previewPreset(preset)}>Preview</button>
                <button onClick={() => duplicate(index)}>Duplicate</button>
                <button onClick={() => openEdit(index)}>Edit</button>
                <button onClick={() => remove(index)}>Delete</button>
              </div>
            </li>
          ))}
        </ul>
        {presets.length === 0 && <p className="hint">No saved presets yet.</p>}

        {editingIndex === null ? (
          <button onClick={openNew}>+ New preset</button>
        ) : (
          <div className="cue-form">
            <input value={name} onChange={(e) => setName(e.currentTarget.value)} placeholder="Preset name" />

            <select value={effectType} onChange={(e) => changeEffectType(e.currentTarget.value)}>
              {effects.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>

            <ParamsForm params={params} onChange={setParamsAndCode} />

            <details>
              <summary>Code (copy/paste)</summary>
              <textarea
                className="cue-params"
                value={codeText}
                onChange={(e) => setCodeText(e.currentTarget.value)}
                rows={6}
              />
              {codeError && <p className="preflight-errors">{codeError}</p>}
              <button onClick={applyCode}>Apply code</button>
            </details>

            <div className="effect-picker">
              <button onClick={previewCurrent}>Preview</button>
              <button onClick={save}>Save</button>
              <button onClick={closeForm}>Cancel</button>
            </div>
          </div>
        )}
      </section>
    </>
  );
}
