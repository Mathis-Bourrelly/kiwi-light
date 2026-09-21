import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { defaultParamsFor, effectLabel } from "./effectDefaults";
import EffectPicker from "./EffectPicker";
import EffectThumbnail from "./EffectThumbnail";
import Panel from "./Panel";
import ParamsForm from "./ParamsForm";
import { useLivePreview } from "./livePreview";

type EffectSpec = { effect: string; params: Record<string, unknown> };
type Transition = { type: "cut" } | { type: "fade"; duration_seconds: number };
type Step = { name: string; effect: EffectSpec; transition: Transition; hold_seconds: number | null };
type Ending = { type: "loop" } | { type: "hold_last" } | { type: "go_to_cue"; name: string };
type Sequence = { name: string; steps: Step[]; ending: Ending };
type PresetDetail = { name: string; effect: EffectSpec };

type Status = {
  name: string | null;
  step: number | null;
  steps: number | null;
  elapsed_seconds: number | null;
  hold_seconds: number | null;
  waiting_for_go: boolean;
};

interface Props {
  effects: string[];
  onChanged: () => void;
}

const DEFAULT_HOLD = 4;

function newStep(effect: string, params: Record<string, unknown>, name: string): Step {
  return { name, effect: { effect, params }, transition: { type: "cut" }, hold_seconds: DEFAULT_HOLD };
}

function newSequence(): Sequence {
  return { name: "", steps: [newStep("solid", defaultParamsFor("solid"), "Step 1")], ending: { type: "loop" } };
}

/// Total run time, or null as soon as one step waits for a GO — an open-ended
/// sequence has no duration to show.
function totalSeconds(sequence: Sequence): number | null {
  let total = 0;
  for (const step of sequence.steps) {
    if (step.hold_seconds === null) return null;
    total += step.hold_seconds;
  }
  return total;
}

function describe(seconds: number): string {
  if (seconds < 60) return `${Math.round(seconds * 10) / 10}s`;
  return `${Math.floor(seconds / 60)}m ${Math.round(seconds % 60)}s`;
}

