// Mirrors crates/lighting-engine/src/effect_spec.rs: the set of effects, their
// default parameters, and (below) the metadata that turns a raw params object
// into a real editor — categories, human labels, descriptions, units and
// slider ranges — instead of a flat list of effect names and a bag of numbers.
//
// Every default here must match the one `build_effect` falls back to, or the
// editor will show a value the engine is not actually using.

export type EffectCategory = "Fill" | "Transform" | "Static" | "Transition" | "Rhythm" | "Movement" | "Energy" | "Color" | "Organic" | "Composite";

export const CATEGORY_ORDER: EffectCategory[] = ["Fill", "Static", "Transition", "Rhythm", "Movement", "Energy", "Color", "Organic", "Composite"];

export const CATEGORY_DESCRIPTIONS: Record<EffectCategory, string> = {
  Fill: "A part of the rig filled — a band, a round, the ground under a line of hills. Paint it with a colour, stack it with a Mix.",
  Transform: "Takes a whole look, plugged into its Look input, and changes it: moves it, cuts its dim light away, turns it down.",
  Static: "No motion — a fixed color or gradient. Backgrounds and safe defaults.",
  Composite: "Effects built from other effects — several playing at once.",
  Transition: "Plays once and stops — for moving between two states, not for looping.",
  Rhythm: "Loops forever, modulating one color's brightness up and down.",
  Movement: "Bands and shapes that travel along the bar, or across the bars.",
  Energy: "Sharp, high-impact hits — strobes, flashes, sparkle, lightning.",
  Color: "Whole-bar color treatments.",
  Organic: "Simulated natural textures — fire, water, wind, weather.",
};

const BLACK = { r: 0, g: 0, b: 0, w: 0 };
/// A shape's light until a colour paints it. Parts meant to be dimmer than
/// the rest — a flame's embers, a trail — are greys.
const WHITE = { r: 255, g: 255, b: 255, w: 0 };
const grey = (level: number) => ({ r: level, g: level, b: level, w: 0 });

/// One stroke of the default layer stack: a Line of `shape`, placed and turned
/// on its own. Written as a helper so the three only differ by what actually
/// differs — color, place and how fast it turns.
function defaultShape(color: { r: number; g: number; b: number; w: number }, x: number, y: number, speed: number) {
  return {
    kind: "line",
    color,
    background: BLACK,
    points: 2,
    size: 0.22,
    thickness: 0.04,
    softness: 0.03,
    speed,
    rotation: 0.0,
    center_x: x,
    center_y: y,
    aspect: 1.0,
    intensity: 1.0,
  };
}

