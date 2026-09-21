import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import Panel from "./Panel";

type Cue = { name: string };
type Preset = { name: string };
type Sequence = { name: string };

type ImportReport = {
  cues: number;
  presets: number;
  sequences: number;
  /// Names that were already taken and came in numbered, as "old -> new".
  renamed: string[];
};

const BUNDLE_FILTER = { name: "Kiwi Light looks", extensions: ["kiwilooks", "json"] };
const SHOW_FILTER = { name: "Kiwi Light show", extensions: ["lighting"] };

interface Props {
  /// Bumped by the parent whenever a preset changes elsewhere; also used here
  /// to tell the parent everything has moved under it after an import.
  presetsVersion: number;
  onChanged: () => void;
}

/// Picking things out of a list, by index.
function useSelection() {
  const [selected, setSelected] = useState<Set<number>>(new Set());
  function toggle(index: number) {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(index)) next.delete(index);
      else next.add(index);
      return next;
    });
  }
  return { selected, toggle, clear: () => setSelected(new Set()), all: (n: number) => setSelected(new Set(Array.from({ length: n }, (_, i) => i))) };
}

/// Moving work between machines.
///
/// Two different jobs sit here, and they are kept apart on purpose. Sharing a
/// few looks is the everyday one and it only ever *adds* to the show. Opening
/// a whole show file replaces the console's patch, rig and everything on it,
/// which is not something to discover by accident, so it lives under its own
/// heading with a confirmation.
export default function ShowFiles({ presetsVersion, onChanged }: Props) {
  const [cues, setCues] = useState<Cue[]>([]);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [sequences, setSequences] = useState<Sequence[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const cueSelection = useSelection();
  const presetSelection = useSelection();
  const sequenceSelection = useSelection();

  async function refresh() {
    setCues(await invoke<Cue[]>("get_cues_detailed"));
    setPresets(await invoke<Preset[]>("get_presets_detailed"));
    setSequences(await invoke<Sequence[]>("get_sequences"));
  }

  useEffect(() => {
    refresh();
  }, [presetsVersion]);

  const chosen = cueSelection.selected.size + presetSelection.selected.size + sequenceSelection.selected.size;

  async function exportSelection() {
    setError(null);
    setNotice(null);
    const path = await save({ title: "Export looks", defaultPath: "looks.kiwilooks", filters: [BUNDLE_FILTER] });
    if (!path) return;
    try {
      await invoke("export_bundle_file", {
        path,
        name: "Kiwi Light looks",
        cues: [...cueSelection.selected],
        presets: [...presetSelection.selected],
        sequences: [...sequenceSelection.selected],
      });
      setNotice(`Exported ${chosen} item${chosen === 1 ? "" : "s"}.`);
    } catch (e) {
      setError(String(e));
    }
  }

  async function importFile() {
    setError(null);
    setNotice(null);
    const path = await open({ title: "Import looks", multiple: false, filters: [BUNDLE_FILTER, SHOW_FILTER] });
    if (typeof path !== "string") return;
    try {
      const report = await invoke<ImportReport>("import_bundle_file", { path });
      const parts = [
        report.cues && `${report.cues} cue${report.cues === 1 ? "" : "s"}`,
        report.presets && `${report.presets} preset${report.presets === 1 ? "" : "s"}`,
        report.sequences && `${report.sequences} sequence${report.sequences === 1 ? "" : "s"}`,
      ].filter(Boolean);
      const renamed = report.renamed.length ? ` Renamed to avoid clashes: ${report.renamed.join(", ")}.` : "";
      setNotice(parts.length ? `Added ${parts.join(", ")}.${renamed}` : "That file held nothing to import.");
      await refresh();
      onChanged();
    } catch (e) {
      setError(String(e));
    }
  }

  async function exportWholeShow() {
    setError(null);
    setNotice(null);
    const path = await save({ title: "Save a copy of the show", defaultPath: "show.lighting", filters: [SHOW_FILTER] });
    if (!path) return;
    try {
      await invoke("export_show_file", { path, name: "Kiwi Light show" });
      setNotice("Saved a copy of the whole show.");
    } catch (e) {
      setError(String(e));
    }
  }

  async function openWholeShow() {
    setError(null);
    setNotice(null);
    const path = await open({ title: "Open a show", multiple: false, filters: [SHOW_FILTER] });
    if (typeof path !== "string") return;
    if (!window.confirm("Opening a show replaces the patch, the bar layout, every cue, preset and sequence on this console. Continue?")) return;
    try {
      await invoke("open_show_file", { path });
      setNotice("Show opened. This console now holds what was in that file.");
      await refresh();
      onChanged();
    } catch (e) {
      setError(String(e));
    }
  }

  function list(
    title: string,
    items: { name: string }[],
    selection: ReturnType<typeof useSelection>,
    empty: string,
  ) {
    return (
      <div className="export-group">
        <div className="export-group-head">
          <span className="category-label">
            {title} ({selection.selected.size}/{items.length})
          </span>
          <div className="cue-row-buttons">
            <button type="button" onClick={() => selection.all(items.length)} disabled={items.length === 0}>
              All
            </button>
            <button type="button" onClick={selection.clear} disabled={selection.selected.size === 0}>
              None
            </button>
          </div>
        </div>
        {items.length === 0 ? (
          <p className="hint">{empty}</p>
        ) : (
          <ul className="cue-editor-list export-list">
            {items.map((item, index) => (
              <li key={index} className={selection.selected.has(index) ? "selected" : ""}>
                <label className="export-row">
                  <input type="checkbox" checked={selection.selected.has(index)} onChange={() => selection.toggle(index)} />
                  <span className="cue-editor-name">{item.name}</span>
                </label>
              </li>
            ))}
          </ul>
        )}
      </div>
    );
  }

  return (
    <>
      <Panel id="files.share" title="Share looks" badge={chosen ? `${chosen}` : undefined}>
        <p className="hint">
          Tick what you want to take with you and export it to a file. Importing one only ever <strong>adds</strong> to
          this show — nothing here is replaced, and a name already taken comes in numbered.
        </p>

        {list("Cues", cues, cueSelection, "No cues yet.")}
        {list("Presets", presets, presetSelection, "No saved presets yet.")}
        {list("Sequences", sequences, sequenceSelection, "No sequences yet.")}

        <div className="effect-picker">
          <button className="btn-primary" onClick={exportSelection} disabled={chosen === 0}>
            Export {chosen > 0 ? `${chosen} selected` : "selection"}…
          </button>
          <button onClick={importFile}>Import a file…</button>
        </div>

        {notice && <p className="hint preset-saved">{notice}</p>}
        {error && <p className="hint error-text">{error}</p>}
      </Panel>

      <Panel id="files.show" title="The whole show">
        <p className="hint">
          A show file carries everything: the patch, where every bar sits, and all the cues, presets and sequences.
          Use it for a backup, or to carry a rig to another machine.
        </p>
        <div className="effect-picker">
          <button onClick={exportWholeShow}>Save a copy…</button>
          <button className="btn-danger" onClick={openWholeShow}>
            Open a show…
          </button>
        </div>
        <p className="hint">
          Opening one replaces what is on this console. The file is copied in rather than followed, so the console
          keeps saving to its own show afterwards.
        </p>
      </Panel>
    </>
  );
}
