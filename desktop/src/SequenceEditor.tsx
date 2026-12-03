import { Fragment, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { defaultParamsFor, effectLabel, effectsByCategory } from "./effectDefaults";
import EffectThumbnail from "./EffectThumbnail";
import Panel from "./Panel";
import ParamsForm from "./ParamsForm";
import { useLivePreview } from "./livePreview";
import { SEQUENCES_CHANGED } from "./nodes/NodeEditor";

type EffectSpec = { effect: string; params: Record<string, unknown> };
type Transition = { type: "cut" } | { type: "fade"; duration_seconds: number };
type Step = {
  name: string;
  effect: EffectSpec;
  transition: Transition;
  hold_seconds: number | null;
  hold_beats?: number | null;
};
type Ending =
  | { type: "loop" }
  | { type: "hold_last" }
  | { type: "go_to_cue"; name: string }
  | { type: "loop_from"; step: number };
/// `graph` is set on shows built in the Nodes window: they are edited there,
/// and only played from here.
type Sequence = { name: string; steps: Step[]; ending: Ending; graph?: unknown };
/// Anything that can become a step: a preset, or a bare effect.
type Look = { name: string; effect: EffectSpec };

type Status = {
  name: string | null;
  step: number | null;
  steps: number | null;
  elapsed_seconds: number | null;
  hold_seconds: number | null;
  waiting_for_go: boolean;
};

/// What is being dragged: a look from the palette, or a node of the show
/// being moved to another place in it.
type DragSource = { kind: "look"; look: Look } | { kind: "node"; index: number };
type Drag = { source: DragSource; look: Look; x: number; y: number };

interface Props {
  effects: string[];
  /// The right-hand column the show is drawn in, owned by the app layout.
  dock: HTMLElement | null;
  /// Bumped when presets change elsewhere, so the palette reloads.
  presetsVersion: number;
  onChanged: () => void;
}

const DEFAULT_HOLD = 4;
/// What one click on a transition or a hold steps through. A precise value
/// can still be typed in the open node.
const FADE_STEPS = [0.5, 1, 2, 4];
const HOLD_STEPS = [2, 4, 8, 16, 30];
/// How far the pointer has to travel before a press becomes a drag, so a
/// click still just clicks.
const DRAG_THRESHOLD = 5;
/// Edits are saved on their own, a moment after the last one.
const SAVE_DELAY_MS = 300;

function stepFrom(look: Look): Step {
  return {
    name: look.name,
    effect: { effect: look.effect.effect, params: structuredClone(look.effect.params ?? {}) },
    transition: { type: "fade", duration_seconds: 1 },
    hold_seconds: DEFAULT_HOLD,
  };
}

function nextTransition(transition: Transition): Transition {
  if (transition.type === "cut") return { type: "fade", duration_seconds: FADE_STEPS[0] };
  const next = FADE_STEPS.find((seconds) => seconds > transition.duration_seconds + 1e-6);
  return next === undefined ? { type: "cut" } : { type: "fade", duration_seconds: next };
}

function nextHold(hold: number | null): number | null {
  if (hold === null) return HOLD_STEPS[0];
  return HOLD_STEPS.find((seconds) => seconds > hold + 1e-6) ?? null;
}

function nextEnding(ending: Ending, cues: string[]): Ending {
  if (ending.type === "loop" || ending.type === "loop_from") return { type: "hold_last" };
  if (ending.type === "hold_last") return cues.length > 0 ? { type: "go_to_cue", name: cues[0] } : { type: "loop" };
  const at = cues.indexOf(ending.name);
  return at >= 0 && at + 1 < cues.length ? { type: "go_to_cue", name: cues[at + 1] } : { type: "loop" };
}

function endingLabel(ending: Ending): string {
  if (ending.type === "loop") return "↺ Back to the start";
  if (ending.type === "hold_last") return "■ Hold the last look";
  if (ending.type === "loop_from") return `↺ Back to look ${ending.step + 1}`;
  return `→ Cue "${ending.name}"`;
}

/// Total run time, or null as soon as one step waits for a GO or is counted
/// in beats (its length then depends on the tempo).
function totalSeconds(sequence: Sequence): number | null {
  let total = 0;
  for (const step of sequence.steps) {
    if (step.hold_beats != null || step.hold_seconds === null) return null;
    total += step.hold_seconds;
  }
  return total;
}

function describe(seconds: number): string {
  if (seconds < 60) return `${Math.round(seconds * 10) / 10}s`;
  return `${Math.floor(seconds / 60)}m ${Math.round(seconds % 60)}s`;
}

function savedName(sequence: Sequence): string {
  return sequence.name.trim() || "Untitled";
}

function freshShowName(sequences: Sequence[]): string {
  let n = sequences.length + 1;
  while (sequences.some((s) => s.name === `Show ${n}`)) n++;
  return `Show ${n}`;
}

/// Shows, built as a chain of nodes.
///
/// The left side is a palette: the shows, and every look that can go in one.
/// The show itself is drawn in the right-hand column: a wire running from
/// Start to the ending, a node per look and a small transition module on the
/// wire before each one. Looks are dragged in, nodes are dragged to reorder,
/// and a click on a module steps through its values — no menus, and nothing to
/// save: every change is kept as it is made.
export default function SequenceEditor({ effects, dock, presetsVersion, onChanged }: Props) {
  const [sequences, setSequences] = useState<Sequence[]>([]);
  const [presets, setPresets] = useState<Look[]>([]);
  const [myPresets, setMyPresets] = useState<Look[]>([]);
  const [cueNames, setCueNames] = useState<string[]>([]);
  const [status, setStatus] = useState<Status | null>(null);

  const [openIndex, setOpenIndex] = useState<number | null>(null);
  const [draft, setDraft] = useState<Sequence | null>(null);
  const [selected, setSelected] = useState<number | null>(null);

  const [drag, setDrag] = useState<Drag | null>(null);
  const [dropIndex, setDropIndex] = useState<number | null>(null);

  const flowRef = useRef<HTMLDivElement | null>(null);
  const openIndexRef = useRef<number | null>(null);
  openIndexRef.current = openIndex;
  const draftRef = useRef<Sequence | null>(null);
  draftRef.current = draft;
  const saveTimer = useRef<number | null>(null);
  const pendingSave = useRef<{ index: number; sequence: Sequence } | null>(null);

  const preview = useLivePreview();

  async function loadLooks() {
    const [loadedPresets, loadedMine, loadedCues] = await Promise.all([
      invoke<Look[]>("get_presets_detailed"),
      invoke<Look[]>("get_my_presets"),
      invoke<string[]>("list_cues"),
    ]);
    setPresets(loadedPresets);
    setMyPresets(loadedMine);
    setCueNames(loadedCues);
  }

  function openFrom(list: Sequence[], index: number | null) {
    if (index === null || !list[index]) {
      setOpenIndex(null);
      setDraft(null);
    } else {
      setOpenIndex(index);
      setDraft(structuredClone(list[index]));
    }
    setSelected(null);
  }

  useEffect(() => {
    (async () => {
      const loaded = await invoke<Sequence[]>("get_sequences");
      setSequences(loaded);
      openFrom(loaded, loaded.length > 0 ? 0 : null);
    })();
    return () => {
      flushSave();
    };
  }, []);

  useEffect(() => {
    loadLooks();
  }, [presetsVersion]);

  // The Nodes window edits shows too: follow its changes.
  useEffect(() => {
    const unlisten = listen(SEQUENCES_CHANGED, async () => {
      const loaded = await invoke<Sequence[]>("get_sequences");
      setSequences(loaded);
      const index = openIndexRef.current;
      if (index !== null && loaded[index] && !pendingSave.current) setDraft(structuredClone(loaded[index]));
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  // Follows a show somebody else started too — from OBS, or from GO.
  useEffect(() => {
    const timer = window.setInterval(async () => {
      setStatus(await invoke<Status>("get_sequence_status"));
    }, 250);
    return () => window.clearInterval(timer);
  }, []);

  // ---------------------------------------------------------------- saving

  async function flushSave() {
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = null;
    const pending = pendingSave.current;
    pendingSave.current = null;
    if (!pending) return;
    await invoke("update_sequence", {
      index: pending.index,
      sequence: { ...pending.sequence, name: savedName(pending.sequence) },
    });
    onChanged();
    emit(SEQUENCES_CHANGED);
  }

  function edit(next: Sequence) {
    setDraft(next);
    if (openIndex === null) return;
    const index = openIndex;
    setSequences((list) => list.map((s, i) => (i === index ? { ...next, name: savedName(next) } : s)));
    pendingSave.current = { index, sequence: next };
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(flushSave, SAVE_DELAY_MS);
  }

  // ----------------------------------------------------------------- shows

  async function open(index: number) {
    await flushSave();
    openFrom(sequences, index);
  }

  async function createShow(steps: Step[]) {
    await flushSave();
    const sequence: Sequence = { name: freshShowName(sequences), steps, ending: { type: "loop" } };
    await invoke("add_sequence", { sequence });
    const loaded = await invoke<Sequence[]>("get_sequences");
    setSequences(loaded);
    openFrom(loaded, loaded.length - 1);
    onChanged();
    emit(SEQUENCES_CHANGED);
  }

  async function play(index: number) {
    await flushSave();
    await invoke("play_sequence", { index });
    setStatus(await invoke<Status>("get_sequence_status"));
  }

  async function stop() {
    await invoke("stop_sequence");
    setStatus(await invoke<Status>("get_sequence_status"));
  }

  async function duplicate(index: number) {
    await flushSave();
    await invoke("duplicate_sequence", { index });
    setSequences(await invoke<Sequence[]>("get_sequences"));
    emit(SEQUENCES_CHANGED);
  }

  async function remove(index: number) {
    if (!window.confirm(`Delete the show "${sequences[index].name}"?`)) return;
    await flushSave();
    await invoke("remove_sequence", { index });
    const loaded = await invoke<Sequence[]>("get_sequences");
    setSequences(loaded);
    if (openIndex === index) openFrom(loaded, loaded.length > 0 ? Math.min(index, loaded.length - 1) : null);
    else if (openIndex !== null && openIndex > index) setOpenIndex(openIndex - 1);
    onChanged();
    emit(SEQUENCES_CHANGED);
  }

  // ----------------------------------------------------------------- steps

  function patchStep(index: number, changes: Partial<Step>) {
    if (!draft) return;
    edit({ ...draft, steps: draft.steps.map((step, i) => (i === index ? { ...step, ...changes } : step)) });
  }

  function removeStep(index: number) {
    if (!draft) return;
    edit({ ...draft, steps: draft.steps.filter((_, i) => i !== index) });
    setSelected(null);
  }

  function duplicateStep(index: number) {
    if (!draft) return;
    const steps = [...draft.steps];
    steps.splice(index + 1, 0, structuredClone(draft.steps[index]));
    edit({ ...draft, steps });
    setSelected(index + 1);
  }

  function setStepParams(index: number, params: Record<string, unknown>) {
    if (!draft) return;
    const step = draft.steps[index];
    patchStep(index, { effect: { ...step.effect, params } });
    preview.schedule(step.effect.effect, params);
  }

  function addLook(look: Look, at?: number) {
    const current = draftRef.current;
    if (!current) {
      createShow([stepFrom(look)]);
      return;
    }
    // A node show is changed in the Nodes window, or the two would disagree.
    if (current.graph) return;
    const steps = [...current.steps];
    const index = at ?? steps.length;
    steps.splice(index, 0, stepFrom(look));
    edit({ ...current, steps });
    setSelected(null);
  }

  function moveStep(from: number, to: number) {
    const current = draftRef.current;
    if (!current) return;
    const steps = [...current.steps];
    const [moved] = steps.splice(from, 1);
    steps.splice(to > from ? to - 1 : to, 0, moved);
    edit({ ...current, steps });
    setSelected(null);
  }

  function selectNode(index: number) {
    const next = selected === index ? null : index;
    setSelected(next);
    // Showing a look on the rig stops a running show, so a click only does it
    // while nothing is playing.
    const step = draftRef.current?.steps[index];
    if (next !== null && step && !status?.name) preview.now(step.effect.effect, step.effect.params);
  }

  // Delete removes the open node, unless a field has the keyboard.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (selected === null || (event.key !== "Delete" && event.key !== "Backspace")) return;
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
      event.preventDefault();
      removeStep(selected);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selected, draft]);

  // ------------------------------------------------------------- dragging

  /// Where a drop at this point would land in the show, or null if the
  /// pointer is not over the column, or a node would not move.
  function dropIndexAt(x: number, y: number, source: DragSource): number | null {
    const flow = flowRef.current;
    if (!flow || draftRef.current?.graph) return null;
    const box = flow.getBoundingClientRect();
    if (x < box.left || x > box.right || y < box.top || y > box.bottom) return null;

    // Scroll a long show while hovering near its top or bottom edge.
    if (y < box.top + 40) flow.scrollTop -= 12;
    else if (y > box.bottom - 40) flow.scrollTop += 12;

    const nodes = Array.from(flow.querySelectorAll<HTMLElement>("[data-node-index]"));
    let index = nodes.length;
    for (let i = 0; i < nodes.length; i++) {
      const node = nodes[i].getBoundingClientRect();
      if (y < node.top + node.height / 2) {
        index = i;
        break;
      }
    }
    if (source.kind === "node" && (index === source.index || index === source.index + 1)) return null;
    return index;
  }

  /// Arms a press: past a few pixels of travel it becomes a drag, otherwise
  /// it was a click. Pointer events rather than HTML drag and drop, which the
  /// desktop webview keeps for dropping files onto the window.
  function arm(event: React.PointerEvent, source: DragSource, look: Look, onClick: () => void) {
    if (event.button !== 0) return;
    event.preventDefault();
    const startX = event.clientX;
    const startY = event.clientY;
    let started = false;
    let target: number | null = null;

    function move(e: PointerEvent) {
      if (!started) {
        if (Math.hypot(e.clientX - startX, e.clientY - startY) < DRAG_THRESHOLD) return;
        started = true;
        document.body.classList.add("dragging-look");
      }
      setDrag({ source, look, x: e.clientX, y: e.clientY });
      target = dropIndexAt(e.clientX, e.clientY, source);
      setDropIndex(target);
    }

    function finish(e: PointerEvent) {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
      document.body.classList.remove("dragging-look");
      if (!started) {
        if (e.type === "pointerup") onClick();
        return;
      }
      setDrag(null);
      setDropIndex(null);
      if (e.type !== "pointerup" || target === null) return;
      if (source.kind === "look") addLook(source.look, target);
      else moveStep(source.index, target);
    }

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", finish);
    window.addEventListener("pointercancel", finish);
  }

  function lookTile(look: Look, key: string) {
    return (
      <div
        key={key}
        className="look-tile"
        title="Drag it into the show · double-click adds it at the end"
        onPointerDown={(e) =>
          arm(e, { kind: "look", look }, look, () => preview.now(look.effect.effect, look.effect.params ?? {}))
        }
        onDoubleClick={() => addLook(look)}
      >
        <EffectThumbnail effect={look.effect.effect} params={look.effect.params ?? {}} />
        <span className="effect-tile-name">{look.name}</span>
      </div>
    );
  }

  // A step keeps its own copy of the look, so for building a show it does not
  // matter whether a preset is one of My presets or one the open show brought
  // with it: one list, My presets first, each look once.
  const allPresets = [
    ...myPresets,
    ...presets.filter(
      (look) =>
        !myPresets.some(
          (mine) => mine.name === look.name && JSON.stringify(mine.effect) === JSON.stringify(look.effect),
        ),
    ),
  ];

  // ------------------------------------------------------------- the column

  const running = status?.name ?? null;
  const isRunning = draft !== null && running === savedName(draft);
  const runtime = draft ? totalSeconds(draft) : null;
  // A button inside a node must not start dragging the node.
  const keepPress = (e: React.PointerEvent) => e.stopPropagation();

  function dropMarker(index: number) {
    return dropIndex === index ? <div className="flow-drop-marker" /> : null;
  }

  const column = (
    <div className="show-column">
      {draft === null || openIndex === null ? (
        <div className={`show-flow${drag ? " receiving" : ""}`} ref={flowRef}>
          <div className="flow-empty">
            {drag ? "Drop it here to start a new show" : "Open a show on the left, or drag a look here to start one."}
          </div>
        </div>
      ) : (
        <>
          <div className="show-head">
            <input
              className="show-name"
              value={draft.name}
              onChange={(e) => edit({ ...draft, name: e.currentTarget.value })}
              placeholder="Show name"
              title="Give it the name of an OBS scene and that scene starts it"
              readOnly={!!draft.graph}
            />
            <div className="show-head-row">
              {isRunning ? (
                <button className="btn-danger" onClick={stop}>
                  ■ Stop
                </button>
              ) : (
                <button className="btn-primary" onClick={() => play(openIndex)} disabled={draft.steps.length === 0}>
                  ▶ Play
                </button>
              )}
              <span className="hint">
                {draft.steps.length} {draft.steps.length === 1 ? "look" : "looks"} ·{" "}
                {runtime === null ? "runs until GO" : describe(runtime)}
                {isRunning && status?.waiting_for_go && " · waiting for GO"}
              </span>
            </div>
          </div>

          {draft.graph ? (
            <div className="show-flow" ref={flowRef}>
              <div className="flow-empty">
                <p>This show is built with nodes.</p>
                <button className="btn-primary" onClick={() => invoke("open_node_editor")}>
                  ◆ Open in Nodes
                </button>
                <ol className="node-show-steps">
                  {draft.steps.map((step, index) => (
                    <li key={index}>
                      <EffectThumbnail effect={step.effect.effect} params={step.effect.params} />
                      <span>{step.name}</span>
                    </li>
                  ))}
                </ol>
              </div>
            </div>
          ) : (
          <div className={`show-flow${drag ? " receiving" : ""}`} ref={flowRef}>
            <div className="flow-terminal">● Start</div>

            {draft.steps.map((step, index) => {
              const playing = isRunning && status?.step === index;
              const open = selected === index;
              const fade = step.transition.type === "fade" ? step.transition.duration_seconds : null;
              const dragged = drag?.source.kind === "node" && drag.source.index === index;
              return (
                <Fragment key={index}>
                  <div className="flow-link">
                    {dropMarker(index)}
                    <button
                      className={`flow-transition${fade === null ? " cut" : ""}`}
                      onClick={() => patchStep(index, { transition: nextTransition(step.transition) })}
                      title="How this look comes in — click to change"
                    >
                      {fade === null ? "✂ Cut" : `◐ Fade ${fade}s`}
                    </button>
                  </div>

                  <div
                    data-node-index={index}
                    className={`flow-node${open ? " open" : ""}${playing ? " playing" : ""}${dragged ? " dragged" : ""}`}
                  >
                    <div
                      className="flow-node-head"
                      onPointerDown={(e) =>
                        arm(e, { kind: "node", index }, { name: step.name, effect: step.effect }, () => selectNode(index))
                      }
                      title="Click to open · drag to move"
                    >
                      <span className="flow-node-number">{index + 1}</span>
                      <EffectThumbnail effect={step.effect.effect} params={step.effect.params} />
                      <span className="flow-node-text">
                        <span className="flow-node-name">{step.name || effectLabel(step.effect.effect)}</span>
                        <span className="flow-node-meta">{effectLabel(step.effect.effect)}</span>
                      </span>
                      <button
                        className={`flow-hold${step.hold_seconds === null ? " go" : ""}`}
                        onPointerDown={keepPress}
                        onClick={() => patchStep(index, { hold_seconds: nextHold(step.hold_seconds) })}
                        title="How long it stays — click to change. GO waits for the operator."
                      >
                        {step.hold_beats != null
                          ? `⏱ ${step.hold_beats} beats`
                          : step.hold_seconds === null
                            ? "⏸ GO"
                            : `⏱ ${describe(step.hold_seconds)}`}
                      </button>
                      <span className="flow-node-tools">
                        <button onPointerDown={keepPress} onClick={() => duplicateStep(index)} title="Duplicate">
                          ⧉
                        </button>
                        <button onPointerDown={keepPress} onClick={() => removeStep(index)} title="Remove (Delete)">
                          ✕
                        </button>
                      </span>
                    </div>

                    {playing && status?.hold_seconds != null && status.elapsed_seconds != null && (
                      <div className="flow-node-progress">
                        <div style={{ width: `${Math.min(100, (status.elapsed_seconds / status.hold_seconds) * 100)}%` }} />
                      </div>
                    )}

                    {open && (
                      <div className="flow-node-detail">
                        <input
                          value={step.name}
                          onChange={(e) => patchStep(index, { name: e.currentTarget.value })}
                          placeholder="Name"
                        />
                        <div className="flow-detail-row">
                          <label>Stays</label>
                          <input
                            type="number"
                            min={0}
                            step={0.5}
                            value={step.hold_seconds ?? ""}
                            placeholder="GO"
                            onChange={(e) => {
                              const raw = e.currentTarget.value;
                              patchStep(index, { hold_seconds: raw === "" ? null : Number(raw) });
                            }}
                          />
                          <span>s</span>
                          <label>Fade in</label>
                          <input
                            type="number"
                            min={0}
                            step={0.1}
                            value={fade ?? 0}
                            onChange={(e) => {
                              const seconds = Number(e.currentTarget.value);
                              patchStep(index, {
                                transition: seconds > 0 ? { type: "fade", duration_seconds: seconds } : { type: "cut" },
                              });
                            }}
                          />
                          <span>s</span>
                        </div>
                        <ParamsForm
                          effect={step.effect.effect}
                          params={step.effect.params}
                          onChange={(params) => setStepParams(index, params)}
                        />
                      </div>
                    )}
                  </div>
                </Fragment>
              );
            })}

            <div className="flow-link flow-link-end">
              {dropMarker(draft.steps.length)}
              {draft.steps.length === 0 && <div className="flow-empty">Drag looks here from the left</div>}
            </div>

            <button
              className="flow-terminal flow-ending"
              onClick={() => edit({ ...draft, ending: nextEnding(draft.ending, cueNames) })}
              title="What happens after the last look — click to change"
            >
              {endingLabel(draft.ending)}
            </button>
          </div>
          )}
        </>
      )}
    </div>
  );

  // ------------------------------------------------------------- the palette

  return (
    <>
      <Panel id="shows.list" title="Shows" badge={`${sequences.length}`}>
        <ul className="cue-editor-list">
          {sequences.map((sequence, index) => {
            const total = totalSeconds(sequence);
            const playing = running === sequence.name;
            return (
              <li key={index} className={openIndex === index ? "selected" : ""}>
                <button className="cue-editor-open" onClick={() => open(index)} title="Open it in the right column">
                  <EffectThumbnail
                    effect={sequence.steps[0]?.effect.effect ?? "solid"}
                    params={sequence.steps[0]?.effect.params ?? {}}
                  />
                  <span className="cue-editor-name">
                    {playing && "▶ "}
                    {sequence.graph ? "◆ " : ""}
                    {sequence.name}
                  </span>
                  <span className="cue-editor-meta">
                    {sequence.steps.length} looks · {total === null ? "manual" : describe(total)}
                  </span>
                </button>
                <div className="cue-row-buttons">
                  {playing ? (
                    <button className="btn-danger" onClick={stop} title="Stop">
                      ■
                    </button>
                  ) : (
                    <button className="btn-primary" onClick={() => play(index)} title="Play">
                      ▶
                    </button>
                  )}
                  <button onClick={() => duplicate(index)} title="Duplicate">
                    ⧉
                  </button>
                  <button onClick={() => remove(index)} title="Delete">
                    ✕
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
        <button className="btn-primary" onClick={() => createShow([])}>
          + New show
        </button>
      </Panel>

      <p className="hint shows-hint">
        Drag a look into the show on the right, between two nodes or at the end. Double-click adds it at the end; a
        click shows it on the rig.
      </p>

      <Panel id="shows.looks.presets" title="Presets" badge={`${allPresets.length}`}>
        <div className="effect-tiles">{allPresets.map((look, i) => lookTile(look, `preset-${i}`))}</div>
        {allPresets.length === 0 && <p className="hint">Presets you save on the workbench show up here.</p>}
      </Panel>

      <Panel id="shows.looks.effects" title="Effects" badge={`${effects.length}`} defaultOpen={false}>
        <div className="category-groups">
          {effectsByCategory(effects).map(({ category, effects: names }) => (
            <div key={category} className="category-group">
              <span className="category-label">{category}</span>
              <div className="effect-tiles">
                {names.map((name) =>
                  lookTile({ name: effectLabel(name), effect: { effect: name, params: defaultParamsFor(name) } }, name),
                )}
              </div>
            </div>
          ))}
        </div>
      </Panel>

      {dock && createPortal(column, dock)}

      {drag &&
        createPortal(
          <div className="drag-ghost" style={{ left: drag.x, top: drag.y }}>
            <EffectThumbnail effect={drag.look.effect.effect} params={drag.look.effect.params ?? {}} />
            <span>{drag.look.name}</span>
          </div>,
          document.body,
        )}
    </>
  );
}