export const DEFAULT_PARAMS: Record<string, Record<string, unknown>> = {
  zone: { color: WHITE, background: BLACK, left: 0.0, right: 1.0, bottom: 0.0, top: 0.3, softness: 0.0, intensity: 1.0 },
  disc: { color: WHITE, background: BLACK, center_x: 0.5, center_y: 0.5, radius: 0.3, aspect: 1.0, softness: 0.02, intensity: 1.0 },
  horizon: { color: WHITE, background: BLACK, height: 0.15, hills: 0.25, hill_count: 1.5, scroll: 0.0, softness: 0.03, intensity: 1.0 },
  move: { offset_x: 0.0, offset_y: 0.0, scroll_x: 0.1, scroll_y: 0.0, wrap: true },
  levels: { black_point: 0.3, white_point: 0.7 },
  dim: { brightness: 0.5 },
  solid: { color: { r: 0, g: 120, b: 255, w: 0 }, intensity: 1.0 },
  gradient: {
    ramp: "bands",
    angle: 0,
    center_x: 0.5,
    center_y: 0.5,
    start: { r: 255, g: 0, b: 0, w: 0 },
    end: { r: 0, g: 0, b: 255, w: 0 },
    speed: 0.0,
    repeat: 1.0,
    offset: 0.0,
    ping_pong: false,
    intensity: 1.0,
  },
  noise: {
    low: BLACK,
    high: { r: 255, g: 255, b: 255, w: 0 },
    scale: 3.0,
    speed: 0.2,
    drift: 0.0,
    octaves: 3,
    contrast: 0.0,
    intensity: 1.0,
  },
  beam: {
    color: { r: 255, g: 255, b: 255, w: 0 },
    background: BLACK,
    angle: 0,
    width: 0.15,
    softness: 0.1,
    count: 1,
    speed: 0.3,
    offset: 0.0,
    ping_pong: false,
    intensity: 1.0,
  },
  orbit: {
    color: WHITE,
    background: BLACK,
    count: 1,
    radius: 0.3,
    size: 0.1,
    tail: 0.15,
    speed: 0.25,
    phase: 0.0,
    center_x: 0.5,
    center_y: 0.5,
    aspect: 1.0,
    intensity: 1.0,
  },
  spiral: {
    color: WHITE,
    background: BLACK,
    arms: 2,
    twist: 1.5,
    thickness: 0.3,
    softness: 0.15,
    speed: 0.15,
    center_x: 0.5,
    center_y: 0.5,
    aspect: 1.0,
    intensity: 1.0,
  },
  checker: {
    color_a: { r: 255, g: 255, b: 255, w: 0 },
    color_b: BLACK,
    columns: 4.0,
    rows: 4.0,
    angle: 0,
    speed_x: 0.0,
    speed_y: 0.5,
    softness: 0.0,
    intensity: 1.0,
  },
  fade: { from: BLACK, to: { r: 255, g: 0, b: 80, w: 0 }, duration: 3.0, easing: "smooth", delay: 0.0, intensity: 1.0 },
  pulse: { color: WHITE, background: BLACK, speed: 0.9, waveform: "sine", floor: 0.0, intensity: 1.0 },
  wave: {
    angle: 0,
    color: WHITE,
    background: BLACK,
    speed: 0.3,
    width: 0.15,
    tail: 0.35,
    count: 1,
    direction: "left_to_right",
    axis: "rig",
    stagger: 0.0,
    intensity: 1.0,
  },
  bounce: { angle: 0, color: WHITE, background: BLACK, speed: 0.5, width: 0.08, tail: 0.2, ease: 0.6, intensity: 1.0 },
  chase: {
    angle: 0,
    axis: "rig",
    stagger: 0.0,
    color: WHITE,
    background: BLACK,
    speed: 15.0,
    size: 5,
    count: 1,
    tail: 0.0,
    direction: "left_to_right",
    intensity: 1.0,
  },
  bar_chase: {
    color: WHITE,
    background: BLACK,
    speed: 2.0,
    size: 1,
    tail: 1.0,
    direction: "left_to_right",
    intensity: 1.0,
  },
  wipe: {
    color: { r: 255, g: 255, b: 255, w: 255 },
    background: BLACK,
    speed: 0.5,
    softness: 0.0,
    ping_pong: false,
    direction: "left_to_right",
    axis: "rig",
    intensity: 1.0,
  },
  mirror: { angle: 0, color: WHITE, background: BLACK, speed: 0.3, width: 0.1, additive: false, intensity: 1.0 },
  center_out: { angle: 0, color: WHITE, background: BLACK, speed: 0.5, width: 0.1, softness: 1.0, intensity: 1.0 },
  alternate: {
    color_a: WHITE,
    color_b: BLACK,
    speed: 1.0,
    group_size: 5,
    waveform: "square",
    intensity: 1.0,
  },
  comet: {
    angle: 0,
    color: WHITE,
    background: BLACK,
    speed: 0.4,
    tail: 0.2,
    count: 1,
    direction: "left_to_right",
    axis: "rig",
    stagger: 0.0,
    intensity: 1.0,
  },
  shape: {
    kind: "star",
    color: WHITE,
    background: BLACK,
    points: 6,
    size: 0.35,
    thickness: 0.05,
    softness: 0.04,
    speed: 0.15,
    rotation: 0.0,
    center_x: 0.5,
    center_y: 0.5,
    aspect: 1.0,
    intensity: 1.0,
  },
  layers: {
    background: BLACK,
    // Three strokes, each placed and turning on its own — the shortest way to
    // show what a stack is for. Every layer is an ordinary effect, so any of
    // them can be swapped for a fire, a wash or a sparkle.
    layers: [
      {
        effect: "shape",
        params: { ...defaultShape({ r: 255, g: 40, b: 120, w: 0 }, 0.3, 0.7, 0.12) },
        blend: "add",
        opacity: 1.0,
      },
      {
        effect: "shape",
        params: { ...defaultShape({ r: 40, g: 200, b: 255, w: 0 }, 0.5, 0.4, -0.18) },
        blend: "add",
        opacity: 1.0,
      },
      {
        effect: "shape",
        params: { ...defaultShape({ r: 255, g: 200, b: 60, w: 0 }, 0.7, 0.6, 0.09) },
        blend: "add",
        opacity: 1.0,
      },
    ],
  },
  circle: {
    color: WHITE,
    background: BLACK,
    center_x: 0.5,
    center_y: 0.5,
    speed: 0.4,
    rings_per_second: 0.5,
    width: 0.25,
    aspect: 1.0,
    intensity: 1.0,
  },
  meter: {
    color: grey(160),
    background: BLACK,
    tip: WHITE,
    level: 0.7,
    bounce: 0.15,
    speed: 0.8,
    waveform: "sine",
    intensity: 1.0,
  },
  equalizer: {
    color_a: grey(120),
    color_b: WHITE,
    peak_color: WHITE,
    background: BLACK,
    speed: 1.5,
    hold: 1.2,
    peak_fall: 0.5,
    floor: 0.1,
    intensity: 1.0,
  },
  charge: {
    duration: 5.0,
    color_a: grey(90),
    color_b: WHITE,
    flash_color: { r: 255, g: 255, b: 255, w: 255 },
    flash: 0.35,
    background: BLACK,
    shake: 0.25,
    acceleration: 1.8,
    intensity: 1.0,
  },
  shockwave: {
    angle: 0,
    color: { r: 255, g: 255, b: 255, w: 255 },
    background: BLACK,
    origin: 0.5,
    speed: 1.2,
    width: 0.08,
    decay: 1.5,
    compression: 0.7,
    bounces: 1,
    period: 2.0,
    intensity: 1.0,
  },
  fireworks: {
    rate: 1.2,
    sparks: 14,
    rise: 0.7,
    burst_height: 0.75,
    spread: 0.9,
    gravity: 1.2,
    life: 1.6,
    size: 1.2,
    color_a: WHITE,
    color_b: grey(170),
    trail_color: grey(150),
    background: BLACK,
    intensity: 1.0,
  },
  tesla: {
    color: grey(140),
    core_color: { r: 255, g: 255, b: 255, w: 255 },
    background: BLACK,
    rate: 2.0,
    life: 0.6,
    jitter: 0.35,
    thickness: 0.18,
    crackle: 0.5,
    intensity: 1.0,
  },
  glitch: {
    angle: 0,
    color_a: WHITE,
    color_b: grey(140),
    background: BLACK,
    rate: 12.0,
    amount: 0.5,
    tear: 0.25,
    split: 0.05,
    dropout: 0.08,
    bands: 8,
    intensity: 1.0,
  },
  matrix: {
    head_color: WHITE,
    trail_color: grey(120),
    background: BLACK,
    fall: 2.0,
    tail: 0.5,
    count: 2,
    flicker: 0.35,
    variance: 0.6,
    intensity: 1.0,
  },
  strobe: {
    color: { r: 255, g: 255, b: 255, w: 255 },
    background: BLACK,
    frequency: 5.0,
    duty_cycle: 0.3,
    decay: 0.0,
    intensity: 1.0,
  },
  flash: { color: { r: 255, g: 255, b: 255, w: 255 }, background: BLACK, duration: 0.2, decay: 0.0, intensity: 1.0 },
  sparkle: {
    color: { r: 255, g: 255, b: 255, w: 255 },
    background: BLACK,
    density: 0.15,
    speed: 20.0,
    decay: 0.0,
    hue_spread: 0.0,
    intensity: 1.0,
  },
  lightning: {
    color: { r: 255, g: 255, b: 255, w: 255 },
    background: BLACK,
    strike_chance: 0.08,
    decay: 8.0,
    spill: 0.0,
    intensity: 1.0,
  },
  rainbow: { angle: 0, speed: 0.2, spread: 1.0, offset: 0.0, saturation: 1.0, intensity: 1.0 },
  random: {
    speed: 2.0,
    color_a: { r: 255, g: 0, b: 0, w: 0 },
    color_b: { r: 0, g: 80, b: 255, w: 0 },
    blend: 0.0,
    intensity: 1.0,
  },
  fire: {
    background: BLACK,
    ember: grey(50),
    flame: grey(160),
    tip: WHITE,
    height: 0.75,
    turbulence: 0.6,
    speed: 2.5,
    lean: 0.0,
    intensity: 1.0,
  },
  water: {
    angle: 0,
    deep: { r: 0, g: 5, b: 20, w: 0 },
    surface: { r: 0, g: 90, b: 130, w: 0 },
    crest: { r: 210, g: 250, b: 255, w: 80 },
    spray: { r: 240, g: 250, b: 255, w: 100 },
    speed: 0.5,
    choppiness: 0.4,
    scale: 4.0,
    foam: 0.15,
    intensity: 1.0,
  },
  lava: {
    angle: 0,
    rock: { r: 25, g: 8, b: 5, w: 0 },
    glow: { r: 200, g: 40, b: 0, w: 0 },
    hot: { r: 255, g: 220, b: 90, w: 20 },
    speed: 0.2,
    crust: 0.55,
    scale: 3.0,
    softness: 0.0,
    intensity: 1.0,
  },
  aurora: {
    speed: 0.15,
    scale: 2.0,
    color_a: { r: 20, g: 230, b: 120, w: 0 },
    color_b: { r: 150, g: 60, b: 230, w: 0 },
    floor: 0.25,
    intensity: 1.0,
  },
  plasma: {
    angle: 0,
    speed: 0.5,
    scale: 3.0,
    color_a: { r: 255, g: 0, b: 120, w: 0 },
    color_b: { r: 0, g: 160, b: 255, w: 0 },
    complexity: 1.0,
    intensity: 1.0,
  },
  particles: {
    color: WHITE,
    background: BLACK,
    density: 0.15,
    speed: 3.0,
    scale: 10.0,
    tail: 0.0,
    intensity: 1.0,
  },
  ripple: {
    angle: 0,
    color: WHITE,
    background: BLACK,
    period: 3.0,
    frequency: 8.0,
    speed: 6.0,
    decay: 1.5,
    reach: 0.5,
    scatter: 1.0,
    intensity: 1.0,
  },
  wind: {
    angle: 0,
    color: WHITE,
    background: BLACK,
    speed: 0.4,
    width: 0.3,
    sway: 0.8,
    gustiness: 0.6,
    gust_rate: 0.4,
    count: 1,
    intensity: 1.0,
  },
  leaves: {
    color_a: grey(90),
    color_b: WHITE,
    density: 0.12,
    speed: 1.0,
    scale: 6.0,
    background: BLACK,
    direction: "left_to_right",
    intensity: 1.0,
  },
};

