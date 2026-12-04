import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useConfirm } from "../ConfirmDialog";
import EffectThumbnail from "../EffectThumbnail";
import Panel from "../Panel";
import RigView from "../RigView";
import { effectLabel } from "../effectDefaults";
import { formatKeyCode, Keymap, ShortcutEnabledMap } from "../keymap";
import { EffectSpec, Look, Sequence } from "../nodes/graph";
import { Cue, Engine } from "../useEngine";
import Sidebar from "./Sidebar";

interface Props {
  engine: Engine;
  keymap: Keymap;
  shortcutEnabled: ShortcutEnabledMap;
  /// Opens a look or a sequence on the Create page.
  onOpenInCreate: (item: string) => void;
}

const DARK: EffectSpec = { effect: "solid", params: { color: { r: 0, g: 0, b: 0, w: 0 } } };

/// What a cue shows on its button: the look it links to as it is now, the
/// first step of its sequence, or its own look.
function cuePicture(cue: Cue, looks: Look[], sequences: Sequence[]): EffectSpec {
  if (cue.sequence) {
    const first = sequences.find((s) => s.name.toLowerCase() === cue.sequence!.toLowerCase())?.steps[0];
    if (!first) return DARK;
    return (first.look && looks.find((l) => l.id === first.look)?.effect) || first.effect;
  }
  if (cue.look) return looks.find((l) => l.id === cue.look)?.effect ?? DARK;
  return cue.effect;
}

