import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import CalibrationPanel from "../CalibrationPanel";
import Panel from "../Panel";
import PixelTestPanel from "../PixelTestPanel";
import RigView from "../RigView";
import { Keymap, ShortcutEnabledMap } from "../keymap";
import { Engine } from "../useEngine";
import Sidebar from "./Sidebar";

type SceneBinding = { scene: string; sequence: string };
type Tab = "bars" | "output" | "control";

const TABS: { id: Tab; label: string }[] = [
  { id: "bars", label: "Bars" },
  { id: "output", label: "Output" },
  { id: "control", label: "OSC / OBS" },
];

/// A whole-number field that only commits on Enter or when focus leaves it,
/// so typing "10" never passes through a 1-pixel patch on the way. Anything
/// out of range snaps back to the current value.
function CommitNumberInput(props: { value: number; min: number; max: number; disabled?: boolean; onCommit: (value: number) => void }) {
  const { value, min, max, disabled, onCommit } = props;
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);

  function commit() {
    const parsed = Number(draft);
    if (Number.isInteger(parsed) && parsed >= min && parsed <= max) {
      if (parsed !== value) onCommit(parsed);
    } else {
      setDraft(String(value));
    }
  }

  return (
    <input
      type="number"
      min={min}
      max={max}
      value={draft}
      disabled={disabled}
      onChange={(e) => setDraft(e.currentTarget.value)}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
      }}
    />
  );
}

interface Props {
  engine: Engine;
  keymap: Keymap;
  shortcutEnabled: ShortcutEnabledMap;
}

/// Before the show: where the bars stand, how they are patched and
/// calibrated, and how the console is reached from outside.
export default function SetupPage({ engine, keymap, shortcutEnabled }: Props) {
  const [tab, setTab] = useState<Tab>(() => (localStorage.getItem("kiwi-light.setupTab") as Tab) || "bars");
  useEffect(() => localStorage.setItem("kiwi-light.setupTab", tab), [tab]);

  return (
    <div className="workspace">
      <Sidebar storageKey="kiwi-light.setupWidth" defaultWidth={420} tabs={TABS} tab={tab} onTab={(id) => setTab(id as Tab)}>
        {tab === "bars" && <BarsTab engine={engine} />}
        {tab === "output" && <OutputTab engine={engine} />}
        {tab === "control" && <ControlTab engine={engine} />}
      </Sidebar>
      <RigView engine={engine} keymap={keymap} shortcutEnabled={shortcutEnabled} editable />
    </div>
  );
}

function BarsTab({ engine }: { engine: Engine }) {
  const { barLayout, selectedBar, setSelectedBar, patch } = engine;
  const selected = selectedBar !== null ? barLayout[selectedBar] : undefined;

  function move(changes: Partial<{ x: number; y: number; z: number; rotation: number }>) {
    if (selectedBar === null || !selected) return;
    const next = { ...selected, ...changes };
    engine.moveBar(selectedBar, next.x, next.y, next.z, next.rotation);
  }

  return (
    <>
      <Panel id="objects.outliner" title="Bars" badge={`${barLayout.length}`}>
        <ul className="cue-editor-list outliner-list">
          {barLayout.map((pos, index) => (
            <li key={index} className={index === selectedBar ? "outliner-row selected" : "outliner-row"} onClick={() => setSelectedBar(index)}>
              <span className="cue-editor-name">Bar {index + 1}</span>
              <span className="cue-editor-meta">
                {pos.y > 0.001 ? `stacked +${pos.y.toFixed(2)}m` : "on stand"}
                {pos.reversed && " · reversed"}
              </span>
              <button
                className="outliner-remove"
                title={`Remove bar ${index + 1}`}
                disabled={barLayout.length <= 1}
                onClick={(e) => {
                  e.stopPropagation();
                  engine.removeBar(index);
                }}
              >
                ✕
              </button>
            </li>
          ))}
        </ul>
        <div className="outliner-actions">
          <button className="btn" onClick={engine.addBar}>
            + Add bar
          </button>
        </div>
        <p className="hint">Click a bar to select it, in this list or in the view. Drag it in the view to place it.</p>
      </Panel>

      {selectedBar !== null && selected && (
        <Panel id="objects.properties" title={`Bar ${selectedBar + 1}`}>
          <div className="object-properties-scroll">
            <div className="object-properties">
              <label className="object-property">
                <span>X (m)</span>
                <input type="number" step={0.05} value={selected.x} onChange={(e) => move({ x: Number(e.currentTarget.value) })} />
              </label>
              <label className="object-property">
                <span>Z (m)</span>
                <input type="number" step={0.05} value={selected.z} onChange={(e) => move({ z: Number(e.currentTarget.value) })} />
              </label>
              <label className="object-property">
                <span>Height / stack (m)</span>
                <input type="number" step={0.05} min={0} value={selected.y} onChange={(e) => move({ y: Number(e.currentTarget.value) })} />
              </label>
              <label className="object-property">
                <span>Rotation (°)</span>
                <input
                  type="number"
                  step={5}
                  value={Math.round((selected.rotation * 180) / Math.PI)}
                  onChange={(e) => move({ rotation: (Number(e.currentTarget.value) * Math.PI) / 180 })}
                />
              </label>
              <label className="object-property">
                <span>Fed from the top</span>
                <input type="checkbox" checked={selected.reversed} onChange={(e) => engine.setBarReversed(selectedBar, e.currentTarget.checked)} />
              </label>
            </div>
          </div>
          <p className="hint">Set Height to another bar's length (e.g. 1m) to stack it on top: same X and Z as the bar underneath.</p>
        </Panel>
      )}

      {patch && barLayout.length > 0 && (
        <PixelTestPanel
          barCount={barLayout.length}
          pixelsPerBar={patch.pixels_per_bar}
          bar={Math.min(selectedBar ?? 0, barLayout.length - 1)}
          onSelectBar={setSelectedBar}
          reversed={barLayout[Math.min(selectedBar ?? 0, barLayout.length - 1)].reversed}
          onReversedChange={engine.setBarReversed}
        />
      )}
    </>
  );
}