export interface EffectMeta {
  label: string;
  category: EffectCategory;
  description: string;
}

// One line per effect: what it actually looks like, so picking one doesn't
// require guessing from the name or trial-and-error preview clicks.
export const EFFECT_META: Record<string, EffectMeta> = {
  zone: {
    label: "Zone",
    category: "Fill",
    description: "A rectangle of the rig, filled: the lower third, the two outer bars, a band across the middle. Left, Right, Bottom and Top are fractions of the rig.",
  },
  disc: {
    label: "Disc",
    category: "Fill",
    description: "A filled round — a sun, a spot. Put its centre below the bars (Center Y under 0) with a big radius and it becomes a hill.",
  },
  horizon: {
    label: "Horizon",
    category: "Fill",
    description: "The ground under a rolling line of hills: everything below it is lit. Give it some Scroll and the landscape goes by.",
  },
  move: {
    label: "Move",
    category: "Transform",
    description: "Shifts the look plugged into it across or up the rig, or makes it travel with Scroll. With Wrap, what leaves one side comes back on the other.",
  },
  levels: {
    label: "Levels",
    category: "Transform",
    description: "Dimmer than Black point goes dark, brighter than White point goes full. Close together they make a threshold: a few clouds out of a noise, a hard edge out of a soft one.",
  },
  dim: {
    label: "Dim",
    category: "Transform",
    description: "Turns the whole look plugged into it down. Put a Wave on Brightness and it breathes.",
  },
  solid: { label: "Solid", category: "Static", description: "A single flat, unmoving color across every pixel. The default background layer." },
  gradient: {
    label: "Gradient",
    category: "Static",
    description:
      "A color ramp across the rig at any Angle — 90° runs it up the bars, so a bar gets a cool foot and a hot tip. Ramp swaps the straight bands for rings out of a point, or a sweep around one. Raise Repeat to tile it, and give it a Speed to travel.",
  },

  noise: {
    label: "Noise",
    category: "Organic",
    description:
      "A drifting field of cloud, as raw material. Fire, plasma and aurora each grow one inside themselves; this is the field on its own. Its real job is as a mask in a Layers stack — multiplied under anything, it gives a flat wash weather.",
  },
  beam: {
    label: "Beam",
    category: "Movement",
    description:
      "A bar of light crossing the rig at any Angle — diagonally, or falling down the bars. Wipe is an edge and Chase runs along the wire; this is the 2D one. As a mask it cuts a moving slice out of whatever is under it.",
  },
  orbit: {
    label: "Orbit",
    category: "Movement",
    description:
      "Lights going round a point, each trailing behind itself. Shape turns a figure about its center; this moves a thing along a path. Raise Count for several sharing the circle.",
  },
  spiral: {
    label: "Spiral",
    category: "Movement",
    description:
      "Arms winding out of a point and turning. Twist at 0 is a plain star; wind it up and the arms appear to travel outward forever while only ever rotating.",
  },
  checker: {
    label: "Checker",
    category: "Movement",
    description:
      "A grid of squares, on and off, at any angle — a gobo. Alternate cuts the rig into groups up each bar; this cuts it in both directions at once. Softness turns the hard edges into a weave.",
  },
  fade: {
    label: "Fade",
    category: "Transition",
    description:
      "Plays once: crossfades from one color to another, then holds. Use it to move between two states — not as a background loop.",
  },

  pulse: {
    label: "Pulse",
    category: "Rhythm",
    description:
      "Brightness rising and falling on a curve you pick. Sine is an even throb, Breath lingers at each end (this replaces the old Breath effect), Square is a hard on/off.",
  },
  meter: {
    label: "Meter",
    category: "Rhythm",
    description:
      "Fills every bar from its base up to a level, with a bright cap on top — a VU meter, a health bar, a countdown. Stacked bars fill as one tall column.",
  },

  equalizer: {
    label: "Equalizer",
    category: "Rhythm",
    description:
      "A spectrum wall: one bouncing bar per fixture, each with a cap that hangs at its recent peak then sinks. Convincing, but not synced — there is no audio input, the levels are simulated.",
  },
  charge: {
    label: "Charge Up",
    category: "Transition",
    description:
      "Plays once: the rig fills from the base, accelerating and trembling harder as it climbs, then whites out and drops to nothing. Set Duration to your countdown and it lands on zero.",
  },
  wave: {
    label: "Wave",
    category: "Movement",
    description:
      "Soft bands of color with fading tails sweep along the rig and wrap around. With Axis up each bar and Stagger raised, the bands climb the bars out of step and the rig ripples.",
  },
  bounce: {
    label: "Bounce",
    category: "Movement",
    description: "A head sweeps to one end, turns around and comes back. Unlike Wave it never wraps, so there is no jump at the ends.",
  },
  chase: {
    label: "Chase",
    category: "Movement",
    description:
      "Blocks of color run along the rig, or up every bar at once with Axis — that vertical run, with Count raised and Stagger on, is the classic pixel-bar look.",
  },
  bar_chase: {
    label: "Bar Chase",
    category: "Movement",
    description: "Whole bars light in sequence, one fixture at a time. Stacked bars count as one fixture and light along their full height.",
  },
  wipe: {
    label: "Wipe",
    category: "Movement",
    description:
      "An edge sweeps across the rig, revealing the color behind it. Softness turns it into a gradient; Axis set to Up each bar fills the bars from the floor like water rising.",
  },
  mirror: { label: "Mirror", category: "Movement", description: "Two bands move in sync from opposite ends, crossing at the center." },
  center_out: {
    label: "Center Out",
    category: "Movement",
    description: "A ring expands from the middle toward both ends. Set a negative Speed to run it inward instead (this replaces the old Outside In).",
  },
  alternate: { label: "Alternate", category: "Movement", description: "Two colors in fixed-size groups swap places. Pick a soft waveform to crossfade instead of flipping." },
  comet: {
    label: "Comet",
    category: "Movement",
    description:
      "A bright head with a fading tail, like Wave with a sharper head. Set Axis to Up each bar with some Stagger and it becomes a meteor shower down the rig.",
  },
  shape: {
    label: "Shape",
    category: "Movement",
    description:
      "A figure drawn across the rig and turning: a single stroke you place where you like, a star of any number of spokes, a polygon outline, or a ring. Six spokes is the asterisk; four with a quarter turn is a cross. Stack several in Layers for a set of strokes turning independently.",
  },
  layers: {
    label: "Layers",
    category: "Composite",
    description:
      "Several effects at once, stacked bottom to top — a shape turning over a fire, sparks over a wash. Each layer chooses how it mixes with what is under it.",
  },
  circle: {
    label: "Circle",
    category: "Movement",
    description: "Concentric rings pulse outward from a center you place anywhere on the rig.",
  },

  strobe: { label: "Strobe", category: "Energy", description: "Hard on/off flashing at a set rate — use sparingly, check strobe safety limits." },
  flash: { label: "Flash", category: "Energy", description: "A single brief flash, then back to the background. Add Decay for a camera-flash falloff." },
  sparkle: {
    label: "Sparkle",
    category: "Energy",
    description: "Random pixels twinkle on and off. Add Decay so they fade instead of blinking, or Hue spread to turn it into confetti.",
  },
  lightning: { label: "Lightning", category: "Energy", description: "Irregular bright strikes fire at random with a fast decay. Each strike lights a whole fixture." },

  shockwave: {
    label: "Shockwave",
    category: "Energy",
    description:
      "A single hit blasts outward from a point and bounces off the ends. The front is bright and what trails it is darker than the background, which is what makes it punch rather than pass by.",
  },
  fireworks: {
    label: "Fireworks",
    category: "Energy",
    description:
      "Shells climb, burst and rain sparks that fall under gravity. Real ballistics, so the arcs slow at the top and speed up coming down — for the end of a tournament.",
  },
  tesla: {
    label: "Tesla",
    category: "Energy",
    description:
      "Arcs jump between fixtures along a jagged path, crackling as they go. Lightning strikes one fixture; this one travels across the rig.",
  },
  glitch: {
    label: "Glitch",
    category: "Energy",
    description:
      "A signal breaking up: bands tear sideways, the color channels come apart, and the picture drops out. A stinger between scenes, not a background — it is meant to be hard to look at.",
  },
  rainbow: { label: "Rainbow", category: "Color", description: "A repeating rainbow gradient scrolls across the whole bar." },
  random: { label: "Color Noise", category: "Color", description: "Every pixel gets a random color between the two you pick, reshuffled at a fixed rate. Pick two close colors to stay inside a palette." },

  fire: {
    label: "Fire",
    category: "Organic",
    description:
      "A white flame rising up each bar, flickering as it goes — embers dim, the core bright. Paint it with a Gradient set to By brightness, red to yellow, and it burns; green to white and it is witch-fire.",
  },
  water: { label: "Water", category: "Organic", description: "A rolling blue swell with white foam glinting on the crests." },
  lava: { label: "Lava", category: "Organic", description: "A slow molten glow cracking through a darker cooled crust." },
  aurora: { label: "Aurora", category: "Organic", description: "Slow curtains drifting up the bars, sweeping between the two colors you pick." },
  plasma: { label: "Plasma", category: "Organic", description: "A smoothly shifting noise cloud, sweeping between the two colors you pick." },
  particles: {
    label: "Particles",
    category: "Organic",
    description:
      "Specks travelling along each bar: positive Speed falls like rain, negative rises like embers. Add Tail to turn the specks into streaks. (This replaces the separate Rain and Embers effects.)",
  },
  matrix: {
    label: "Matrix",
    category: "Organic",
    description:
      "Digital rain: a bright head falls down each fixture dragging a cooling trail, every column at its own pace. Particles gives you specks; this gives you drops.",
  },
  ripple: { label: "Ripple", category: "Organic", description: "Circular pulses expand outward from where a droplet lands, like drops in water." },
  wind: { label: "Wind", category: "Organic", description: "Gusts wander back and forth across the rig at random, swelling and dropping as they go, and flaring where they cross. Unlike Wave they have no direction and never wrap." },
  leaves: { label: "Leaves", category: "Organic", description: "Scattered particles tumble sideways across the rig, each shaded between the two colors you pick." },
};

