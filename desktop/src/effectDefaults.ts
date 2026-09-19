// Mirrors the defaults in crates/lighting-engine/src/effect_spec.rs, so any
// editor (cues, presets) can show real, working starting values instead of an
// empty `{}` when an effect type is first selected.
export const DEFAULT_PARAMS: Record<string, Record<string, unknown>> = {
  solid: { color: { r: 0, g: 120, b: 255, w: 0 } },
  fade: { from: { r: 0, g: 0, b: 0, w: 0 }, to: { r: 255, g: 0, b: 80, w: 0 }, duration: 3.0 },
  pulse: { color: { r: 200, g: 0, b: 0, w: 0 }, speed: 0.5 },
  gradient: { start: { r: 255, g: 0, b: 0, w: 0 }, end: { r: 0, g: 0, b: 255, w: 0 } },
  strobe: { color: { r: 255, g: 255, b: 255, w: 255 }, frequency: 5.0, duty_cycle: 0.3 },
  flash: { color: { r: 255, g: 255, b: 255, w: 255 }, duration: 0.2 },
  wave: { color: { r: 0, g: 80, b: 255, w: 20 }, speed: 0.3, width: 0.15, tail: 0.35, direction: "left_to_right", intensity: 1.0 },
  chase: { color: { r: 255, g: 120, b: 0, w: 0 }, background: { r: 0, g: 0, b: 0, w: 0 }, speed: 15.0, size: 5, direction: "left_to_right" },
  sparkle: { color: { r: 255, g: 255, b: 255, w: 255 }, density: 0.15 },
  fire: { height: 0.75, turbulence: 0.6, speed: 2.5 },
  rainbow: { speed: 0.2, spread: 1.0, intensity: 1.0 },
  wipe: { color: { r: 255, g: 255, b: 255, w: 255 }, background: { r: 0, g: 0, b: 0, w: 0 }, speed: 0.5, direction: "left_to_right" },
  random: { speed: 2.0 },
  breath: { color: { r: 0, g: 120, b: 255, w: 0 }, speed: 0.3 },
  mirror: { color: { r: 0, g: 200, b: 255, w: 0 }, speed: 0.3, width: 0.1 },
  center_out: { color: { r: 255, g: 255, b: 255, w: 0 }, speed: 0.5, width: 0.1 },
  outside_in: { color: { r: 255, g: 255, b: 255, w: 0 }, speed: 0.5, width: 0.1 },
  alternate: { color_a: { r: 255, g: 0, b: 0, w: 0 }, color_b: { r: 0, g: 0, b: 255, w: 0 }, speed: 1.0, group_size: 5 },
  plasma: { speed: 0.5, scale: 3.0, intensity: 1.0 },
  comet: { color: { r: 255, g: 200, b: 0, w: 0 }, background: { r: 0, g: 0, b: 0, w: 0 }, speed: 0.4, tail: 0.2, direction: "left_to_right" },
  water: { speed: 0.5, choppiness: 0.4, intensity: 1.0 },
  lava: { speed: 0.2, crust: 0.55, intensity: 1.0 },
  aurora: { speed: 0.15, scale: 2.0 },
  lightning: { color: { r: 220, g: 220, b: 255, w: 255 }, strike_chance: 0.08, decay: 8.0 },
  embers: { density: 0.15, speed: 1.0 },
  rain: { density: 0.15, speed: 3.0 },
  ripple: { color: { r: 80, g: 180, b: 255, w: 60 }, period: 3.0, frequency: 8.0, speed: 6.0 },
  wind: { color: { r: 220, g: 230, b: 210, w: 0 }, speed: 0.4, width: 0.3, gustiness: 0.6 },
  leaves: { density: 0.12, speed: 1.0, direction: "left_to_right" },
  circle: { color: { r: 0, g: 180, b: 255, w: 40 }, speed: 0.4, width: 0.15, intensity: 1.0 },
};

// Parameter keys whose value is a closed set of string choices, for building
// a <select> instead of a free-text input in a code-free editor.
export const ENUM_PARAMS: Record<string, string[]> = {
  direction: ["left_to_right", "right_to_left"],
};

// Slider bounds by param key, since the same name (e.g. "speed") means a
// similar range across most effects. Falls back to a generic 0..5 range.
export const RANGE_HINTS: Record<string, { min: number; max: number; step: number }> = {
  speed: { min: -10, max: 10, step: 0.05 },
  width: { min: 0, max: 1, step: 0.01 },
  tail: { min: 0, max: 1, step: 0.01 },
  intensity: { min: 0, max: 1, step: 0.01 },
  density: { min: 0, max: 1, step: 0.01 },
  turbulence: { min: 0, max: 2, step: 0.01 },
  height: { min: 0, max: 1, step: 0.01 },
  crust: { min: 0, max: 1, step: 0.01 },
  choppiness: { min: 0, max: 1, step: 0.01 },
  scale: { min: 0, max: 10, step: 0.1 },
  spread: { min: 0, max: 5, step: 0.1 },
  frequency: { min: 0, max: 20, step: 0.1 },
  duty_cycle: { min: 0, max: 1, step: 0.01 },
  decay: { min: 0, max: 20, step: 0.1 },
  strike_chance: { min: 0, max: 1, step: 0.01 },
  gustiness: { min: 0, max: 1, step: 0.01 },
  period: { min: 0.1, max: 10, step: 0.1 },
  duration: { min: 0, max: 10, step: 0.1 },
  group_size: { min: 1, max: 60, step: 1 },
  size: { min: 1, max: 60, step: 1 },
};

export function rangeFor(key: string): { min: number; max: number; step: number } {
  return RANGE_HINTS[key] ?? { min: 0, max: 5, step: 0.1 };
}

export function paramsTemplateFor(effect: string): string {
  return JSON.stringify(DEFAULT_PARAMS[effect] ?? {}, null, 2);
}

export function defaultParamsFor(effect: string): Record<string, unknown> {
  return structuredClone(DEFAULT_PARAMS[effect] ?? {});
}