function OutputTab({ engine }: { engine: Engine }) {
  const { mode, protocol, targetIp, patch, networkError, diagnostics } = engine;
  return (
    <>
      <Panel id="network.output" title="Output">
        <div className="effect-picker">
          <select value={protocol} onChange={(e) => engine.setProtocol(e.currentTarget.value as "artnet" | "sacn")} disabled={mode !== "simulation"}>
            <option value="artnet">Art-Net</option>
            <option value="sacn">sACN</option>
          </select>
          <input value={targetIp} onChange={(e) => engine.setTargetIp(e.currentTarget.value)} placeholder="Target IP" disabled={mode !== "simulation"} />
          {mode === "simulation" && (
            <button className="btn btn-primary" onClick={engine.arm}>
              Arm
            </button>
          )}
          {mode === "armed" && (
            <button className="btn btn-danger" onClick={engine.goLive}>
              Go Live
            </button>
          )}
          {mode !== "simulation" && (
            <button className="btn" onClick={engine.disarm}>
              Disarm
            </button>
          )}
        </div>
        {patch && (
          <div className="patch-settings">
            <label>
              Pixels per bar
              <CommitNumberInput value={patch.pixels_per_bar} min={1} max={1000} disabled={mode !== "simulation"} onCommit={engine.setPixelsPerBar} />
            </label>
            <label>
              First universe
              <CommitNumberInput value={patch.first_universe} min={0} max={32767} disabled={mode !== "simulation"} onCommit={engine.setFirstUniverse} />
            </label>
            <p className="hint">
              {patch.universe_count === 1
                ? `Sends on universe ${patch.first_universe}.`
                : `Sends on universes ${patch.first_universe}–${patch.first_universe + patch.universe_count - 1}.`}{" "}
              Many Art-Net nodes count from 0 even when their screen starts at 1.
            </p>
          </div>
        )}
        {networkError.length > 0 && (
          <ul className="preflight-errors">
            {networkError.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        )}
      </Panel>

      {mode !== "simulation" && diagnostics && (
        <Panel id="network.monitoring" title="Monitoring">
          <div className="status-bar">
            <span>PROTOCOL {protocol === "artnet" ? "Art-Net" : "sACN"}</span>
            <span>OUTPUT FPS {diagnostics.output_fps.toFixed(1)}</span>
            <span>FRAME TIME {diagnostics.frame_time_ms.toFixed(2)} ms</span>
            <span>ERRORS {diagnostics.output_errors}</span>
          </div>
          {diagnostics.last_error && <p className="preflight-errors">{diagnostics.last_error}</p>}
        </Panel>
      )}

      <CalibrationPanel />
    </>
  );
}

function ControlTab({ engine }: { engine: Engine }) {
  const { oscPort, diagnostics } = engine;
  const [bindings, setBindings] = useState<SceneBinding[]>([]);
  const [sequenceNames, setSequenceNames] = useState<string[]>([]);

  // The sequence list can change on the Create page, so it is re-read.
  useEffect(() => {
    (async () => {
      const [saved, sequences] = await Promise.all([
        invoke<SceneBinding[]>("get_scene_bindings"),
        invoke<{ name: string }[]>("get_sequences"),
      ]);
      setBindings(saved);
      setSequenceNames(sequences.map((s) => s.name));
    })();
  }, [engine.libraryVersion]);

  async function save(next: SceneBinding[]) {
    setBindings(next);
    await invoke("set_scene_bindings", { bindings: next });
  }

  return (
    <>
      <Panel id="network.osc" title="External control (OSC)">
        <p className="hint">Listening on UDP port {oscPort ?? "..."} — always on, works from Stream Deck, TouchOSC, or any OSC sender.</p>
        {diagnostics && (
          <div className="status-bar">
            <span className={diagnostics.osc_listening ? "osc-live" : "osc-down"}>{diagnostics.osc_listening ? "● LISTENING" : "● PORT UNAVAILABLE"}</span>
            <span>MESSAGES {diagnostics.osc_messages}</span>
            <span>LAST {diagnostics.osc_last_message ?? "—"}</span>
          </div>
        )}
        {diagnostics?.osc_error && (
          <p className="preflight-errors">
            {diagnostics.osc_error} — another program is holding the port, or a previous run has not let go yet. Retrying every 3 seconds.
          </p>
        )}
        <ul className="osc-address-list">
          <li>
            <code>/cue/go</code> <span>int index</span> — jump to a cue
          </li>
          <li>
            <code>/cue/next</code> — GO: the next cue, or the next step of a sequence waiting for it
          </li>
          <li>
            <code>/scene</code> <span>string name</span> — the cue that answers this OBS scene, else the sequence or cue of that name
          </li>
          <li>
            <code>/scene/&lt;name&gt;</code> — same, for tools that put the name in the address (underscores become spaces)
          </li>
          <li>
            <code>/sequence</code> <span>string name</span> — play a sequence by name
          </li>
          <li>
            <code>/sequence/stop</code> — stop the running sequence, leaving its look up
          </li>
          <li>
            <code>/blackout</code> <span>0 or 1</span> — toggle blackout
          </li>
          <li>
            <code>/master</code> <span>float 0.0-1.0</span> — set master intensity
          </li>
        </ul>
        <p className="hint">
          Using the <strong>OSC for OBS</strong> plugin: set its target port to {oscPort ?? 9000}, its prefix to <code>/scene/</code>, and its suffix
          to empty.
        </p>
        <p className="hint">
          No plugin? Run <code>scripts/obs_to_osc_bridge.py</code> alongside OBS instead — it forwards scene changes as <code>/scene "name"</code>.
        </p>
      </Panel>

      <Panel id="network.scenes" title="OBS scenes" badge={`${bindings.length}`}>
        <p className="hint">
          Only needed when the names differ: an OBS scene with no entry here already starts the cue — or the sequence — that shares its name.
          Entries here become cues the next time the show opens.
        </p>
        <ul className="cue-editor-list">
          {bindings.map((binding, index) => (
            <li key={index}>
              <input
                value={binding.scene}
                placeholder="OBS scene name"
                onChange={(e) => save(bindings.map((b, i) => (i === index ? { ...b, scene: e.currentTarget.value } : b)))}
              />
              <span className="binding-arrow">→</span>
              <select value={binding.sequence} onChange={(e) => save(bindings.map((b, i) => (i === index ? { ...b, sequence: e.currentTarget.value } : b)))}>
                {!sequenceNames.includes(binding.sequence) && <option value={binding.sequence}>{binding.sequence}</option>}
                {sequenceNames.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
              <div className="cue-row-buttons">
                <button onClick={() => save(bindings.filter((_, i) => i !== index))}>Delete</button>
              </div>
            </li>
          ))}
        </ul>
        <button onClick={() => save([...bindings, { scene: "", sequence: sequenceNames[0] ?? "" }])} disabled={sequenceNames.length === 0}>
          Add scene binding
        </button>
        {sequenceNames.length === 0 && <p className="hint">Create a sequence on the Create page first.</p>}
      </Panel>
    </>
  );
}