export function effectLabel(effect: string): string {
  return EFFECT_META[effect]?.label ?? effect;
}

export function effectsByCategory(effects: string[]): Array<{ category: EffectCategory; effects: string[] }> {
  const groups = new Map<EffectCategory, string[]>();
  for (const effect of effects) {
    const category = EFFECT_META[effect]?.category ?? "Static";
    if (!groups.has(category)) groups.set(category, []);
    groups.get(category)!.push(effect);
  }
  return CATEGORY_ORDER.filter((c) => groups.has(c)).map((category) => ({ category, effects: groups.get(category)! }));
}

// Parameter keys whose value is a closed set of string choices, for building
// a <select> instead of a free-text input in a code-free editor.
export const ENUM_PARAMS: Record<string, string[]> = {
  direction: ["left_to_right", "right_to_left"],
  axis: ["rig", "bar"],
  ramp: ["bands", "rings", "sweep", "diamond", "brightness"],
  kind: ["line", "star", "polygon", "ring"],
  blend: ["add", "lighten", "over", "multiply", "cut"],
  waveform: ["sine", "breath", "triangle", "sawtooth", "square"],
  easing: ["smooth", "linear", "ease_in", "ease_out"],
};

export const ENUM_LABELS: Record<string, string> = {
  left_to_right: "Left → Right",
  right_to_left: "Right → Left",
  rig: "Across the rig",
  bar: "Up each bar",
  bands: "Bands — straight, at any angle",
  rings: "Rings — out of a point",
  sweep: "Sweep — round a point, like a clock hand",
  diamond: "Diamond — rings, square-on",
  brightness: "By brightness — plugged into a shape, its dim light takes Start, its bright light End",
  line: "Line — a single stroke",
  star: "Star — spokes from the center",
  polygon: "Polygon — an outline",
  ring: "Ring — a circle",
  add: "Add — light sums up",
  lighten: "Lighten — the brighter wins",
  over: "Over — covers what is under",
  multiply: "Multiply — masks what is under",
  cut: "Cut — punches a dark hole where it is lit",
  sine: "Sine — even throb",
  breath: "Breath — lingers at each end",
  triangle: "Triangle — sharp peaks",
  sawtooth: "Sawtooth — ramp, then drop",
  square: "Square — hard on/off",
  smooth: "Smooth — eases in and out",
  linear: "Linear — constant rate",
  ease_in: "Ease in — slow start",
  ease_out: "Ease out — slow finish",
};