export default function SequenceEditor({ effects, onChanged }: Props) {
  const [sequences, setSequences] = useState<Sequence[]>([]);
  const [presets, setPresets] = useState<PresetDetail[]>([]);
  const [cueNames, setCueNames] = useState<string[]>([]);
  const [status, setStatus] = useState<Status | null>(null);

  // null = nothing open, -1 = a sequence that has never been saved.
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [draft, setDraft] = useState<Sequence>(newSequence());
  const [selectedStep, setSelectedStep] = useState(0);
  const [dirty, setDirty] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const preview = useLivePreview();
  // A preview stops whatever sequence is running, so it is only ever sent on a
  // deliberate edit — never as a side effect of the list refreshing.
  const previewing = useRef(false);

  async function refresh() {
    const [loaded, loadedPresets, loadedCues] = await Promise.all([
      invoke<Sequence[]>("get_sequences"),
      invoke<PresetDetail[]>("get_presets_detailed"),
      invoke<string[]>("list_cues"),
    ]);
    setSequences(loaded);
    setPresets(loadedPresets);
    setCueNames(loadedCues);
  }

  useEffect(() => {
    refresh();
  }, []);

  // The panel has to follow a sequence somebody else started — from OBS, or
  // from the GO button — not just the ones launched from here.
  useEffect(() => {
    const timer = window.setInterval(async () => {
      setStatus(await invoke<Status>("get_sequence_status"));
    }, 250);
    return () => window.clearInterval(timer);
  }, []);

  function edit(next: Sequence) {
    setDraft(next);
    setDirty(true);
    setNotice(null);
  }

  function openSequence(index: number) {
    setDraft(structuredClone(sequences[index]));
    setEditingIndex(index);
    setSelectedStep(0);
    setDirty(false);
    setNotice(null);
  }

  function openNew() {
    setDraft(newSequence());
    setEditingIndex(-1);
    setSelectedStep(0);
    setDirty(false);
    setNotice(null);
  }

  function closeEditor() {
    setEditingIndex(null);
    setDirty(false);
    setNotice(null);
  }

  function selectStep(index: number) {
    setSelectedStep(index);
    const step = draft.steps[index];
    if (step && previewing.current) preview.now(step.effect.effect, step.effect.params);
  }

  function patchStep(index: number, changes: Partial<Step>) {
    const steps = draft.steps.map((step, i) => (i === index ? { ...step, ...changes } : step));
    edit({ ...draft, steps });
  }

  function setStepParams(index: number, params: Record<string, unknown>) {
    const step = draft.steps[index];
    patchStep(index, { effect: { ...step.effect, params } });
    previewing.current = true;
    preview.schedule(step.effect.effect, params);
  }

  function setStepEffect(index: number, effect: string) {
    const params = defaultParamsFor(effect);
    patchStep(index, { effect: { effect, params } });
    previewing.current = true;
    preview.now(effect, params);
  }

  function addStep(step: Step) {
    const steps = [...draft.steps, step];
    edit({ ...draft, steps });
    setSelectedStep(steps.length - 1);
  }

  function addFromPreset(preset: PresetDetail) {
    addStep({
      name: preset.name,
      effect: { effect: preset.effect.effect, params: preset.effect.params ?? {} },
      transition: { type: "fade", duration_seconds: 1 },
      hold_seconds: DEFAULT_HOLD,
    });
  }

  function removeStep(index: number) {
    if (draft.steps.length <= 1) return;
    const steps = draft.steps.filter((_, i) => i !== index);
    edit({ ...draft, steps });
    setSelectedStep(Math.min(index, steps.length - 1));
  }

  function duplicateStep(index: number) {
    const steps = [...draft.steps];
    steps.splice(index + 1, 0, structuredClone(draft.steps[index]));
    edit({ ...draft, steps });
    setSelectedStep(index + 1);
  }

  function moveStep(index: number, direction: -1 | 1) {
    const target = index + direction;
    if (target < 0 || target >= draft.steps.length) return;
    const steps = [...draft.steps];
    [steps[index], steps[target]] = [steps[target], steps[index]];
    edit({ ...draft, steps });
    setSelectedStep(target);
  }

  async function saveChanges() {
    if (editingIndex === null || editingIndex < 0) return;
    const sequence = { ...draft, name: draft.name.trim() || "Untitled" };
    await invoke("update_sequence", { index: editingIndex, sequence });
    setDraft(sequence);
    setDirty(false);
    setNotice("Saved");
    await refresh();
    onChanged();
  }

  async function saveAsNew() {
    const sequence = { ...draft, name: draft.name.trim() || "New sequence" };
    await invoke("add_sequence", { sequence });
    const loaded = await invoke<Sequence[]>("get_sequences");
    setSequences(loaded);
    setDraft(sequence);
    setEditingIndex(loaded.length - 1);
    setDirty(false);
    setNotice("Saved as a new sequence");
    onChanged();
  }

  async function play(index: number) {
    previewing.current = false;
    await invoke("play_sequence", { index });
    setStatus(await invoke<Status>("get_sequence_status"));
  }

  async function stop() {
    await invoke("stop_sequence");
    setStatus(await invoke<Status>("get_sequence_status"));
  }

  async function remove(index: number) {
    if (!window.confirm(`Delete sequence "${sequences[index].name}"?`)) return;
    await invoke("remove_sequence", { index });
    if (editingIndex === index) closeEditor();
    await refresh();
    onChanged();
  }

  async function duplicate(index: number) {
    await invoke("duplicate_sequence", { index });
    await refresh();
  }

  const step = draft.steps[selectedStep];
  const runtime = totalSeconds(draft);
  const running = status?.name ?? null;

  return (
    <>
      <Panel id="shows.list" title="Sequences" badge={`${sequences.length}`}>
        <p className="hint">
          A sequence plays its steps one after another — the light show an OBS scene fires off. Leave a step's hold empty
          to park there until GO.
        </p>

        {running && (
          <div className="sequence-now">
            <span className="sequence-now-name">▶ {running}</span>
            <span className="sequence-now-step">
              Step {(status?.step ?? 0) + 1} / {status?.steps ?? 0}
              {status?.waiting_for_go && " — waiting for GO"}
            </span>
            {status?.hold_seconds != null && status.elapsed_seconds != null && (
              <div className="sequence-progress">
                <div
                  className="sequence-progress-fill"
                  style={{ width: `${Math.min(100, (status.elapsed_seconds / status.hold_seconds) * 100)}%` }}
                />
              </div>
            )}
            <button onClick={stop}>Stop</button>
          </div>
        )}

        <ul className="cue-editor-list">
          {sequences.map((sequence, index) => (
            <li key={index} className={editingIndex === index ? "selected" : ""}>
              <button className="cue-editor-open" onClick={() => openSequence(index)} title="Open for editing">
                <EffectThumbnail effect={sequence.steps[0]?.effect.effect ?? "solid"} params={sequence.steps[0]?.effect.params ?? {}} />
                <span className="cue-editor-name">{sequence.name}</span>
                <span className="cue-editor-meta">
                  {sequence.steps.length} steps
                  {totalSeconds(sequence) !== null ? ` · ${describe(totalSeconds(sequence)!)}` : " · manual"}
                </span>
              </button>
              <div className="cue-row-buttons">
                <button className="btn-primary" onClick={() => play(index)}>
                  Play
                </button>
                <button onClick={() => duplicate(index)}>Duplicate</button>
                <button onClick={() => remove(index)}>Delete</button>
              </div>
            </li>
          ))}
        </ul>
        {sequences.length === 0 && <p className="hint">No sequences yet.</p>}
        <button className="btn-primary" onClick={openNew}>
          New sequence
        </button>
      </Panel>

      {editingIndex !== null && (
        <Panel
          id="shows.editor"
          title={editingIndex >= 0 ? "Editing sequence" : "New sequence"}
          badge={
            <>
              {dirty && (
                <span className="preset-dirty" title="Unsaved changes">
                  ●
                </span>
              )}
              {notice && <span className="preset-saved">{notice}</span>}
            </>
          }
        >
          <div className="cue-form">
            <input
              value={draft.name}
              onChange={(e) => edit({ ...draft, name: e.currentTarget.value })}
              placeholder="Sequence name — match your OBS scene name to fire it automatically"
            />

            <div className="settings-row">
              <label>At the end</label>
              <select
                value={draft.ending.type}
                onChange={(e) => {
                  const type = e.currentTarget.value as Ending["type"];
                  edit({
                    ...draft,
                    ending: type === "go_to_cue" ? { type, name: cueNames[0] ?? "" } : { type },
                  });
                }}
              >
                <option value="loop">Loop from the start</option>
                <option value="hold_last">Hold the last step</option>
                <option value="go_to_cue">Go to a cue</option>
              </select>
              {draft.ending.type === "go_to_cue" && (
                <select
                  value={draft.ending.name}
                  onChange={(e) => edit({ ...draft, ending: { type: "go_to_cue", name: e.currentTarget.value } })}
                >
                  {cueNames.map((name) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
                </select>
              )}
              <span className="hint">{runtime === null ? "Runs until GO" : `Total ${describe(runtime)}`}</span>
            </div>

            <ol className="step-list">
              {draft.steps.map((s, index) => (
                <li key={index} className={index === selectedStep ? "selected" : ""}>
                  <button className="step-open" onClick={() => selectStep(index)}>
                    <span className="step-number">{index + 1}</span>
                    <EffectThumbnail effect={s.effect.effect} params={s.effect.params} />
                    <span className="step-text">
                      <span className="cue-editor-name">{s.name || effectLabel(s.effect.effect)}</span>
                      <span className="cue-editor-meta">
                        {effectLabel(s.effect.effect)}
                        {s.transition.type === "fade" ? ` · fade ${s.transition.duration_seconds}s` : " · cut"}
                        {s.hold_seconds === null ? " · waits for GO" : ` · ${describe(s.hold_seconds)}`}
                      </span>
                    </span>
                  </button>
                  <div className="cue-row-buttons">
                    <button onClick={() => moveStep(index, -1)} disabled={index === 0} title="Move up">
                      ↑
                    </button>
                    <button onClick={() => moveStep(index, 1)} disabled={index === draft.steps.length - 1} title="Move down">
                      ↓
                    </button>
                    <button onClick={() => duplicateStep(index)}>Duplicate</button>
                    <button onClick={() => removeStep(index)} disabled={draft.steps.length <= 1}>
                      Delete
                    </button>
                  </div>
                </li>
              ))}
            </ol>

            <div className="effect-picker">
              <button onClick={() => addStep(newStep("solid", defaultParamsFor("solid"), `Step ${draft.steps.length + 1}`))}>
                Add step
              </button>
              {presets.length > 0 && (
                <select
                  value=""
                  onChange={(e) => {
                    const preset = presets[Number(e.currentTarget.value)];
                    if (preset) addFromPreset(preset);
                    e.currentTarget.value = "";
                  }}
                >
                  <option value="">Add step from preset…</option>
                  {presets.map((preset, index) => (
                    <option key={index} value={index}>
                      {preset.name}
                    </option>
                  ))}
                </select>
              )}
            </div>

            {step && (
              <div className="step-detail">
                <h3>Step {selectedStep + 1}</h3>

                <input
                  value={step.name}
                  onChange={(e) => patchStep(selectedStep, { name: e.currentTarget.value })}
                  placeholder="Step name"
                />

                <div className="settings-row">
                  <label>Hold</label>
                  <input
                    type="number"
                    min={0}
                    step={0.1}
                    value={step.hold_seconds ?? ""}
                    placeholder="GO"
                    onChange={(e) => {
                      const raw = e.currentTarget.value;
                      patchStep(selectedStep, { hold_seconds: raw === "" ? null : Number(raw) });
                    }}
                  />
                  <span className="hint">seconds — leave empty to wait for GO</span>
                </div>

                <div className="settings-row">
                  <label>Coming in</label>
                  <select
                    value={step.transition.type}
                    onChange={(e) =>
                      patchStep(selectedStep, {
                        transition:
                          e.currentTarget.value === "fade" ? { type: "fade", duration_seconds: 1 } : { type: "cut" },
                      })
                    }
                  >
                    <option value="cut">Cut</option>
                    <option value="fade">Fade</option>
                  </select>
                  {step.transition.type === "fade" && (
                    <input
                      type="number"
                      min={0}
                      step={0.1}
                      value={step.transition.duration_seconds}
                      onChange={(e) =>
                        patchStep(selectedStep, {
                          transition: { type: "fade", duration_seconds: Number(e.currentTarget.value) },
                        })
                      }
                    />
                  )}
                </div>

                <EffectPicker effects={effects} value={step.effect.effect} onChange={(effect) => setStepEffect(selectedStep, effect)} />
                <ParamsForm
                  effect={step.effect.effect}
                  params={step.effect.params}
                  onChange={(params) => setStepParams(selectedStep, params)}
                />
              </div>
            )}

            <div className="effect-picker">
              {editingIndex >= 0 && (
                <button className="btn-primary" onClick={saveChanges} disabled={!dirty}>
                  Save changes
                </button>
              )}
              <button className={editingIndex >= 0 ? "" : "btn-primary"} onClick={saveAsNew}>
                {editingIndex >= 0 ? "Save as new sequence" : "Save sequence"}
              </button>
              <button onClick={closeEditor}>Close</button>
            </div>
          </div>
        </Panel>
      )}
    </>
  );
}
