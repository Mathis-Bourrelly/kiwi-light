import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { paramsTemplateFor } from "./effectDefaults";

type EffectSpec = { effect: string; params: unknown };
type Transition = { type: "cut" } | { type: "fade"; duration_seconds: number };
type CueDetail = { name: string; effect: EffectSpec; transition: Transition };

interface Props {
  effects: string[];
  onChanged: () => void;
}

type FormState = {
  name: string;
  effect: string;
  paramsJson: string;
  transitionType: "cut" | "fade";
  durationSeconds: number;
};

const emptyForm: FormState = {
  name: "",
  effect: "solid",
  paramsJson: paramsTemplateFor("solid"),
  transitionType: "cut",
  durationSeconds: 0.5,
};

export default function CueEditor({ effects, onChanged }: Props) {
  const [cues, setCues] = useState<CueDetail[]>([]);
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [form, setForm] = useState<FormState>(emptyForm);
  const [error, setError] = useState<string | null>(null);

  async function refresh() {
    const detailed = await invoke<CueDetail[]>("get_cues_detailed");
    setCues(detailed);
  }

  useEffect(() => {
    refresh();
  }, []);

  function openNew() {
    setForm(emptyForm);
    setError(null);
    setEditingIndex(-1);
  }

  function openEdit(index: number) {
    const cue = cues[index];
    setForm({
      name: cue.name,
      effect: cue.effect.effect,
      paramsJson: JSON.stringify(cue.effect.params ?? {}, null, 2),
      transitionType: cue.transition.type,
      durationSeconds: cue.transition.type === "fade" ? cue.transition.duration_seconds : 0.5,
    });
    setError(null);
    setEditingIndex(index);
  }

  function closeForm() {
    setEditingIndex(null);
    setError(null);
  }

  function changeEffect(effect: string) {
    setForm({ ...form, effect, paramsJson: paramsTemplateFor(effect) });
  }

  async function save() {
    let params: unknown;
    try {
      params = form.paramsJson.trim() === "" ? {} : JSON.parse(form.paramsJson);
    } catch {
      setError("Params must be valid JSON");
      return;
    }

    const payload = {
      name: form.name.trim() || "Untitled",
      effect: form.effect,
      params,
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
    <section>
      <h2>Cue Editor</h2>
      <ul className="cue-editor-list">
        {cues.map((cue, index) => (
          <li key={index}>
            <span className="cue-editor-name">{cue.name}</span>
            <span className="cue-editor-meta">
              {cue.effect.effect} · {cue.transition.type}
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

          <select value={form.effect} onChange={(e) => changeEffect(e.currentTarget.value)}>
            {effects.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>

          <select
            value={form.transitionType}
            onChange={(e) => setForm({ ...form, transitionType: e.currentTarget.value as "cut" | "fade" })}
          >
            <option value="cut">cut</option>
            <option value="fade">fade</option>
          </select>

          {form.transitionType === "fade" && (
            <input
              type="number"
              step="0.1"
              min="0"
              value={form.durationSeconds}
              onChange={(e) => setForm({ ...form, durationSeconds: Number(e.currentTarget.value) })}
            />
          )}

          <textarea
            className="cue-params"
            value={form.paramsJson}
            onChange={(e) => setForm({ ...form, paramsJson: e.currentTarget.value })}
            rows={6}
            placeholder='{"color": {"r": 255, "g": 0, "b": 0, "w": 0}}'
          />

          {error && <p className="preflight-errors">{error}</p>}

          <div className="effect-picker">
            <button onClick={save}>Save</button>
            <button onClick={closeForm}>Cancel</button>
          </div>
        </div>
      )}
    </section>
  );
}