export interface ParamMeta {
  label: string;
  description: string;
  unit?: string;
  min: number;
  max: number;
  step: number;
}

// One entry per parameter *name*, shared across every effect that uses it —
// names are consistent by convention (docs section 18), so this doubles as
// the single source of truth for labels, help text, units and slider ranges
// instead of each field falling back to a bare key name and a generic 0..5.
export const PARAM_LIBRARY: Record<string, ParamMeta> = {
  color: {
    label: "Color",
    description: "Main color of the effect. A shape starts in white light; in the Nodes window, plug a colour into its Colour input to paint it instead.",
    min: 0,
    max: 1,
    step: 1,
  },
  background: { label: "Background", description: "Color shown where the effect isn't lit. Black makes the rig disappear between hits.", min: 0, max: 1, step: 1 },
  tip: { label: "Tip", description: "Meter: color of the topmost lit pixel. Fire: color of the flame's hottest tip.", min: 0, max: 1, step: 1 },
  ember: { label: "Ember", description: "The dull, coolest part of the flame, just above the background.", min: 0, max: 1, step: 1 },
  flame: { label: "Flame", description: "The main body of the flame, between the embers and the tip.", min: 0, max: 1, step: 1 },
  deep: { label: "Deep", description: "Color of the darkest troughs of the swell.", min: 0, max: 1, step: 1 },
  surface: { label: "Surface", description: "Color of the water between trough and crest.", min: 0, max: 1, step: 1 },
  crest: { label: "Crest", description: "Color at the top of each swell.", min: 0, max: 1, step: 1 },
  spray: { label: "Spray", description: "Color of the foam glinting on the crests.", min: 0, max: 1, step: 1 },
  rock: { label: "Rock", description: "Color of the cooled crust between the cracks.", min: 0, max: 1, step: 1 },
  glow: { label: "Glow", description: "Color of a crack's body.", min: 0, max: 1, step: 1 },
  hot: { label: "Hot", description: "Color of a crack's hottest core.", min: 0, max: 1, step: 1 },
  from: { label: "From", description: "Starting color of the fade.", min: 0, max: 1, step: 1 },
  to: { label: "To", description: "Ending color of the fade.", min: 0, max: 1, step: 1 },
  start: { label: "Start", description: "Color at the beginning of the bar.", min: 0, max: 1, step: 1 },
  end: { label: "End", description: "Color at the end of the bar.", min: 0, max: 1, step: 1 },
  color_a: { label: "Color A", description: "One end of the effect's color range. It blends to Color B around the color wheel, so green to violet travels through cyan and blue rather than through grey.", min: 0, max: 1, step: 1 },
  color_b: { label: "Color B", description: "The other end of the effect's color range.", min: 0, max: 1, step: 1 },

  speed: { label: "Speed", description: "How fast the effect moves or cycles. Negative reverses it; on Wind it sets how restless the gust is, not which way it goes.", min: -10, max: 10, step: 0.05 },
  width: { label: "Width", description: "Width of the moving band, as a fraction of the bar length.", unit: "× bar", min: 0, max: 1, step: 0.01 },
  tail: { label: "Tail", description: "Length of the fading trail left behind the moving head.", min: 0, max: 8, step: 0.01 },
  count: { label: "Count", description: "How many run at once. Chase, Wave and Comet space them evenly around the rig; Wind sends each gust wandering on its own, so they cross.", min: 1, max: 12, step: 1 },
  direction: { label: "Direction", description: "Which way the effect travels along the bar.", min: 0, max: 1, step: 1 },
  ramp: {
    label: "Ramp",
    description:
      "How the ramp is laid over the rig: straight bands, rings out of a point, swept around a point like a clock hand, or square-on rings. Anything but Bands is placed with Center X and Y.",
    min: 0,
    max: 1,
    step: 1,
  },
  angle: {
    label: "Angle",
    description:
      "Which way it runs, all the way round: 0 is left to right with every band standing straight up the bars, 90 runs it up the bars, 180 turns it back the other way; anything between leans it. On a gradient Sweep it is where the seam sits.",
    unit: "\u00b0",
    min: 0,
    max: 360,
    step: 1,
  },
  kind: {
    label: "Figure",
    description:
      "Which shape is drawn: a single stroke, spokes from the center, a polygon outline, or a ring. Stack several Lines in a Layers effect to place as many strokes as you like, each turning on its own.",
    min: 0,
    max: 1,
    step: 1,
  },
  points: { label: "Points", description: "Spokes on a star, sides on a polygon. Six spokes make the classic asterisk.", min: 1, max: 12, step: 1 },
  rotation: { label: "Rotation", description: "Where the figure starts, in turns. A quarter turn on a four-point star is the difference between a + and a x.", min: 0, max: 1, step: 0.005 },
  low: { label: "Low", description: "Color where the field is at its darkest. Black makes the effect usable as a mask.", min: 0, max: 1, step: 1 },
  high: { label: "High", description: "Color where the field is at its brightest.", min: 0, max: 1, step: 1 },
  drift: { label: "Drift", description: "How far the field slides sideways as it moves, so the texture travels instead of only boiling in place.", min: -4, max: 4, step: 0.05 },
  octaves: { label: "Detail", description: "How many layers of noise are stacked, each finer than the last. 1 is soft blobs, 4 has grain inside the clouds.", min: 1, max: 6, step: 1 },
  contrast: { label: "Contrast", description: "Pushes the field toward its two ends. 0 leaves it soft; 1 makes it nearly two-tone, which is what turns it into a hard mask.", min: 0, max: 1, step: 0.05 },
  radius: { label: "Radius", description: "How far it reaches from its centre. A Disc's radius is in rig heights: 0.5 reaches from the middle to the top.", min: 0, max: 2, step: 0.01 },
  left: { label: "Left", description: "Where it starts across the rig: 0 is the leftmost bar, 1 the rightmost.", min: 0, max: 1, step: 0.01 },
  right: { label: "Right", description: "Where it ends across the rig: 0 is the leftmost bar, 1 the rightmost.", min: 0, max: 1, step: 0.01 },
  bottom: { label: "Bottom", description: "Where it starts up the bars: 0 is the floor end, 1 the top.", min: 0, max: 1, step: 0.01 },
  top: { label: "Top", description: "Where it ends up the bars: 0 is the floor end, 1 the top.", min: 0, max: 1, step: 0.01 },
  hills: { label: "Hills", description: "How far the hills rise above the ground, up the bars.", min: 0, max: 1, step: 0.01 },
  hill_count: { label: "Hill count", description: "How many hills across the rig.", min: 0, max: 6, step: 0.1 },
  scroll: { label: "Scroll", description: "Rig widths per second the landscape travels. Negative goes left.", min: -1, max: 1, step: 0.01 },
  offset_x: { label: "Offset X", description: "Shifts the look across the rig, in rig widths: 0.5 moves it half way over.", min: -1, max: 1, step: 0.01 },
  offset_y: { label: "Offset Y", description: "Shifts the look up the bars, in rig heights.", min: -1, max: 1, step: 0.01 },
  scroll_x: { label: "Scroll X", description: "Rig widths per second it travels across. Negative goes left.", min: -1, max: 1, step: 0.01 },
  scroll_y: { label: "Scroll Y", description: "Rig heights per second it travels up the bars. Negative goes down.", min: -1, max: 1, step: 0.01 },
  wrap: { label: "Wrap", description: "What leaves one side comes back on the other. Off, the space it leaves is dark.", min: 0, max: 1, step: 1 },
  black_point: { label: "Black point", description: "Light dimmer than this goes dark.", min: 0, max: 1, step: 0.01 },
  white_point: { label: "White point", description: "Light brighter than this goes full. Close to Black point, it makes a hard edge.", min: 0, max: 1, step: 0.01 },
  brightness: { label: "Brightness", description: "How bright the look stays: 1 untouched, 0 dark.", min: 0, max: 1, step: 0.01 },
  phase: { label: "Phase", description: "Where the lights start their turn, in turns. A quarter puts the first one above the center instead of beside it.", min: 0, max: 1, step: 0.01 },
  arms: { label: "Arms", description: "How many arms come out of the middle.", min: 1, max: 12, step: 1 },
  twist: { label: "Twist", description: "How tightly the arms wind. 0 is a plain star of straight arms; higher values coil them into a spiral.", min: -8, max: 8, step: 0.1 },
  columns: { label: "Cells across", description: "How many cells fit across the rig.", min: 0.5, max: 24, step: 0.5 },
  rows: { label: "Cells up", description: "How many cells fit up a bar.", min: 0.5, max: 24, step: 0.5 },
  speed_x: { label: "Slide across", description: "How fast the grid slides across the rig, in cells per second.", min: -8, max: 8, step: 0.1 },
  speed_y: { label: "Slide up", description: "How fast the grid slides up the bars, in cells per second.", min: -8, max: 8, step: 0.1 },
  opacity: { label: "Opacity", description: "How much of this layer lands on the stack.", min: 0, max: 1, step: 0.01 },
  layers: {
    label: "Layers",
    description: "The stack, bottom of the list first. Each layer is a whole effect with its own settings.",
    min: 0,
    max: 1,
    step: 1,
  },
  axis: {
    label: "Axis",
    description:
      "Across the rig: the effect runs bar after bar, the sweep an audience reads left to right. Up each bar: it runs from the floor to the tip of every bar at once — the vertical look a pixel bar is bought for.",
    min: 0,
    max: 1,
    step: 1,
  },
  stagger: {
    label: "Stagger",
    description:
      "Only with Axis set to Up each bar: how far apart the bars are pushed. At 0 every bar does the same thing at the same instant and the rig reads as one wide bar; raise it and the movement spreads across the rig.",
    min: 0,
    max: 1,
    step: 0.01,
  },
  intensity: { label: "Intensity", description: "Brightness of this effect alone, under the master fader — lets a background cue sit low without riding the master down.", min: 0, max: 1, step: 0.01 },
  floor: { label: "Floor", description: "Lowest brightness the cycle drops to. Raise it so the rig never goes fully dark.", min: 0, max: 1, step: 0.01 },
  density: { label: "Density", description: "How many particles appear at any instant, on average.", min: 0, max: 1, step: 0.01 },
  frequency: { label: "Frequency", description: "How many times per second the effect flashes or repeats.", unit: "Hz", min: 0, max: 20, step: 0.1 },
  duty_cycle: { label: "Duty cycle", description: "Fraction of each cycle spent lit rather than dark.", min: 0, max: 1, step: 0.01 },
  duration: { label: "Duration", description: "How long the effect takes to complete.", unit: "s", min: 0, max: 10, step: 0.1 },
  delay: { label: "Delay", description: "How long to hold on the start color before the fade begins.", unit: "s", min: 0, max: 10, step: 0.1 },
  easing: { label: "Easing", description: "How the fade distributes its progress over the duration.", min: 0, max: 1, step: 1 },
  waveform: { label: "Waveform", description: "The shape of the cycle over time.", min: 0, max: 1, step: 1 },
  turbulence: { label: "Turbulence", description: "How much the flame flickers and distorts.", min: 0, max: 2, step: 0.01 },
  height: { label: "Height", description: "How far up the bar it reaches: the flame of a Fire, the ground at the foot of a Horizon's hills.", min: 0, max: 1, step: 0.01 },
  lean: { label: "Lean", description: "Offsets each bar's flicker so the flame sweeps sideways across the rig, like a draught through the room.", min: 0, max: 2, step: 0.01 },
  choppiness: { label: "Choppiness", description: "How rough the simulated water surface looks.", min: 0, max: 1, step: 0.01 },
  foam: { label: "Foam", description: "How much white spray glints on the crests. 0 is a glassy swell.", min: 0, max: 1, step: 0.01 },
  crust: { label: "Crust", description: "How much of the lava has cooled to dark rock. Higher means fewer, narrower cracks.", min: 0, max: 1, step: 0.01 },
  softness: { label: "Softness", description: "How gradual the effect's edge is. 0 is a hard edge.", min: 0, max: 1, step: 0.01 },
  scale: { label: "Scale", description: "How many features span the rig — lower is chunkier, higher is finer.", min: 0.1, max: 20, step: 0.1 },
  complexity: { label: "Complexity", description: "How far the noise layers drift apart — higher breaks the field into finer cells.", min: 0, max: 5, step: 0.05 },
  spread: { label: "Spread", description: "Rainbow: how many repetitions fit across the bar. Fireworks: how far the sparks fly.", min: 0, max: 5, step: 0.1 },
};

