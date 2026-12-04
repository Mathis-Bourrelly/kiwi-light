use lighting_core::{GridCell, Pixel};
use lighting_effects::{
    Axis, Blend, Layer, Layers, Shape, ShapeKind, Track,
    Alternate, Aurora, BarChase, Beam, Bounce, CenterOut, Charge, Chase, Checker, Circle, Comet, Direction, Disc, Easing,
    Effect, Equalizer,
    Fade, Fire, Fireworks, Flash, Glitch, Gradient, Horizon, Lava, Leaves, Lightning, Matrix, Meter, Mirror, NoiseField, Orbit,
    Particles, Plasma, Projection,
    Pulse, Rainbow, Ramp, Randomize, Ripple, Shockwave, Solid, Sparkle, Spiral, Strobe, Tesla, Water, Wave, Waveform,
    Wind, Wipe, Zone,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A serializable description of an effect and its parameters (docs section 13:
/// effects are stored parametrically, never as raw frames).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectSpec {
    pub effect: String,
    #[serde(default)]
    pub params: Value,
}

impl EffectSpec {
    pub fn new(effect: impl Into<String>, params: Value) -> Self {
        Self { effect: effect.into(), params }
    }
}

fn num(params: &Value, key: &str, default: f32) -> f32 {
    params.get(key).and_then(Value::as_f64).map(|v| v as f32).unwrap_or(default)
}

fn integer(params: &Value, key: &str, default: u64) -> u64 {
    params.get(key).and_then(Value::as_u64).unwrap_or(default)
}

fn flag(params: &Value, key: &str, default: bool) -> bool {
    params.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn color(params: &Value, key: &str, default: Pixel) -> Pixel {
    let Some(c) = params.get(key) else { return default };
    Pixel::new(
        c.get("r").and_then(Value::as_u64).unwrap_or(default.r as u64) as u8,
        c.get("g").and_then(Value::as_u64).unwrap_or(default.g as u64) as u8,
        c.get("b").and_then(Value::as_u64).unwrap_or(default.b as u64) as u8,
        c.get("w").and_then(Value::as_u64).unwrap_or(default.w as u64) as u8,
    )
}

fn direction(params: &Value, key: &str, default: Direction) -> Direction {
    match params.get(key).and_then(Value::as_str) {
        Some("right_to_left") => Direction::RightToLeft,
        Some("left_to_right") => Direction::LeftToRight,
        _ => default,
    }
}

/// Which line a travelling effect runs along: the whole rig, or every bar.
fn track(params: &Value, grid: &[GridCell], default: Axis) -> Track {
    let axis = match params.get("axis").and_then(Value::as_str) {
        Some("bar") => Axis::Bar,
        Some("rig") => Axis::Rig,
        _ => default,
    };
    Track::new(grid.to_vec(), axis)
}

fn blend(params: &Value, key: &str, default: Blend) -> Blend {
    match params.get(key).and_then(Value::as_str) {
        Some("add") => Blend::Add,
        Some("lighten") => Blend::Lighten,
        Some("over") => Blend::Over,
        Some("multiply") => Blend::Multiply,
        Some("cut") => Blend::Cut,
        _ => default,
    }
}

fn shape_kind(params: &Value, key: &str, default: ShapeKind) -> ShapeKind {
    match params.get(key).and_then(Value::as_str) {
        Some("line") => ShapeKind::Line,
        Some("star") => ShapeKind::Star,
        Some("polygon") => ShapeKind::Polygon,
        Some("ring") => ShapeKind::Ring,
        _ => default,
    }
}

fn ramp(params: &Value, key: &str, default: Ramp) -> Ramp {
    match params.get(key).and_then(Value::as_str) {
        Some("bands") => Ramp::Bands,
        Some("rings") => Ramp::Rings,
        Some("sweep") => Ramp::Sweep,
        Some("diamond") => Ramp::Diamond,
        Some("brightness") => Ramp::Brightness,
        _ => default,
    }
}

/// Where a gradient's ramp points when it has no angle of its own.
///
/// The ramp used to be steered by an axis and a left/right direction, and a
/// show saved back then still says so. Both are angles, so they are read as
/// the default one rather than kept as a second way of asking.
fn legacy_gradient_angle(params: &Value) -> f32 {
    let from_axis = match params.get("axis").and_then(Value::as_str) {
        Some("bar") => 90.0,
        _ => 0.0,
    };
    let from_direction = match params.get("direction").and_then(Value::as_str) {
        Some("right_to_left") => 180.0,
        _ => 0.0,
    };
    from_axis + from_direction
}

fn waveform(params: &Value, key: &str, default: Waveform) -> Waveform {
    match params.get(key).and_then(Value::as_str) {
        Some("sine") => Waveform::Sine,
        Some("breath") => Waveform::Breath,
        Some("triangle") => Waveform::Triangle,
        Some("sawtooth") => Waveform::Sawtooth,
        Some("square") => Waveform::Square,
        _ => default,
    }
}

fn easing(params: &Value, key: &str, default: Easing) -> Easing {
    match params.get(key).and_then(Value::as_str) {
        Some("linear") => Easing::Linear,
        Some("smooth") => Easing::Smooth,
        Some("ease_in") => Easing::EaseIn,
        Some("ease_out") => Easing::EaseOut,
        _ => default,
    }
}

/// Every effect offered when building a cue, in picker order.
///
/// Deliberately does *not* list the compatibility aliases (`breath`,
/// `outside_in`, `rain`, `embers`): each is now one parameter away from the
/// effect it merged into, so offering it as a separate choice would put the
/// duplicate back into the interface after taking it out of the code. They
/// still build, so shows saved before the merge keep working.
pub const EFFECT_NAMES: &[&str] = &[
    "solid",
    "zone",
    "disc",
    "horizon",
    "gradient",
    "noise",
    "fade",
    "pulse",
    "wave",
    "bounce",
    "chase",
    "bar_chase",
    "wipe",
    "beam",
    "mirror",
    "center_out",
    "alternate",
    "comet",
    "circle",
    "shape",
    "orbit",
    "spiral",
    "checker",
    "meter",
    "equalizer",
    "charge",
    "strobe",
    "flash",
    "sparkle",
    "lightning",
    "shockwave",
    "fireworks",
    "tesla",
    "glitch",
    "rainbow",
    "random",
    "fire",
    "water",
    "lava",
    "aurora",
    "plasma",
    "particles",
    "matrix",
    "ripple",
    "wind",
    "leaves",
    "layers",
];

const DROPLET: Pixel = Pixel { r: 60, g: 130, b: 220, w: 40 };
/// What a shape draws in when it is given no colour: white light, which a
/// colour plugged into it paints. Parts of a shape that are meant to be
/// dimmer than the rest — a flame's embers, a meteor's trail — are greys.
const WHITE: Pixel = Pixel { r: 255, g: 255, b: 255, w: 0 };
const fn grey(level: u8) -> Pixel {
    Pixel { r: level, g: level, b: level, w: 0 }
}
const EMBER: Pixel = Pixel { r: 255, g: 110, b: 20, w: 10 };

/// Builds a live effect from its spec. `grid` describes the rig's real
/// column/row layout and comes from the patch, not the DSL — geometry is
/// hardware, not an effect parameter (docs section 101).
///
/// Four names here are aliases rather than effects of their own: `breath`,
/// `outside_in`, `rain` and `embers` were each a duplicate of another effect
/// with different constants, so they now build that effect with their original
/// look baked into the defaults. Shows saved before the merge load unchanged.
/// How deep a stack of layers may nest before the engine stops following it.
/// A show file is data, and data can be malformed or hostile; without a limit,
/// a `layers` effect that contains itself would recurse until the stack runs
/// out and take the whole console down mid-show.
///
/// Six rather than three since the node editor: a graph nests stacks and
/// modifiers inside each other, and every level is one more step here.
const MAX_LAYER_DEPTH: usize = 6;
/// How many layers one stack may hold. Every layer is a full render of the
/// rig, so this is the difference between a composite and a frame-rate problem.
const MAX_LAYERS: usize = 8;

pub fn build_effect(spec: &EffectSpec, grid: &[GridCell]) -> Box<dyn Effect + Send> {
    build_effect_at(spec, grid, 0)
}

/// Builds the layers of a stack, dropping any that would nest too deep.
fn build_layers(params: &Value, grid: &[GridCell], depth: usize) -> Vec<Layer> {
    if depth >= MAX_LAYER_DEPTH {
        return Vec::new();
    }

    params
        .get("layers")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .take(MAX_LAYERS)
        .map(|entry| {
            let name = entry.get("effect").and_then(Value::as_str).unwrap_or("solid");
            let child = EffectSpec::new(name, entry.get("params").cloned().unwrap_or(Value::Null));
            Layer {
                effect: build_effect_at(&child, grid, depth + 1),
                blend: blend(entry, "blend", Blend::Add),
                opacity: num(entry, "opacity", 1.0),
            }
        })
        .collect()
}

pub(crate) fn build_effect_at(spec: &EffectSpec, grid: &[GridCell], depth: usize) -> Box<dyn Effect + Send> {
    let mut effect = build_plain(spec, grid, depth);
    // Line effects are held straight on the rig: upright bands, or at `angle`.
    if crate::straight::draws_along_line(&spec.effect, &spec.params) {
        effect = crate::straight::Straight::wrap(effect, grid, num(&spec.params, "angle", 0.0));
    }
    effect
}

fn build_plain(spec: &EffectSpec, grid: &[GridCell], depth: usize) -> Box<dyn Effect + Send> {
    let p = &spec.params;
    match spec.effect.as_str() {
        "solid" => Box::new(Solid {
            color: color(p, "color", Pixel::new(0, 120, 255, 0)),
            intensity: num(p, "intensity", 1.0),
        }),
        "gradient" => Box::new(Gradient {
            grid: grid.to_vec(),
            ramp: ramp(p, "ramp", Ramp::Bands),
            angle_degrees: num(p, "angle", legacy_gradient_angle(p)),
            center_x: num(p, "center_x", 0.5),
            center_y: num(p, "center_y", 0.5),
            start: color(p, "start", Pixel::new(255, 0, 0, 0)),
            end: color(p, "end", Pixel::new(0, 0, 255, 0)),
            speed: num(p, "speed", 0.0),
            repeat: num(p, "repeat", 1.0),
            offset: num(p, "offset", 0.0),
            ping_pong: flag(p, "ping_pong", false),
            intensity: num(p, "intensity", 1.0),
        }),
        "noise" => Box::new(NoiseField {
            grid: grid.to_vec(),
            low: color(p, "low", Pixel::BLACK),
            high: color(p, "high", Pixel::new(255, 255, 255, 0)),
            scale: num(p, "scale", 3.0),
            speed: num(p, "speed", 0.2),
            drift: num(p, "drift", 0.0),
            octaves: integer(p, "octaves", 3) as u32,
            contrast: num(p, "contrast", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "beam" => Box::new(Beam {
            grid: grid.to_vec(),
            color: color(p, "color", Pixel::new(255, 255, 255, 0)),
            background: color(p, "background", Pixel::BLACK),
            angle_degrees: num(p, "angle", 0.0),
            width: num(p, "width", 0.15),
            softness: num(p, "softness", 0.1),
            count: integer(p, "count", 1) as usize,
            speed: num(p, "speed", 0.3),
            offset: num(p, "offset", 0.0),
            ping_pong: flag(p, "ping_pong", false),
            intensity: num(p, "intensity", 1.0),
        }),
        "orbit" => Box::new(Orbit {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            count: integer(p, "count", 1) as usize,
            radius: num(p, "radius", 0.3),
            size: num(p, "size", 0.1),
            tail: num(p, "tail", 0.15),
            speed: num(p, "speed", 0.25),
            phase: num(p, "phase", 0.0),
            center_x: num(p, "center_x", 0.5),
            center_y: num(p, "center_y", 0.5),
            aspect: num(p, "aspect", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "spiral" => Box::new(Spiral {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            arms: integer(p, "arms", 2) as usize,
            twist: num(p, "twist", 1.5),
            thickness: num(p, "thickness", 0.3),
            softness: num(p, "softness", 0.15),
            speed: num(p, "speed", 0.15),
            center_x: num(p, "center_x", 0.5),
            center_y: num(p, "center_y", 0.5),
            aspect: num(p, "aspect", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "checker" => Box::new(Checker {
            grid: grid.to_vec(),
            color_a: color(p, "color_a", Pixel::new(255, 255, 255, 0)),
            color_b: color(p, "color_b", Pixel::BLACK),
            columns: num(p, "columns", 4.0),
            rows: num(p, "rows", 4.0),
            angle_degrees: num(p, "angle", 0.0),
            speed_x: num(p, "speed_x", 0.0),
            speed_y: num(p, "speed_y", 0.5),
            softness: num(p, "softness", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "fade" => Box::new(Fade {
            from: color(p, "from", Pixel::BLACK),
            to: color(p, "to", Pixel::new(255, 0, 80, 0)),
            duration_seconds: num(p, "duration", 3.0) as f64,
            easing: easing(p, "easing", Easing::Smooth),
            delay_seconds: num(p, "delay", 0.0) as f64,
            intensity: num(p, "intensity", 1.0),
        }),
        "pulse" => Box::new(Pulse {
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.9),
            waveform: waveform(p, "waveform", Waveform::Sine),
            floor: num(p, "floor", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        // Was its own effect; the only thing that made it a breath was the curve.
        "breath" => Box::new(Pulse {
            color: color(p, "color", Pixel::new(0, 120, 255, 0)),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.12),
            waveform: waveform(p, "waveform", Waveform::Breath),
            floor: num(p, "floor", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "strobe" => Box::new(Strobe {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            frequency_hz: num(p, "frequency", 5.0),
            duty_cycle: num(p, "duty_cycle", 0.3),
            decay_seconds: num(p, "decay", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "flash" => Box::new(Flash {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            duration_seconds: num(p, "duration", 0.2) as f64,
            decay_seconds: num(p, "decay", 0.0) as f64,
            intensity: num(p, "intensity", 1.0),
        }),
        "bounce" => Box::new(Bounce {
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.5),
            width: num(p, "width", 0.08),
            tail: num(p, "tail", 0.2),
            intensity: num(p, "intensity", 1.0),
            ease: num(p, "ease", 0.0),
        }),
        "chase" => Box::new(Chase {
            track: track(p, grid, Axis::Rig),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 15.0),
            size: integer(p, "size", 5) as usize,
            count: integer(p, "count", 1) as usize,
            tail: num(p, "tail", 0.0),
            direction: direction(p, "direction", Direction::LeftToRight),
            stagger: num(p, "stagger", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "bar_chase" => Box::new(BarChase {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 2.0),
            size: integer(p, "size", 1) as usize,
            tail: num(p, "tail", 1.0),
            direction: direction(p, "direction", Direction::LeftToRight),
            intensity: num(p, "intensity", 1.0),
        }),
        "wipe" => Box::new(Wipe {
            track: track(p, grid, Axis::Rig),
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.5),
            softness: num(p, "softness", 0.0),
            ping_pong: flag(p, "ping_pong", false),
            direction: direction(p, "direction", Direction::LeftToRight),
            intensity: num(p, "intensity", 1.0),
        }),
        "mirror" => Box::new(Mirror {
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.3),
            width: num(p, "width", 0.1),
            additive: flag(p, "additive", false),
            intensity: num(p, "intensity", 1.0),
        }),
        "center_out" => Box::new(CenterOut {
            color: color(p, "color", Pixel::new(255, 255, 255, 0)),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.5),
            width: num(p, "width", 0.1),
            softness: num(p, "softness", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        // Was its own effect; inward is just center_out run backwards.
        "outside_in" => Box::new(CenterOut {
            color: color(p, "color", Pixel::new(255, 255, 255, 0)),
            background: color(p, "background", Pixel::BLACK),
            speed: -num(p, "speed", 0.5),
            width: num(p, "width", 0.1),
            softness: num(p, "softness", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "alternate" => Box::new(Alternate {
            color_a: color(p, "color_a", WHITE),
            color_b: color(p, "color_b", Pixel::BLACK),
            speed: num(p, "speed", 1.0),
            group_size: integer(p, "group_size", 5) as usize,
            waveform: waveform(p, "waveform", Waveform::Square),
            intensity: num(p, "intensity", 1.0),
        }),
        "comet" => Box::new(Comet {
            track: track(p, grid, Axis::Rig),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.4),
            tail: num(p, "tail", 0.2),
            count: integer(p, "count", 1) as usize,
            direction: direction(p, "direction", Direction::LeftToRight),
            stagger: num(p, "stagger", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "circle" => Box::new(Circle {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            center_x: num(p, "center_x", 0.5),
            center_y: num(p, "center_y", 0.5),
            speed: num(p, "speed", 0.4),
            rings_per_second: num(p, "rings_per_second", 0.5),
            width: num(p, "width", 0.25),
            aspect: num(p, "aspect", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "meter" => Box::new(Meter {
            grid: grid.to_vec(),
            color: color(p, "color", grey(160)),
            background: color(p, "background", Pixel::BLACK),
            tip: color(p, "tip", WHITE),
            level: num(p, "level", 0.7),
            bounce: num(p, "bounce", 0.15),
            speed: num(p, "speed", 0.8),
            waveform: waveform(p, "waveform", Waveform::Sine),
            intensity: num(p, "intensity", 1.0),
        }),
        "sparkle" => Box::new(Sparkle {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            density: num(p, "density", 0.15),
            speed: num(p, "speed", 20.0),
            decay: num(p, "decay", 0.0),
            hue_spread: num(p, "hue_spread", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "lightning" => Box::new(Lightning {
            grid: grid.to_vec(),
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            strike_chance: num(p, "strike_chance", 0.08),
            decay: num(p, "decay", 8.0),
            spill: num(p, "spill", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "rainbow" => Box::new(Rainbow {
            speed: num(p, "speed", 0.2),
            spread: num(p, "spread", 1.0),
            offset: num(p, "offset", 0.0),
            saturation: num(p, "saturation", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "random" => Box::new(Randomize {
            speed: num(p, "speed", 2.0),
            color_a: color(p, "color_a", Pixel::new(255, 0, 0, 0)),
            color_b: color(p, "color_b", Pixel::new(0, 80, 255, 0)),
            blend: num(p, "blend", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "fire" => Box::new(Fire {
            grid: grid.to_vec(),
            background: color(p, "background", Pixel::BLACK),
            ember: color(p, "ember", grey(50)),
            flame: color(p, "flame", grey(160)),
            tip: color(p, "tip", WHITE),
            height: num(p, "height", 0.75),
            turbulence: num(p, "turbulence", 0.6),
            speed: num(p, "speed", 2.5),
            lean: num(p, "lean", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "water" => Box::new(Water {
            projection: Projection::new(grid, num(p, "angle", 0.0)),
            deep: color(p, "deep", Pixel::new(0, 5, 20, 0)),
            surface: color(p, "surface", Pixel::new(0, 90, 130, 0)),
            crest: color(p, "crest", Pixel::new(210, 250, 255, 80)),
            spray: color(p, "spray", Pixel::new(240, 250, 255, 100)),
            speed: num(p, "speed", 0.5),
            choppiness: num(p, "choppiness", 0.4),
            scale: num(p, "scale", 4.0),
            foam: num(p, "foam", 0.15),
            intensity: num(p, "intensity", 1.0),
        }),
        "lava" => Box::new(Lava {
            projection: Projection::new(grid, num(p, "angle", 0.0)),
            rock: color(p, "rock", Pixel::new(25, 8, 5, 0)),
            glow: color(p, "glow", Pixel::new(200, 40, 0, 0)),
            hot: color(p, "hot", Pixel::new(255, 220, 90, 20)),
            speed: num(p, "speed", 0.2),
            crust: num(p, "crust", 0.55),
            scale: num(p, "scale", 3.0),
            softness: num(p, "softness", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "aurora" => Box::new(Aurora {
            grid: grid.to_vec(),
            speed: num(p, "speed", 0.15),
            scale: num(p, "scale", 2.0),
            color_a: color(p, "color_a", Pixel::new(20, 230, 120, 0)),
            color_b: color(p, "color_b", Pixel::new(150, 60, 230, 0)),
            floor: num(p, "floor", 0.25),
            intensity: num(p, "intensity", 1.0),
        }),
        "plasma" => Box::new(Plasma {
            projection: Projection::new(grid, num(p, "angle", 0.0)),
            speed: num(p, "speed", 0.5),
            scale: num(p, "scale", 3.0),
            color_a: color(p, "color_a", Pixel::new(255, 0, 120, 0)),
            color_b: color(p, "color_b", Pixel::new(0, 160, 255, 0)),
            complexity: num(p, "complexity", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "particles" => Box::new(Particles {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            density: num(p, "density", 0.15),
            speed: num(p, "speed", 3.0),
            scale: num(p, "scale", 10.0),
            tail: num(p, "tail", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        // Was its own effect: particles falling, with these constants.
        "rain" => Box::new(Particles {
            grid: grid.to_vec(),
            color: color(p, "color", DROPLET),
            background: color(p, "background", Pixel::BLACK),
            density: num(p, "density", 0.15),
            speed: num(p, "speed", 3.0),
            scale: num(p, "scale", 10.0),
            tail: num(p, "tail", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        // Was its own effect: the same thing rising, hence the negative speed.
        "embers" => Box::new(Particles {
            grid: grid.to_vec(),
            color: color(p, "color", EMBER),
            background: color(p, "background", Pixel::BLACK),
            density: num(p, "density", 0.15),
            speed: -num(p, "speed", 1.0),
            scale: num(p, "scale", 8.0),
            tail: num(p, "tail", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "ripple" => Box::new(Ripple {
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            period: num(p, "period", 3.0),
            frequency: num(p, "frequency", 8.0),
            speed: num(p, "speed", 6.0),
            decay: num(p, "decay", 1.5),
            reach: num(p, "reach", 0.5),
            scatter: num(p, "scatter", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "wind" => Box::new(Wind {
            projection: Projection::new(grid, num(p, "angle", 0.0)),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.4),
            width: num(p, "width", 0.3),
            sway: num(p, "sway", 0.8),
            gustiness: num(p, "gustiness", 0.6),
            gust_rate: num(p, "gust_rate", 0.4),
            count: integer(p, "count", 1) as usize,
            intensity: num(p, "intensity", 1.0),
        }),
        "charge" => Box::new(Charge {
            grid: grid.to_vec(),
            duration_seconds: num(p, "duration", 5.0) as f64,
            color_a: color(p, "color_a", grey(90)),
            color_b: color(p, "color_b", WHITE),
            flash_color: color(p, "flash_color", Pixel::new(255, 255, 255, 255)),
            flash_seconds: num(p, "flash", 0.35) as f64,
            background: color(p, "background", Pixel::BLACK),
            shake: num(p, "shake", 0.25),
            acceleration: num(p, "acceleration", 1.8),
            intensity: num(p, "intensity", 1.0),
        }),
        "equalizer" => Box::new(Equalizer {
            grid: grid.to_vec(),
            color_a: color(p, "color_a", grey(120)),
            color_b: color(p, "color_b", WHITE),
            peak_color: color(p, "peak_color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 1.5),
            hold_seconds: num(p, "hold", 1.2),
            peak_fall: num(p, "peak_fall", 0.5),
            floor: num(p, "floor", 0.1),
            intensity: num(p, "intensity", 1.0),
        }),
        "shockwave" => Box::new(Shockwave {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            origin: num(p, "origin", 0.5),
            speed: num(p, "speed", 1.2),
            width: num(p, "width", 0.08),
            decay: num(p, "decay", 1.5),
            compression: num(p, "compression", 0.7),
            bounces: integer(p, "bounces", 1) as usize,
            period: num(p, "period", 2.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "fireworks" => Box::new(Fireworks {
            grid: grid.to_vec(),
            rate: num(p, "rate", 1.2),
            sparks: integer(p, "sparks", 14) as usize,
            rise_seconds: num(p, "rise", 0.7),
            burst_height: num(p, "burst_height", 0.75),
            spread: num(p, "spread", 0.9),
            gravity: num(p, "gravity", 1.2),
            life_seconds: num(p, "life", 1.6),
            size: num(p, "size", 1.2),
            color_a: color(p, "color_a", WHITE),
            color_b: color(p, "color_b", grey(170)),
            trail_color: color(p, "trail_color", grey(150)),
            background: color(p, "background", Pixel::BLACK),
            intensity: num(p, "intensity", 1.0),
        }),
        "tesla" => Box::new(Tesla {
            grid: grid.to_vec(),
            color: color(p, "color", grey(140)),
            core_color: color(p, "core_color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            rate: num(p, "rate", 2.0),
            life_seconds: num(p, "life", 0.6),
            jitter: num(p, "jitter", 0.35),
            thickness: num(p, "thickness", 0.18),
            crackle: num(p, "crackle", 0.5),
            intensity: num(p, "intensity", 1.0),
        }),
        "glitch" => Box::new(Glitch {
            projection: Projection::new(grid, num(p, "angle", 0.0)),
            color_a: color(p, "color_a", WHITE),
            color_b: color(p, "color_b", grey(140)),
            background: color(p, "background", Pixel::BLACK),
            rate: num(p, "rate", 12.0),
            amount: num(p, "amount", 0.5),
            tear: num(p, "tear", 0.25),
            split: num(p, "split", 0.05),
            dropout: num(p, "dropout", 0.08),
            bands: integer(p, "bands", 8) as usize,
            intensity: num(p, "intensity", 1.0),
        }),
        "matrix" => Box::new(Matrix {
            grid: grid.to_vec(),
            head_color: color(p, "head_color", WHITE),
            trail_color: color(p, "trail_color", grey(120)),
            background: color(p, "background", Pixel::BLACK),
            fall_seconds: num(p, "fall", 2.0),
            tail: num(p, "tail", 0.5),
            count: integer(p, "count", 2) as usize,
            flicker: num(p, "flicker", 0.35),
            variance: num(p, "variance", 0.6),
            intensity: num(p, "intensity", 1.0),
        }),
        "leaves" => Box::new(Leaves {
            color_a: color(p, "color_a", grey(90)),
            color_b: color(p, "color_b", WHITE),
            density: num(p, "density", 0.12),
            speed: num(p, "speed", 1.0),
            scale: num(p, "scale", 6.0),
            background: color(p, "background", Pixel::BLACK),
            direction: direction(p, "direction", Direction::LeftToRight),
            intensity: num(p, "intensity", 1.0),
        }),
        "shape" => Box::new(Shape {
            grid: grid.to_vec(),
            kind: shape_kind(p, "kind", ShapeKind::Star),
            color: color(p, "color", Pixel::new(255, 255, 255, 0)),
            background: color(p, "background", Pixel::BLACK),
            points: integer(p, "points", 6) as usize,
            size: num(p, "size", 0.35),
            thickness: num(p, "thickness", 0.05),
            softness: num(p, "softness", 0.04),
            speed: num(p, "speed", 0.15),
            rotation: num(p, "rotation", 0.0),
            center_x: num(p, "center_x", 0.5),
            center_y: num(p, "center_y", 0.5),
            aspect: num(p, "aspect", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        // A look whose parameters move over time: built by the node
        // editor's modifiers, so not in the effect list.
        "modulate" => {
            let look = p.get("look").cloned().unwrap_or(Value::Null);
            let name = look.get("effect").and_then(Value::as_str).unwrap_or("solid").to_string();
            let child = EffectSpec::new(name, look.get("params").cloned().unwrap_or(Value::Null));
            if depth >= MAX_LAYER_DEPTH {
                build_effect_at(&EffectSpec::new("solid", serde_json::json!({ "intensity": 0.0 })), grid, depth + 1)
            } else {
                Box::new(crate::modulate::Modulated::new(child, crate::modulate::parse_bindings(p), grid, depth))
            }
        }
        // Two looks faded by a mask: built by the node editor.
        "between" => {
            let child = |key: &str| {
                let spec = p.get(key).cloned().unwrap_or(Value::Null);
                let name = spec.get("effect").and_then(Value::as_str).unwrap_or("solid").to_string();
                EffectSpec::new(name, spec.get("params").cloned().unwrap_or(Value::Null))
            };
            if depth >= MAX_LAYER_DEPTH {
                build_effect_at(&EffectSpec::new("solid", serde_json::json!({ "intensity": 0.0 })), grid, depth + 1)
            } else {
                Box::new(crate::paint::Between::new(
                    build_effect_at(&child("mask"), grid, depth + 1),
                    build_effect_at(&child("low"), grid, depth + 1),
                    build_effect_at(&child("high"), grid, depth + 1),
                    num(p, "intensity", 1.0),
                ))
            }
        }
        "zone" => Box::new(Zone {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            left: num(p, "left", 0.0),
            right: num(p, "right", 1.0),
            bottom: num(p, "bottom", 0.0),
            top: num(p, "top", 0.3),
            softness: num(p, "softness", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "disc" => Box::new(Disc {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            center_x: num(p, "center_x", 0.5),
            center_y: num(p, "center_y", 0.5),
            radius: num(p, "radius", 0.3),
            aspect: num(p, "aspect", 1.0),
            softness: num(p, "softness", 0.02),
            intensity: num(p, "intensity", 1.0),
        }),
        "horizon" => Box::new(Horizon {
            grid: grid.to_vec(),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            height: num(p, "height", 0.15),
            hills: num(p, "hills", 0.25),
            hill_count: num(p, "hill_count", 1.5),
            scroll: num(p, "scroll", 0.0),
            softness: num(p, "softness", 0.03),
            intensity: num(p, "intensity", 1.0),
        }),
        // A whole look moved, cut or turned down: built by the node editor
        // around what is plugged into the brick's Look input. With nothing
        // plugged in, there is nothing to show.
        "move" | "levels" | "dim" => {
            let source = match p.get("source").filter(|s| s.get("effect").and_then(Value::as_str).is_some()) {
                Some(spec) if depth < MAX_LAYER_DEPTH => {
                    let name = spec.get("effect").and_then(Value::as_str).unwrap_or("solid").to_string();
                    build_effect_at(&EffectSpec::new(name, spec.get("params").cloned().unwrap_or(Value::Null)), grid, depth + 1)
                }
                _ => build_effect_at(&EffectSpec::new("solid", serde_json::json!({ "intensity": 0.0 })), grid, MAX_LAYER_DEPTH),
            };
            match spec.effect.as_str() {
                "move" => Box::new(crate::transform::Move::new(
                    source,
                    grid,
                    num(p, "offset_x", 0.0),
                    num(p, "offset_y", 0.0),
                    num(p, "scroll_x", 0.0),
                    num(p, "scroll_y", 0.0),
                    flag(p, "wrap", true),
                )),
                "levels" => Box::new(crate::transform::Levels::new(source, num(p, "black_point", 0.3), num(p, "white_point", 0.7))),
                _ => Box::new(crate::transform::Dim::new(source, num(p, "brightness", 0.5))),
            }
        }
        // A shape painted with a colour effect: built by the node editor.
        "paint" => {
            let child = |key: &str| {
                let spec = p.get(key).cloned().unwrap_or(Value::Null);
                let name = spec.get("effect").and_then(Value::as_str).unwrap_or("solid").to_string();
                EffectSpec::new(name, spec.get("params").cloned().unwrap_or(Value::Null))
            };
            if depth >= MAX_LAYER_DEPTH {
                build_effect_at(&EffectSpec::new("solid", serde_json::json!({ "intensity": 0.0 })), grid, depth + 1)
            } else {
                Box::new(crate::paint::Paint::new(
                    build_effect_at(&child("shape"), grid, depth + 1),
                    build_effect_at(&child("color"), grid, depth + 1),
                ))
            }
        }
        "layers" => Box::new(Layers {
            layers: build_layers(p, grid, depth),
            background: color(p, "background", Pixel::BLACK),
        }),
        _ => Box::new(Wave {
            track: track(p, grid, Axis::Rig),
            color: color(p, "color", WHITE),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.3),
            width: num(p, "width", 0.15),
            tail: num(p, "tail", 0.35),
            count: integer(p, "count", 1) as usize,
            direction: direction(p, "direction", Direction::LeftToRight),
            stagger: num(p, "stagger", 0.0),
            intensity: num(p, "intensity", 1.0),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::{Frame, Rig};
    use lighting_effects::RenderContext;
    use serde_json::json;

    fn grid() -> Vec<GridCell> {
        Rig::uniform(10, 60).logical_grid()
    }

    fn render(spec: &EffectSpec, time_seconds: f64, pixels: usize) -> Frame {
        let mut effect = build_effect(spec, &grid());
        let mut frame = Frame::black(pixels);
        let ctx = RenderContext { total_pixels: pixels, time_seconds, frame_index: 0, seed: 0 };
        effect.render(&ctx, &mut frame);
        frame
    }

    #[test]
    fn solid_uses_custom_color_from_params() {
        let spec = EffectSpec::new("solid", json!({ "color": { "r": 10, "g": 20, "b": 30, "w": 40 } }));
        assert_eq!(*render(&spec, 0.0, 5).get(0).unwrap(), Pixel::new(10, 20, 30, 40));
    }

    #[test]
    fn missing_params_fall_back_to_defaults() {
        let _ = build_effect(&EffectSpec::new("wave", Value::Null), &grid());
    }

    #[test]
    fn unknown_effect_falls_back_to_wave() {
        let _ = build_effect(&EffectSpec::new("does-not-exist", Value::Null), &grid());
    }

    #[test]
    fn every_effect_name_builds_and_renders() {
        // Catches an effect added to the picker but never wired into the
        // builder, which would silently render as `wave` instead.
        for name in EFFECT_NAMES {
            let effect = build_effect(&EffectSpec::new(*name, Value::Null), &grid());
            let built = effect.parameters();
            assert_eq!(
                built.get("type").and_then(Value::as_str),
                Some(*name),
                "{name} fell through to the default arm instead of building its own effect"
            );
        }
    }

    #[test]
    fn breath_is_pulse_with_the_breath_curve() {
        // The alias must keep behaving like the effect it replaced.
        let aliased = render(&EffectSpec::new("breath", Value::Null), 2.0, 5);
        let explicit = render(
            &EffectSpec::new(
                "pulse",
                json!({ "waveform": "breath", "speed": 0.12, "color": { "r": 0, "g": 120, "b": 255, "w": 0 } }),
            ),
            2.0,
            5,
        );
        assert_eq!(aliased, explicit);
    }

    #[test]
    fn outside_in_is_center_out_running_backwards() {
        let aliased = render(&EffectSpec::new("outside_in", json!({ "speed": 0.5 })), 0.7, 21);
        let explicit = render(&EffectSpec::new("center_out", json!({ "speed": -0.5 })), 0.7, 21);
        assert_eq!(aliased, explicit);
    }

    #[test]
    fn rain_and_embers_are_particles_travelling_opposite_ways() {
        let rain = render(&EffectSpec::new("rain", Value::Null), 1.0, 600);
        let embers = render(&EffectSpec::new("embers", Value::Null), 1.0, 600);
        assert_ne!(rain, embers, "the two presets must not collapse into the same look");

        let explicit_rain = render(
            // Rain keeps the blue droplets it was saved with; plain particles are white.
            &EffectSpec::new(
                "particles",
                json!({ "speed": 3.0, "scale": 10.0, "density": 0.15, "color": { "r": 60, "g": 130, "b": 220, "w": 40 } }),
            ),
            1.0,
            600,
        );
        assert_eq!(rain, explicit_rain);
    }

    #[test]
    fn a_show_saved_before_the_merge_still_loads() {
        // Old shows carry only the parameters the old effects had; every new
        // one must have a default that reproduces the original look.
        let legacy = [
            EffectSpec::new("breath", json!({ "color": { "r": 0, "g": 120, "b": 255, "w": 0 }, "speed": 0.12 })),
            EffectSpec::new("outside_in", json!({ "speed": 0.5, "width": 0.1 })),
            EffectSpec::new("rain", json!({ "density": 0.15, "speed": 3.0 })),
            EffectSpec::new("embers", json!({ "density": 0.15, "speed": 1.0 })),
            EffectSpec::new("fire", json!({ "height": 0.75, "turbulence": 0.6, "speed": 2.5 })),
        ];
        for spec in legacy {
            let frame = render(&spec, 1.0, 600);
            assert_eq!(frame.len(), 600, "{} failed to load", spec.effect);
        }
    }

    #[test]
    fn intensity_dims_every_effect_that_takes_it() {
        for name in EFFECT_NAMES {
            let full = render(&EffectSpec::new(*name, json!({ "intensity": 1.0 })), 1.0, 600);
            let dim = render(&EffectSpec::new(*name, json!({ "intensity": 0.2 })), 1.0, 600);
            let sum = |f: &Frame| f.iter().map(|p| p.r as u64 + p.g as u64 + p.b as u64 + p.w as u64).sum::<u64>();
            assert!(sum(&dim) <= sum(&full), "{name} got brighter when dimmed");
        }
    }

    fn layer(effect: &str, params: serde_json::Value, blend: &str, opacity: f32) -> serde_json::Value {
        json!({ "effect": effect, "params": params, "blend": blend, "opacity": opacity })
    }

    fn solid(r: u8, g: u8, b: u8) -> serde_json::Value {
        json!({ "color": { "r": r, "g": g, "b": b, "w": 0 }, "intensity": 1.0 })
    }

    #[test]
    fn a_stack_mixes_the_effects_it_names() {
        let spec = EffectSpec::new(
            "layers",
            json!({ "layers": [
                layer("solid", solid(100, 0, 0), "add", 1.0),
                layer("solid", solid(0, 60, 0), "add", 1.0),
            ] }),
        );
        let frame = render(&spec, 0.0, 600);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(100, 60, 0, 0));
    }

    #[test]
    fn a_layer_is_built_with_the_rigs_real_layout() {
        // Fire only burns upward if it was handed the grid. Building it as a
        // layer has to pass the same layout down, or a composite would quietly
        // flatten every grid-aware effect inside it.
        let spec = EffectSpec::new("layers", json!({ "layers": [layer("fire", json!({}), "over", 1.0)] }));
        let frame = render(&spec, 0.5, 600);
        let brightness = |p: &Pixel| p.r as u32 + p.g as u32 + p.b as u32 + p.w as u32;
        let base: u32 = (0..5).map(|row| brightness(frame.get(row).unwrap())).sum();
        let tip: u32 = (55..60).map(|row| brightness(frame.get(row).unwrap())).sum();
        assert!(base > tip, "the base of a column should burn hotter than its tip: {base} vs {tip}");
    }

    #[test]
    fn a_stack_that_contains_itself_stops_instead_of_recursing_forever() {
        // What a hand-edited or corrupted show file can look like.
        let mut nested = json!({ "layers": [layer("solid", solid(10, 0, 0), "add", 1.0)] });
        for _ in 0..12 {
            nested = json!({ "layers": [{ "effect": "layers", "params": nested, "blend": "add", "opacity": 1.0 }] });
        }

        let frame = render(&EffectSpec::new("layers", nested), 0.0, 600);
        // It builds, renders and comes back black rather than blowing the stack:
        // past the depth limit the inner layers are simply not followed.
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn a_stack_only_takes_as_many_layers_as_it_can_render() {
        let many: Vec<serde_json::Value> = (0..40).map(|_| layer("solid", solid(10, 0, 0), "add", 1.0)).collect();
        let frame = render(&EffectSpec::new("layers", json!({ "layers": many })), 0.0, 600);
        assert_eq!(frame.get(0).unwrap().r, 10 * MAX_LAYERS as u8, "only the first {MAX_LAYERS} should land");
    }

    #[test]
    fn an_empty_or_missing_stack_is_harmless() {
        let frame = render(&EffectSpec::new("layers", json!({})), 0.0, 600);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn a_shape_is_built_on_the_rigs_grid() {
        // A four-point star centered on the rig: the middle column is crossed
        // by an arm, the corner of the rig is not.
        let spec = EffectSpec::new(
            "shape",
            json!({ "kind": "star", "points": 4, "size": 0.5, "thickness": 0.06, "softness": 0.0, "speed": 0.0 }),
        );
        let frame = render(&spec, 0.0, 600);

        let middle_column_mid_height = 5 * 60 + 30;
        assert!(frame.get(middle_column_mid_height).unwrap().r > 0, "an arm should cross the middle");
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK, "the bottom corner of the rig should be dark");
    }

    #[test]
    fn a_turning_shape_moves_between_two_moments() {
        let spec = EffectSpec::new("shape", json!({ "kind": "star", "points": 4, "speed": 0.2 }));
        let still = render(&spec, 0.0, 600);
        let later = render(&spec, 1.0, 600);
        assert!(!still.iter().eq(later.iter()));
    }
}
