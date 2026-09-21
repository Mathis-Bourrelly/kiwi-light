import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { defaultParamsFor, effectLabel } from "./effectDefaults";
import EffectPicker from "./EffectPicker";
import EffectThumbnail from "./EffectThumbnail";
import ParamsForm from "./ParamsForm";
import { useLivePreview } from "./livePreview";

export type WorkbenchLoad = {
  name: string;
  effect: string;
  params: Record<string, unknown>;
  /// Which saved preset this came from, so editing it can write back rather
  /// than always making a copy. -1 for something that was never saved.
  presetIndex: number;
};

interface Props {
  effects: string[];
  /// A preset or effect the browser asked to open here. Consumed once.
  request: WorkbenchLoad | null;
  onRequestHandled: () => void;
  /// The dock shows the unsaved dot, so it has to know.
  onDirtyChange: (dirty: boolean) => void;
  onPresetsChanged: () => void;
}

function blank(): WorkbenchLoad {
  return { name: "", effect: "solid", params: defaultParamsFor("solid"), presetIndex: -1 };
}

/// The bench a look is built on, docked beside the rig.
///
/// It is deliberately *not* in the tab panel. Browsing the library puts other
/// looks on the rig to compare them, and an editor that lives in the same place
/// as the browser loses the half-built look the moment you go looking at
/// something else. Here the draft stays on screen and stays yours; the rig is
/// the thing that is borrowed, and it comes back the moment you touch a
/// parameter again.
export default function Workbench({ effects, request, onRequestHandled, onDirtyChange, onPresetsChanged }: Props) {
  const [draft, setDraft] = useState<WorkbenchLoad>(blank);
  const [dirty, setDirtyState] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const preview = useLivePreview();

  /// The dock draws the unsaved dot and guards against losing the draft, so
  /// the flag is reported up rather than kept private.
  function setDirty(next: boolean) {
    setDirtyState(next);
    onDirtyChange(next);
  }

  // Whatever the browser sent over replaces the draft — it already asked the
  // operator about losing unsaved work before sending it.
  useEffect(() => {
    if (!request) return;
    setDraft(request);
    setDirty(false);
    setNotice(null);
    preview.now(request.effect, request.params);
    onRequestHandled();
    // preview is stable for the life of the component; re-running on it would
    // re-preview on every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request]);

  /// Every edit takes the rig back from whatever was being previewed. That is
  /// the whole deal with browsing while building: look at anything you like,
  /// and the moment you go back to tuning, you are looking at your own work.
  function edit(next: WorkbenchLoad, immediate = false) {
    setDraft(next);
    setDirty(true);
    setNotice(null);
    if (immediate) preview.now(next.effect, next.params);
    else preview.schedule(next.effect, next.params);
  }

  function changeEffect(effect: string) {
    edit({ ...draft, effect, params: defaultParamsFor(effect) }, true);
  }

  function reclaimRig() {
    preview.now(draft.effect, draft.params);
  }

  async function saveChanges() {
    if (draft.presetIndex < 0) return;
    await invoke("update_preset", {
      index: draft.presetIndex,
      name: draft.name.trim() || "Untitled",
      effect: draft.effect,
      params: draft.params,
    });
    setDirty(false);
    setNotice("Saved");
    onPresetsChanged();
  }

  async function saveAsNew() {
    const name = draft.name.trim() || effectLabel(draft.effect);
    await invoke("add_preset", { name, effect: draft.effect, params: draft.params });
    const presets = await invoke<Array<unknown>>("get_presets_detailed");
    setDraft({ ...draft, name, presetIndex: presets.length - 1 });
    setDirty(false);
    setNotice("Saved as a new preset");
    onPresetsChanged();
  }

  function startFresh() {
    if (dirty && !window.confirm("Discard the look you are building?")) return;
    const fresh = blank();
    setDraft(fresh);
    setDirty(false);
    setNotice(null);
    preview.now(fresh.effect, fresh.params);
  }

  return (
    <div className="workbench-body">
      <div className="workbench-heading">
        <EffectThumbnail effect={draft.effect} params={draft.params} />
        <div className="workbench-heading-text">
          <span className="workbench-name">{draft.name.trim() || "Untitled look"}</span>
          <span className="cue-editor-meta">
            {effectLabel(draft.effect)}
            {draft.presetIndex >= 0 ? " · saved preset" : " · not saved"}
            {dirty && " · edited"}
          </span>
        </div>
        {notice && <span className="preset-saved">{notice}</span>}
      </div>

      <button onClick={reclaimRig} title="Put this look back on the rig">
        ▶ Show mine on the rig
      </button>

      <input
        value={draft.name}
        onChange={(e) => {
          setDraft({ ...draft, name: e.currentTarget.value });
          setDirty(true);
        }}
        placeholder="Preset name"
      />

      <EffectPicker effects={effects} value={draft.effect} onChange={changeEffect} />

      <ParamsForm effect={draft.effect} params={draft.params} onChange={(params) => edit({ ...draft, params })} />

      <div className="effect-picker">
        {draft.presetIndex >= 0 && (
          <button className="btn-primary" onClick={saveChanges} disabled={!dirty}>
            Save changes
          </button>
        )}
        <button className={draft.presetIndex >= 0 ? "" : "btn-primary"} onClick={saveAsNew}>
          {draft.presetIndex >= 0 ? "Save as new preset" : "Save as preset"}
        </button>
        <button onClick={startFresh}>New</button>
      </div>
    </div>
  );
}