// Continued from above: the same library, split only to keep each block readable.
Object.assign(PARAM_LIBRARY, {
  hue_spread: { label: "Hue spread", description: "How far each particle's color strays from the main color. Turn it up for confetti.", min: 0, max: 1, step: 0.01 },
  saturation: { label: "Saturation", description: "0 is greyscale, 1 is fully saturated. Lower reads better on camera.", min: 0, max: 1, step: 0.01 },
  offset: { label: "Offset", description: "Slides the pattern along the rig.", min: 0, max: 1, step: 0.01 },
  repeat: { label: "Repeat", description: "How many times the ramp tiles across the rig.", min: 0.1, max: 12, step: 0.1 },
  ping_pong: { label: "Ping-pong", description: "Runs out and back instead of snapping to the start each loop.", min: 0, max: 1, step: 1 },
  additive: { label: "Additive", description: "Adds the two bands where they overlap, so the crossing point flares.", min: 0, max: 1, step: 1 },
  blend: { label: "Blend", description: "Fraction of each cycle spent crossfading into the next. 0 is a hard cut.", min: 0, max: 1, step: 0.01 },
  decay: { label: "Decay", description: "How quickly each hit fades back down.", min: 0, max: 20, step: 0.1 },
  strike_chance: { label: "Strike chance", description: "How likely each fixture is to be struck at any moment.", min: 0, max: 1, step: 0.01 },
  spill: { label: "Spill", description: "How much of a strike bleeds onto the neighbouring fixtures.", min: 0, max: 1, step: 0.01 },
  sway: { label: "Sway", description: "How far the gust strays from the middle of the rig. 0 pins it to the center, 1 lets it reach either end.", min: 0, max: 1, step: 0.01 },
  gustiness: { label: "Gustiness", description: "How strongly the wind's brightness varies.", min: 0, max: 1, step: 0.01 },
  gust_rate: { label: "Gust rate", description: "How often gusts arrive.", unit: "Hz", min: 0.01, max: 8, step: 0.01 },
  period: { label: "Period", description: "Time between successive ripple pulses.", unit: "s", min: 0.1, max: 10, step: 0.1 },
  reach: { label: "Reach", description: "How far a ripple carries from its impact point.", min: 0.05, max: 3, step: 0.05 },
  scatter: { label: "Scatter", description: "How far droplets stray from the rig's center. 0 pins every impact to the middle.", min: 0, max: 1, step: 0.01 },
  level: { label: "Level", description: "How full the meter reads, from empty to full.", min: 0, max: 1, step: 0.01 },
  bounce: { label: "Bounce", description: "How far the level swings around its set point. 0 holds it steady for a static readout.", min: 0, max: 1, step: 0.01 },
  group_size: { label: "Group size", description: "Number of pixels in each alternating group.", unit: "px", min: 1, max: 60, step: 1 },
  size: { label: "Size", description: "Chase: length of the moving block, in pixels. Fireworks: how large each spark's glow is.", min: 0.1, max: 60, step: 0.1 },
  center_x: { label: "Center X", description: "Where its centre sits across the rig: 0 is the leftmost bar, 1 the rightmost; beyond, off the rig. A linear gradient pivots around this point.", min: -1, max: 2, step: 0.01 },
  center_y: { label: "Center Y", description: "Where its centre sits up a bar: 0 is the floor end, 1 the top; below 0, under the floor — a Disc there makes a hill.", min: -1, max: 2, step: 0.01 },
  aspect: { label: "Aspect", description: "Squashes the rings sideways. Below 1 they spread wide and flat, above 1 tall and narrow.", min: 0.1, max: 5, step: 0.05 },
  rings_per_second: { label: "Rings / sec", description: "How many rings leave the center each second.", unit: "Hz", min: 0.05, max: 10, step: 0.05 },
});

