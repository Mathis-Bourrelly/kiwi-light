import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { defaultParamsFor, effectLabel } from "./effectDefaults";
import EffectPicker from "./EffectPicker";
import Panel from "./Panel";
import ParamsForm from "./ParamsForm";
import { useLivePreview } from "./livePreview";

type EffectSpec = { effect: string; params: Record<string, unknown> };
type Transition = { type: "cut" } | { type: "fade"; duration_seconds: number };
type CueDetail = { name: string; effect: EffectSpec; transition: Transition };

interface Props {
  effects: string[];
  onChanged: () => void;
}

type FormState = {
  name: string;
  effect: string;
  params: Record<string, unknown>;
  transitionType: "cut" | "fade";
  durationSeconds: number;
};

function emptyForm(): FormState {
  return { name: "", effect: "solid", params: defaultParamsFor("solid"), transitionType: "cut", durationSeconds: 0.5 };
}

export default function CueEditor({ effects, onChanged }: Props) {
  const [cues, setCues] = useState<CueDetail[]>([]);
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [form, setForm] = useState<FormState>(emptyForm());
  const [codeText, setCodeText] = useState("{}");
  const [error, setError] = useState<string | null>(null);

  // Edits land on the rig as they are made. Without this the only way to see a
  // change was to click Preview after every single one.
  const preview = useLivePreview();

  async function refresh() {
    const detailed = await invoke<CueDetail[]>("get_cues_detailed");
    setCues(detailed);
  }

  useEffect(() => {
    refresh();
  }, []);

  function setParams(params: Record<string, unknown>) {
    setForm((f) => ({ ...f, params }));
    setCodeText(JSON.stringify(params, null, 2));
    preview.schedule(form.effect, params);
  }

  function openNew() {
    const next = emptyForm();
    setForm(next);
    setCodeText(JSON.stringify(next.params, null, 2));
    setError(null);
    setEditingIndex(-1);
    preview.now(next.effect, next.params);
  }

  function openEdit(index: number) {
    const cue = cues[index];
    const params = (cue.effect.params as Record<string, unknown>) ?? {};
    setForm({
      name: cue.name,
      effect: cue.effect.effect,
      params,
      transitionType: cue.transition.type,
      durationSeconds: cue.transition.type === "fade" ? cue.transition.duration_seconds : 0.5,
    });
    setCodeText(JSON.stringify(params, null, 2));
    setError(null);
    setEditingIndex(index);
    preview.now(cue.effect.effect, params);
  }

  function closeForm() {
    setEditingIndex(null);
    setError(null);
  }

  function changeEffect(effect: string) {
    const params = defaultParamsFor(effect);
    setForm((f) => ({ ...f, effect, params }));
    setCodeText(JSON.stringify(params, null, 2));
    preview.now(effect, params);
  }

  function applyCode() {
    try {
      const parsed = JSON.parse(codeText);
      setForm((f) => ({ ...f, params: parsed }));
      setError(null);
      preview.schedule(form.effect, parsed);
    } catch {
      setError("Params must be valid JSON");
    }
  }

  async function save() {
    const payload = {
      name: form.name.trim() || "Untitled",
      effect: form.effect,
      params: form.params,
      transitionType: form.transitionType,
      durationSeconds: form.transitionType === "fade" ? form.durationSeconds : null,
    };

    try {
      if (editingIndex === -1) {
        await invoke("add_cue", payload);
      } else if (editingIndex !== null) {
        await invoke("update_cue", { index: editingIndex, ...payload });
      }
      closeForm();
      await refresh();
      onChanged();
    } catch (err) {
      setError(String(err));
    }
  }

  async function remove(index: number) {
    if (!window.confirm(`Delete cue "${cues[index].name}"?`)) return;
    const ok = await invoke<boolean>("remove_cue", { index });
    if (ok) {
      await refresh();
      onChanged();
    }
  }

  async function duplicate(index: number) {
    const ok = await invoke<boolean>("duplicate_cue", { index });
    if (ok) {
      await refresh();
      onChanged();
    }
  }

  async function move(index: number, direction: 1 | -1) {
    const ok = await invoke<boolean>("move_cue", { index, direction });
    if (ok) {
      await refresh();
      onChanged();
    }
  }

  return (
    <Panel id="cues.editor" title="Cue Editor" badge={`${cues.length}`}>
      <ul className="cue-editor-list">
        {cues.map((cue, index) => (
          <li key={index}>
            <span className="cue-editor-name">{cue.name}</span>
            <span className="cue-editor-meta">
              {effectLabel(cue.effect.effect)} · {cue.transition.type}
            </span>
            <div className="cue-row-buttons">
              <button onClick={() => move(index, -1)} disabled={index === 0} title="Move up">
                ↑
              </button>
              <button onClick={() => move(index, 1)} disabled={index === cues.length - 1} title="Move down">
                ↓
              </button>
              <button onClick={() => duplicate(index)}>Duplicate</button>
              <button onClick={() => openEdit(index)}>Edit</button>
              <button onClick={() => remove(index)} disabled={cues.length <= 1}>
                Delete
              </button>
            </div>
          </li>
        ))}
      </ul>

      {editingIndex === null ? (
        <button onClick={openNew}>+ New cue</button>
      ) : (
        <div className="cue-form">
          <input value={form.name} onChange={(e) => setForm({ ...form, name: e.currentTarget.value })} placeholder="Cue name" />

          <EffectPicker effects={effects} value={form.effect} onChange={changeEffect} />

          <div className="transition-row">
            <label>Transition</label>
            <select
              value={form.transitionType}
              onChange={(e) => setForm({ ...form, transitionType: e.currentTarget.value as "cut" | "fade" })}
            >
              <option value="cut">Cut (instant)</option>
              <option value="fade">Fade</option>
            </select>

            {form.transitionType === "fade" && (
              <div className="number-field">
                <input
                  type="range"
                  min={0}
                  max={10}
                  step={0.1}
                  value={form.durationSeconds}
                  onChange={(e) => setForm({ ...form, durationSeconds: Number(e.currentTarget.value) })}
                />
                <span className="params-value">{form.durationSeconds.toFixed(1)}s</span>
              </div>
            )}
          </div>

          <ParamsForm effect={form.effect} params={form.params} onChange={setParams} />

          <details>
            <summary>Advanced: raw JSON</summary>
            <textarea className="cue-params" value={codeText} onChange={(e) => setCodeText(e.currentTarget.value)} rows={6} />
            <button onClick={applyCode}>Apply JSON</button>
          </details>

          {error && <p className="preflight-errors">{error}</p>}

          <div className="effect-picker">
            <button onClick={save}>Save</button>
            <button onClick={closeForm}>Cancel</button>
          </div>
        </div>
      )}
    </Panel>
  );
}