/// During the show: a button per cue, what is playing, OBS, and the rig.
export default function PlayPage({ engine, keymap, shortcutEnabled, onOpenInCreate }: Props) {
  const { cueList, currentCue, sequence, diagnostics } = engine;
  const [looks, setLooks] = useState<Look[]>([]);
  const [sequences, setSequences] = useState<Sequence[]>([]);
  /// The cue being edited: its index, or null for a new one.
  const [editing, setEditing] = useState<{ index: number | null } | null>(null);
  const [testScene, setTestScene] = useState("");

  useEffect(() => {
    (async () => {
      const [presets, list] = await Promise.all([invoke<Look[]>("get_presets_detailed"), invoke<Sequence[]>("get_sequences")]);
      setLooks(presets);
      setSequences(list);
    })();
  }, [engine.libraryVersion]);

  const keys = [
    shortcutEnabled.cueJumpDigits && "1-9 = cue",
    shortcutEnabled.toggleBlackout && `${formatKeyCode(keymap.toggleBlackout)} = blackout`,
  ].filter(Boolean);

  // Every name OBS could send that something answers, for the Test field.
  const sceneNames = Array.from(new Set([...cueList.map((c) => c.scene || c.name), ...sequences.map((s) => s.name)]));

  async function test(scene: string) {
    if (!scene.trim()) return;
    await invoke<boolean>("test_scene", { scene });
    await engine.refreshCues();
  }

  const current = cueList[currentCue];
  const progress =
    sequence?.elapsed_seconds != null && sequence.hold_seconds ? Math.min(1, sequence.elapsed_seconds / sequence.hold_seconds) : null;

  return (
    <div className="workspace">
      <Sidebar storageKey="kiwi-light.playWidth" defaultWidth={560}>
        <div className="play-now">
          <div className="play-now-text">
            <span className="play-now-label">{sequence?.name ? "SEQUENCE" : "CUE"}</span>
            <span className="play-now-name">{sequence?.name ?? current?.name ?? "—"}</span>
            {sequence?.name && sequence.step != null && (
              <span className="play-now-step">
                step {sequence.step + 1}/{sequence.steps}
                {sequence.waiting_for_go && <strong className="play-wait"> · waiting for GO</strong>}
              </span>
            )}
            {sequence?.name && (
              <div className="play-progress">
                <div style={{ width: `${(progress ?? 0) * 100}%` }} />
              </div>
            )}
          </div>
          {sequence?.name && (
            <button className="btn" onClick={() => invoke("stop_sequence")} title="Stop the sequence, leaving its look up">
              ■ Stop
            </button>
          )}
          {sequence?.waiting_for_go && (
            <button
              className="play-go waiting"
              onClick={engine.nextCue}
              title={shortcutEnabled.nextCue ? `This step waits: move the sequence on (${formatKeyCode(keymap.nextCue)})` : "This step waits: move the sequence on"}
            >
              Next step ▶
            </button>
          )}
        </div>

        <Panel id="play.cues" title="Cues" badge={`${cueList.length}`}>
          <div className="cue-grid">
            {cueList.map((cue, index) => {
              const picture = cuePicture(cue, looks, sequences);
              return (
                <div
                  key={`${cue.name}-${index}`}
                  className={index === currentCue && !sequence?.name ? "cue-card on" : index === currentCue ? "cue-card on dim" : "cue-card"}
                  onClick={() => engine.goToCue(index)}
                  title={cue.scene ? `Fires on the OBS scene "${cue.scene}"` : `Fires on the OBS scene "${cue.name}"`}
                >
                  <div className="cue-card-thumb">
                    <EffectThumbnail effect={picture.effect} params={picture.params} />
                    {index < 9 && <span className="cue-card-num">{index + 1}</span>}
                  </div>
                  <div className="cue-card-name">{cue.name}</div>
                  <div className="cue-card-tags">
                    {cue.sequence && <span className="cue-tag seq">▶ {cue.sequence}</span>}
                    {cue.key && <kbd className="cue-tag">{formatKeyCode(cue.key)}</kbd>}
                    {cue.scene && <span className="cue-tag obs">OBS {cue.scene}</span>}
                  </div>
                  <button
                    className="cue-card-edit"
                    title="Edit this cue"
                    onClick={(e) => {
                      e.stopPropagation();
                      setEditing({ index });
                    }}
                  >
                    ✎
                  </button>
                </div>
              );
            })}
            <button className="cue-card cue-card-add" onClick={() => setEditing({ index: null })} title="A new cue">
              + Cue
            </button>
          </div>
          <p className="hint">{keys.join(" · ") || "Keyboard shortcuts are disabled (Settings)"}</p>
        </Panel>

        <Panel id="play.obs" title="OBS">
          <div className="play-obs">
            <span className="play-obs-label">Last scene</span>
            {diagnostics?.last_scene ? (
              <span className={diagnostics.last_scene_matched ? "play-obs-scene ok" : "play-obs-scene miss"}>
                {diagnostics.last_scene_matched ? "✓" : "✗"} {diagnostics.last_scene}
                {!diagnostics.last_scene_matched && " — nothing answers it"}
              </span>
            ) : (
              <span className="hint">none yet</span>
            )}
          </div>
          <div className="play-obs">
            <span className="play-obs-label">Last OSC</span>
            <span className={diagnostics?.osc_listening ? "hint" : "play-obs-scene miss"}>
              {diagnostics?.osc_listening ? (diagnostics.osc_last_message ?? "nothing received") : "port closed — see Setup"}
            </span>
          </div>
          <form
            className="play-obs-test"
            onSubmit={(e) => {
              e.preventDefault();
              test(testScene);
            }}
          >
            <input list="play-scenes" value={testScene} onChange={(e) => setTestScene(e.currentTarget.value)} placeholder="Scene name" />
            <datalist id="play-scenes">
              {sceneNames.map((name) => (
                <option key={name} value={name} />
              ))}
            </datalist>
            <button className="btn" type="submit" disabled={!testScene.trim()} title="Do what OBS switching to this scene would do">
              Test
            </button>
          </form>
        </Panel>
      </Sidebar>

      <RigView engine={engine} keymap={keymap} shortcutEnabled={shortcutEnabled} editable={false} />

      {editing && (
        <CueDialog
          engine={engine}
          index={editing.index}
          looks={looks}
          sequences={sequences}
          keymap={keymap}
          onOpenInCreate={(item) => {
            setEditing(null);
            onOpenInCreate(item);
          }}
          onClose={() => setEditing(null)}
        />
      )}
    </div>
  );
}

interface DialogProps {
  engine: Engine;
  index: number | null;
  looks: Look[];
  sequences: Sequence[];
  keymap: Keymap;
  onOpenInCreate: (item: string) => void;
  onClose: () => void;
}