// The stage effects: shockwave, fireworks, tesla, glitch, matrix, charge and
// the equalizer, whose parameters are their own vocabulary.
Object.assign(PARAM_LIBRARY, {
  flash_color: { label: "Flash color", description: "The whiteout at the end of the build.", min: 0, max: 1, step: 1 },
  flash: { label: "Flash", description: "How long the whiteout lasts before the rig drops out.", unit: "s", min: 0, max: 3, step: 0.05 },
  shake: { label: "Shake", description: "How hard the fill line trembles. The shake grows as the build climbs, so the rig is visibly straining by the end.", min: 0, max: 1, step: 0.01 },
  acceleration: { label: "Acceleration", description: "How sharply the fill rushes at the end. 1 is a steady climb; higher holds it low and then lets go.", min: 0.2, max: 6, step: 0.1 },
  peak_color: { label: "Peak color", description: "The cap that hangs at each bar's recent maximum.", min: 0, max: 1, step: 1 },
  hold: { label: "Hold", description: "How long a peak cap hangs before it starts sinking.", unit: "s", min: 0, max: 5, step: 0.05 },
  peak_fall: { label: "Peak fall", description: "How fast a cap sinks once it lets go.", min: 0, max: 5, step: 0.05 },
  origin: { label: "Origin", description: "Where the hit lands, across the rig: 0 is the far left, 1 the far right.", min: 0, max: 1, step: 0.01 },
  compression: { label: "Compression", description: "How far the blast pushes the rig below its background behind the front. This is what makes it punch.", min: 0, max: 1, step: 0.01 },
  bounces: { label: "Bounces", description: "How many times the front reflects off the ends of the rig before it is dropped.", min: 0, max: 2, step: 1 },
  rate: { label: "Rate", description: "How often a new one starts, per second.", unit: "Hz", min: 0.05, max: 30, step: 0.05 },
  sparks: { label: "Sparks", description: "How many sparks each shell throws.", min: 1, max: 40, step: 1 },
  rise: { label: "Rise", description: "How long a shell climbs before it bursts.", unit: "s", min: 0.05, max: 4, step: 0.05 },
  burst_height: { label: "Burst height", description: "How high up the fixture a shell bursts.", min: 0, max: 1, step: 0.01 },
  gravity: { label: "Gravity", description: "How hard the sparks are pulled back down. 0 leaves them hanging.", min: 0, max: 6, step: 0.05 },
  life: { label: "Life", description: "How long each one burns before it is gone.", unit: "s", min: 0.05, max: 6, step: 0.05 },
  trail_color: { label: "Trail color", description: "Fireworks: the climbing shell. Matrix: what the trail cools to behind the head.", min: 0, max: 1, step: 1 },
  head_color: { label: "Head color", description: "The leading pixel of each falling drop.", min: 0, max: 1, step: 1 },
  core_color: { label: "Core color", description: "The white-hot center of the arc.", min: 0, max: 1, step: 1 },
  jitter: { label: "Jitter", description: "How far the arc strays up and down as it crosses the rig. 0 gives a ruler-straight bolt.", min: 0, max: 1, step: 0.01 },
  thickness: {
    label: "Thickness",
    description: "How wide the drawn line is — the arc of a bolt, the stroke of a shape — in the same units as its size.",
    min: 0.01,
    max: 1,
    step: 0.01,
  },
  crackle: { label: "Crackle", description: "How much the arc stutters along its length while it is alive.", min: 0, max: 1, step: 0.01 },
  amount: { label: "Amount", description: "How much of the rig is damaged at any moment.", min: 0, max: 1, step: 0.01 },
  tear: { label: "Tear", description: "How far a torn band slides sideways.", min: 0, max: 1, step: 0.01 },
  split: { label: "Split", description: "How far the red and blue channels come apart. This is what reads as a broken screen rather than a moving pattern.", min: 0, max: 0.5, step: 0.005 },
  dropout: { label: "Dropout", description: "How often the signal cuts out entirely.", min: 0, max: 1, step: 0.01 },
  bands: { label: "Bands", description: "How many bands the pattern is cut into.", min: 1, max: 32, step: 1 },
  fall: { label: "Fall", description: "How long a drop takes to fall the height of a fixture.", unit: "s", min: 0.1, max: 10, step: 0.05 },
  flicker: { label: "Flicker", description: "How much the trail churns behind the head.", min: 0, max: 1, step: 0.01 },
  variance: { label: "Variance", description: "How much the pace varies between fixtures. 0 makes every column fall in step, which reads as a wipe rather than as rain.", min: 0, max: 1, step: 0.01 },
});

