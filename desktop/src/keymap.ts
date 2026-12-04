// User-configurable keyboard shortcuts. Persisted to localStorage (per-viewer
// preference, not part of the show file — docs section 100: application
// settings are separate from the project).

export interface Keymap {
  nextCue: string;
  toggleBlackout: string;
  rotateCameraLeft: string;
  rotateCameraRight: string;
  rotateCameraUp: string;
  rotateCameraDown: string;
}

export const DEFAULT_KEYMAP: Keymap = {
  nextCue: "Space",
  toggleBlackout: "KeyB",
  rotateCameraLeft: "ArrowLeft",
  rotateCameraRight: "ArrowRight",
  rotateCameraUp: "ArrowUp",
  rotateCameraDown: "ArrowDown",
};

const STORAGE_KEY = "kiwi-light.keymap";

export function loadKeymap(): Keymap {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_KEYMAP };
    const parsed = JSON.parse(raw);
    return { ...DEFAULT_KEYMAP, ...parsed };
  } catch {
    return { ...DEFAULT_KEYMAP };
  }
}

export function saveKeymap(keymap: Keymap) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(keymap));
  } catch {
    // Best-effort only — a private/blocked storage context shouldn't crash the app.
  }
}

// Turns a KeyboardEvent.code into a short label, e.g. "Space" -> "Space",
// "KeyB" -> "B", "Digit1" -> "1", "ArrowLeft" -> "Left".
export function formatKeyCode(code: string): string {
  if (code.startsWith("Key")) return code.slice(3);
  if (code.startsWith("Digit")) return code.slice(5);
  if (code.startsWith("Arrow")) return code.slice(5);
  return code;
}

export const KEYMAP_ACTIONS: Array<{ key: keyof Keymap; label: string; description: string }> = [
  { key: "nextCue", label: "Next step", description: "Moves a sequence on when one of its steps waits for it." },
  { key: "toggleBlackout", label: "Toggle blackout", description: "Instantly cut all output, or restore it." },
  { key: "rotateCameraLeft", label: "Rotate camera left", description: "Orbit the 3D viewport camera left, around the rig." },
  { key: "rotateCameraRight", label: "Rotate camera right", description: "Orbit the 3D viewport camera right, around the rig." },
  { key: "rotateCameraUp", label: "Rotate camera up", description: "Orbit the 3D viewport camera upward, over the rig." },
  { key: "rotateCameraDown", label: "Rotate camera down", description: "Orbit the 3D viewport camera downward, under the rig." },
];

// Two more shortcuts exist but use a fixed key that can't be rebound (a
// single digit or letter wouldn't make sense to reassign individually) —
// they still get their own enable/disable toggle in Settings, just no
// rebind button.
export type FixedShortcutId = "cueJumpDigits" | "rotateSelectedObject";

export const FIXED_SHORTCUT_ACTIONS: Array<{
  key: FixedShortcutId;
  label: string;
  description: string;
  keyLabel: string;
}> = [
  {
    key: "cueJumpDigits",
    label: "Jump to cue",
    description: "Number keys 1-9 jump straight to the cue at that position in the list.",
    keyLabel: "1-9",
  },
  {
    key: "rotateSelectedObject",
    label: "Rotate selected (3D)",
    description: "A/E rotate the selected bar or prop in the 3D viewport by 30° steps.",
    keyLabel: "A / E",
  },
];

export type ShortcutId = keyof Keymap | FixedShortcutId;
export type ShortcutEnabledMap = Record<ShortcutId, boolean>;

export const DEFAULT_SHORTCUT_ENABLED: ShortcutEnabledMap = {
  nextCue: true,
  toggleBlackout: true,
  rotateCameraLeft: true,
  rotateCameraRight: true,
  rotateCameraUp: true,
  rotateCameraDown: true,
  cueJumpDigits: true,
  rotateSelectedObject: true,
};

const ENABLED_STORAGE_KEY = "kiwi-light.shortcutEnabled";

export function loadShortcutEnabled(): ShortcutEnabledMap {
  try {
    const raw = localStorage.getItem(ENABLED_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_SHORTCUT_ENABLED };
    const parsed = JSON.parse(raw);
    return { ...DEFAULT_SHORTCUT_ENABLED, ...parsed };
  } catch {
    return { ...DEFAULT_SHORTCUT_ENABLED };
  }
}

export function saveShortcutEnabled(map: ShortcutEnabledMap) {
  try {
    localStorage.setItem(ENABLED_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // Best-effort only.
  }
}