/// What a cue plays, as the dialog's one menu names it.
function playsOf(cue: Cue): string {
  if (cue.sequence) return `sequence:${cue.sequence}`;
  if (cue.look) return `look:${cue.look}`;
  return "own";
}

function newCue(looks: Look[], sequences: Sequence[]): Cue {
  const look = looks[0];
  if (look) return { name: look.name, effect: look.effect, transition: { type: "cut" }, look: look.id };
  const sequence = sequences[0];
  if (sequence) return { name: sequence.name, effect: DARK, transition: { type: "cut" }, sequence: sequence.name };
  return { name: "Cue", effect: DARK, transition: { type: "cut" } };
}

/// Edits one cue: its name, what it plays, how it comes in, and what fires
/// it besides its button.
function CueDialog({ engine, index, looks, sequences, keymap, onOpenInCreate, onClose }: DialogProps) {
  const { cueList } = engine;
  const [cue, setCue] = useState<Cue>(() => (index !== null && cueList[index] ? structuredClone(cueList[index]) : newCue(looks, sequences)));
  const [listening, setListening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmDialog, confirm] = useConfirm();
  const plays = playsOf(cue);

  function choose(value: string) {
    setCue((c) => {
      const named = (name: string) => c.name === "" || c.name === "Cue" || c.name === nameOf(playsOf(c)) ? name : c.name;
      if (value.startsWith("look:")) {
        const look = looks.find((l) => `look:${l.id}` === value);
        return { ...c, look: look?.id ?? null, sequence: null, effect: look?.effect ?? c.effect, name: named(look?.name ?? c.name) };
      }
      if (value.startsWith("sequence:")) {
        const name = value.slice("sequence:".length);
        return { ...c, look: null, sequence: name, name: named(name) };
      }
      return { ...c, look: null, sequence: null };
    });
  }

  function nameOf(value: string): string | undefined {
    if (value.startsWith("look:")) return looks.find((l) => `look:${l.id}` === value)?.name;
    if (value.startsWith("sequence:")) return value.slice("sequence:".length);
    return undefined;
  }

  // Other things the chosen key already does, so a clash is seen before the show.
  const clash = (() => {
    if (!cue.key) return null;
    if (cue.key === keymap.nextCue) return "it also moves a waiting sequence on — the cue wins";
    if (cue.key === keymap.toggleBlackout) return "it is the blackout key — the blackout wins";
    const other = cueList.findIndex((c, i) => i !== index && c.key === cue.key);
    return other >= 0 ? `cue ${other + 1} "${cueList[other].name}" has it too — the first one wins` : null;
  })();

  async function save() {
    try {
      const at = await invoke<number>("save_cue", { index, cue });
      await engine.refreshCues();
      if (index === null) await engine.goToCue(at);
      onClose();
    } catch (err) {
      setError(String(err));
    }
  }

  async function act(command: "remove_cue" | "duplicate_cue", args: Record<string, unknown>) {
    await invoke(command, args);
    await engine.refreshCues();
    onClose();
  }

  async function move(direction: 1 | -1) {
    if (index === null) return;
    await invoke("move_cue", { index, direction });
    await engine.refreshCues();
    onClose();
  }

  const missing = (cue.look && !looks.some((l) => l.id === cue.look)) || (cue.sequence && !sequences.some((s) => s.name === cue.sequence));

  return (
    <div className="modal-overlay" onMouseDown={onClose}>
      {confirmDialog}
      <div className="modal cue-dialog" onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span>{index === null ? "NEW CUE" : `CUE ${index + 1}`}</span>
          <button className="modal-close" onClick={onClose} title="Close">
            ✕
          </button>
        </div>
        <div className="modal-body cue-dialog-body">
          <div className="cue-dialog-thumb">
            {(() => {
              const picture = cuePicture(cue, looks, sequences);
              return <EffectThumbnail effect={picture.effect} params={picture.params} />;
            })()}
          </div>

          <label className="cue-field">
            <span>Name</span>
            <input value={cue.name} autoFocus onChange={(e) => setCue({ ...cue, name: e.currentTarget.value })} />
          </label>

          <div className="cue-field">
            <span>Plays</span>
            <div className="cue-field-row">
              <select value={missing ? "missing" : plays} onChange={(e) => choose(e.currentTarget.value)}>
                {missing && <option value="missing">— missing: {cue.sequence ?? cue.look} —</option>}
                {plays === "own" && <option value="own">Its own look ({effectLabel(cue.effect.effect)})</option>}
                {looks.length > 0 && (
                  <optgroup label="Looks">
                    {looks.map((look) => (
                      <option key={look.id} value={`look:${look.id}`}>
                        {look.name}
                      </option>
                    ))}
                  </optgroup>
                )}
                {sequences.length > 0 && (
                  <optgroup label="Sequences">
                    {sequences.map((s) => (
                      <option key={s.name} value={`sequence:${s.name}`}>
                        ▶ {s.name}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
              {plays !== "own" && !missing && (
                <button className="btn" onClick={() => onOpenInCreate(plays)} title="Open it on the Create page">
                  Edit…
                </button>
              )}
            </div>
            <small className="hint">
              {cue.sequence
                ? "Plays the sequence from the top."
                : "Linked: editing the look on the Create page changes this cue too."}
            </small>
          </div>

          {!cue.sequence && (
            <label className="cue-field">
              <span>Comes in</span>
              <div className="cue-field-row">
                <select
                  value={cue.transition.type}
                  onChange={(e) =>
                    setCue({ ...cue, transition: e.currentTarget.value === "fade" ? { type: "fade", duration_seconds: 1 } : { type: "cut" } })
                  }
                >
                  <option value="cut">Cut</option>
                  <option value="fade">Fade</option>
                </select>
                {cue.transition.type === "fade" && (
                  <>
                    <input
                      type="number"
                      min={0}
                      max={60}
                      step={0.1}
                      value={cue.transition.duration_seconds}
                      onChange={(e) => setCue({ ...cue, transition: { type: "fade", duration_seconds: Math.max(0, Number(e.currentTarget.value)) } })}
                    />
                    <span className="hint">s</span>
                  </>
                )}
              </div>
            </label>
          )}

          <div className="cue-field">
            <span>Key</span>
            <div className="cue-field-row">
              <button
                className={listening ? "btn cue-key listening" : "btn cue-key"}
                onClick={() => setListening(true)}
                onBlur={() => setListening(false)}
                onKeyDown={(e) => {
                  if (!listening) return;
                  e.preventDefault();
                  e.stopPropagation();
                  setListening(false);
                  if (e.code === "Escape") return;
                  setCue({ ...cue, key: e.code === "Backspace" || e.code === "Delete" ? null : e.code });
                }}
              >
                {listening ? "Press a key…" : cue.key ? formatKeyCode(cue.key) : "None"}
              </button>
              {cue.key && (
                <button className="btn" onClick={() => setCue({ ...cue, key: null })}>
                  Clear
                </button>
              )}
            </div>
            {clash && <small className="cue-warn">{clash}</small>}
          </div>

          <label className="cue-field">
            <span>OBS scene</span>
            <input
              value={cue.scene ?? ""}
              placeholder={`${cue.name || "the cue's name"} (same as the cue)`}
              onChange={(e) => setCue({ ...cue, scene: e.currentTarget.value })}
            />
            <small className="hint">Leave empty when the OBS scene has the cue's name.</small>
          </label>

          {error && <p className="preflight-errors">{error}</p>}
        </div>

        <div className="modal-actions cue-dialog-actions">
          {index !== null && (
            <>
              <button className="btn" onClick={() => move(-1)} disabled={index === 0} title="Move left">
                ←
              </button>
              <button className="btn" onClick={() => move(1)} disabled={index === cueList.length - 1} title="Move right">
                →
              </button>
              <button className="btn" onClick={() => act("duplicate_cue", { index })}>
                Duplicate
              </button>
              <button
                className="btn btn-danger"
                disabled={cueList.length <= 1}
                onClick={async () => {
                  const sure = await confirm({ title: "DELETE CUE", message: <p>Delete the cue "{cueList[index].name}"?</p>, confirm: "Delete", danger: true });
                  if (sure) act("remove_cue", { index });
                }}
              >
                Delete
              </button>
            </>
          )}
          <span className="spacer" />
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn btn-primary" onClick={save}>
            Save
          </button>
        </div>
      </div>
    </div>
  );
}