const FALLBACK_PARAM: ParamMeta = { label: "", description: "", min: 0, max: 5, step: 0.1 };

export function paramMetaFor(key: string): ParamMeta {
  const known = PARAM_LIBRARY[key];
  if (known) return known.label ? known : { ...known, label: key };
  return { ...FALLBACK_PARAM, label: key };
}

export function rangeFor(key: string): { min: number; max: number; step: number } {
  const { min, max, step } = paramMetaFor(key);
  return { min, max, step };
}

export function paramsTemplateFor(effect: string): string {
  return JSON.stringify(DEFAULT_PARAMS[effect] ?? {}, null, 2);
}

export function defaultParamsFor(effect: string): Record<string, unknown> {
  return structuredClone(DEFAULT_PARAMS[effect] ?? {});
}

// A few tournament-friendly quick picks shown as swatches next to every color
// field, so common colors don't require the OS color picker every time.
export const QUICK_COLORS: Array<{ name: string; r: number; g: number; b: number }> = [
  { name: "Red", r: 220, g: 0, b: 0 },
  { name: "Blue", r: 0, g: 90, b: 255 },
  { name: "Green", r: 0, g: 200, b: 60 },
  { name: "Gold", r: 255, g: 170, b: 0 },
  { name: "Purple", r: 150, g: 0, b: 220 },
  { name: "Cyan", r: 0, g: 210, b: 220 },
  { name: "White", r: 255, g: 255, b: 255 },
  { name: "Black", r: 0, g: 0, b: 0 },
];

Object.assign(PARAM_LIBRARY, {
  ease: {
    label: "Ease",
    description: "0 sweeps at an even pace. Turned up, the head slows into each end and pushes off again: it bounces.",
    min: 0,
    max: 1,
    step: 0.01,
  },
});

/// Colours fill the whole rig with colour and draw no shape of their own;
/// every other effect is a shape, which a colour can paint.
export const COLOR_EFFECTS = ["solid", "gradient", "rainbow", "random", "plasma", "aurora", "lava", "water", "noise", "fade"];

export function isColorEffect(effect: string) {
  return COLOR_EFFECTS.includes(effect);
}

/// Effects that draw a shape in white light, which a colour paints.
export function isShapeEffect(effect: string) {
  return effect in DEFAULT_PARAMS && !isColorEffect(effect) && effect !== "layers" && EFFECT_META[effect]?.category !== "Transform";
}

function isBlack(value: unknown) {
  if (typeof value !== "object" || value === null) return false;
  const c = value as Record<string, number>;
  return !c.r && !c.g && !c.b && !c.w;
}

function isColorValue(value: unknown) {
  return typeof value === "object" && value !== null && "r" in value && "g" in value && "b" in value;
}

/// Settings that do nothing as the effect stands, or say again what another
/// setting already says, stay out of sight:
///  - running up each bar, its angle; across the rig, its stagger;
///  - with an angle, the left/right direction (180° runs it back);
///  - in the nodes, a shape's black background (a Mix puts things behind),
///    and once a colour paints it, its own colours.
export function isHiddenParam(
  effect: string,
  key: string,
  params: Record<string, unknown>,
  nodes?: { painted: boolean },
): boolean {
  const defaults = DEFAULT_PARAMS[effect] ?? {};
  const value = (k: string) => (k in params ? params[k] : defaults[k]);
  const axis = value("axis");
  if (key === "angle" && axis === "bar") return true;
  if (key === "stagger" && "axis" in defaults && axis !== "bar") return true;
  if (key === "direction" && "angle" in defaults && axis !== "bar" && value("direction") !== "right_to_left") return true;
  if (!nodes || !isShapeEffect(effect)) return false;
  if (key === "background" && isBlack(value(key))) return true;
  if (nodes.painted && (isColorValue(value(key)) || key === "hue_spread")) return true;
  return false;
}
