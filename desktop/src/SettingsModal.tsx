import { useEffect, useRef, useState } from "react";
import {
  DEFAULT_KEYMAP,
  DEFAULT_SHORTCUT_ENABLED,
  FIXED_SHORTCUT_ACTIONS,
  formatKeyCode,
  KEYMAP_ACTIONS,
  Keymap,
  ShortcutEnabledMap,
} from "./keymap";

interface Props {
  /// Which build is running, for the About block. Null until it has been read.
  version: { version: string; built_at: string; commit: string } | null;
  keymap: Keymap;
  onChangeKeymap: (next: Keymap) => void;
  shortcutEnabled: ShortcutEnabledMap;
  onChangeShortcutEnabled: (next: ShortcutEnabledMap) => void;
  onClose: () => void;
}

// A settings dialog for app-level (not project-level) preferences — keyboard
// shortcuts — modeled after VS Code's Keyboard Shortcuts editor: a list of
// actions, each with its current binding, a one-click rebind, and its own
// enable/disable toggle (no single master switch — every shortcut is
// independent, since disabling one shouldn't silently take another with it).
export default function SettingsModal({
  version,
  keymap,
  onChangeKeymap,
  shortcutEnabled,
  onChangeShortcutEnabled,
  onClose,
}: Props) {
  const [listening, setListening] = useState<keyof Keymap | null>(null);
  const [conflict, setConflict] = useState<string | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    dialogRef.current?.focus();
  }, []);

  function startListening(action: keyof Keymap) {
    setConflict(null);
    setListening(action);
  }

  function handleKeyDown(event: React.KeyboardEvent) {
    if (!listening) {
      if (event.key === "Escape") onClose();
      return;
    }

    event.preventDefault();
    event.stopPropagation();

    if (event.code === "Escape") {
      setListening(null);
      return;
    }

    const takenBy = KEYMAP_ACTIONS.find((a) => a.key !== listening && keymap[a.key] === event.code);
    if (takenBy) {
      setConflict(`"${formatKeyCode(event.code)}" is already used by "${takenBy.label}".`);
      setListening(null);
      return;
    }

    onChangeKeymap({ ...keymap, [listening]: event.code });
    setListening(null);
  }

  function resetOne(action: keyof Keymap) {
    onChangeKeymap({ ...keymap, [action]: DEFAULT_KEYMAP[action] });
  }

  function toggle(action: keyof ShortcutEnabledMap) {
    onChangeShortcutEnabled({ ...shortcutEnabled, [action]: !shortcutEnabled[action] });
  }

  function resetAll() {
    onChangeKeymap({ ...DEFAULT_KEYMAP });
    onChangeShortcutEnabled({ ...DEFAULT_SHORTCUT_ENABLED });
    setConflict(null);
  }

  return (
    <div className="modal-overlay" onMouseDown={onClose}>
      <div
        className="modal"
        ref={dialogRef}
        tabIndex={-1}
        onMouseDown={(e) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        <div className="modal-header">
          <span>SETTINGS</span>
          <button className="modal-close" onClick={onClose} title="Close">
            ✕
          </button>
        </div>

        <div className="modal-body">
          <h3>Keyboard Shortcuts</h3>
          <p className="hint">Each shortcut has its own on/off switch — turning one off doesn't affect the others.</p>

          <div className="keymap-list">
            {KEYMAP_ACTIONS.map(({ key, label, description }) => (
              <div key={key} className={shortcutEnabled[key] ? "keymap-row" : "keymap-row keymap-row-disabled"}>
                <input
                  type="checkbox"
                  className="keymap-toggle"
                  checked={shortcutEnabled[key]}
                  onChange={() => toggle(key)}
                  title={shortcutEnabled[key] ? "Enabled" : "Disabled"}
                />
                <div className="keymap-label-block">
                  <span className="keymap-label">{label}</span>
                  <span className="keymap-description">{description}</span>
                </div>
                <div className="keymap-control">
                  <button
                    className={listening === key ? "keybind-btn listening" : "keybind-btn"}
                    onClick={() => startListening(key)}
                  >
                    {listening === key ? "Press a key…" : formatKeyCode(keymap[key])}
                  </button>
                  <button className="params-reset" title="Reset to default" onClick={() => resetOne(key)}>
                    ↺
                  </button>
                </div>
              </div>
            ))}

            {FIXED_SHORTCUT_ACTIONS.map(({ key, label, description, keyLabel }) => (
              <div key={key} className={shortcutEnabled[key] ? "keymap-row" : "keymap-row keymap-row-disabled"}>
                <input
                  type="checkbox"
                  className="keymap-toggle"
                  checked={shortcutEnabled[key]}
                  onChange={() => toggle(key)}
                  title={shortcutEnabled[key] ? "Enabled" : "Disabled"}
                />
                <div className="keymap-label-block">
                  <span className="keymap-label">{label}</span>
                  <span className="keymap-description">{description}</span>
                </div>
                <div className="keymap-control">
                  <span className="keybind-btn keybind-fixed">{keyLabel}</span>
                </div>
              </div>
            ))}
          </div>

          {conflict && <p className="preflight-errors">{conflict}</p>}

          <div className="modal-actions">
            <button className="btn" onClick={resetAll}>
              Reset all to defaults
            </button>
          </div>

          <h3>About this build</h3>
          <p className="hint">
            Two copies can carry the same version number, so the build date and the commit are what tell them apart
            when you are asking which machine has which fix.
          </p>
          <div className="about-build">
            <span>Version</span>
            <span className="about-value">{version ? version.version : "…"}</span>
            <span>Built</span>
            <span className="about-value">{version ? `${version.built_at} UTC` : "…"}</span>
            <span>Commit</span>
            <span className="about-value">
              {version ? version.commit : "…"}
              {version?.commit.endsWith("+") && <span className="hint"> — built with uncommitted changes</span>}
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
