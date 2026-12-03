use serde_json::{json, Value};

use crate::cue::{Cue, Transition};
use crate::effect_spec::EffectSpec;
use crate::preset::Preset;

/// The standard tournament cue templates (docs section 66), wired to concrete
/// effects. Templates stay editable — this is just a sensible starting show.
pub fn tournament_cues() -> Vec<Cue> {
    vec![
        Cue::new(
            "WAITING",
            EffectSpec::new("solid", json!({ "color": { "r": 0, "g": 30, "b": 70, "w": 0 } })),
            Transition::Cut,
        ),
        Cue::new(
            "COUNTDOWN",
            EffectSpec::new("pulse", json!({ "color": { "r": 255, "g": 30, "b": 0, "w": 0 }, "speed": 1.5 })),
            Transition::Fade { duration_seconds: 0.5 },
        ),
        Cue::new(
            "MATCH_START",
            EffectSpec::new(
                "wave",
                json!({ "color": { "r": 0, "g": 80, "b": 255, "w": 20 }, "speed": 1.4, "width": 0.15, "tail": 0.35, "intensity": 1.0 }),
            ),
            Transition::Fade { duration_seconds: 0.5 },
        ),
        Cue::new(
            "GAMEPLAY",
            EffectSpec::new("fire", json!({ "height": 0.75, "turbulence": 0.6, "speed": 2.5 })),
            Transition::Fade { duration_seconds: 1.0 },
        ),
        Cue::new(
            "ROUND_WIN",
            EffectSpec::new("flash", json!({ "color": { "r": 255, "g": 210, "b": 60, "w": 60 }, "duration": 0.4 })),
            Transition::Cut,
        ),
        Cue::new(
            "ROUND_LOSS",
            EffectSpec::new("solid", json!({ "color": { "r": 60, "g": 0, "b": 0, "w": 0 } })),
            Transition::Fade { duration_seconds: 0.5 },
        ),
        Cue::new(
            "MATCH_WIN",
            EffectSpec::new("sparkle", json!({ "color": { "r": 255, "g": 215, "b": 90, "w": 60 }, "density": 0.25 })),
            Transition::Fade { duration_seconds: 1.0 },
        ),
        Cue::new(
            "BREAK",
            EffectSpec::new("solid", json!({ "color": { "r": 40, "g": 35, "b": 25, "w": 20 } })),
            Transition::Fade { duration_seconds: 1.0 },
        ),
    ]
}


// ---------------------------------------------------------------- presets

/// A color, the way every effect takes one.
fn rgb(r: u8, g: u8, b: u8) -> Value {
    json!({ "r": r, "g": g, "b": b, "w": 0 })
}

const BLACK: fn() -> Value = || json!({ "r": 0, "g": 0, "b": 0, "w": 0 });

/// One entry in a stack: an effect, how it mixes in, and how much of it lands.
fn layer(effect: &str, params: Value, blend: &str, opacity: f64) -> Value {
    json!({ "effect": effect, "params": params, "blend": blend, "opacity": opacity })
}

/// A stack of layers as an effect spec.
fn stack(layers: Vec<Value>) -> EffectSpec {
    EffectSpec::new("layers", json!({ "background": BLACK(), "layers": layers }))
}

/// The looks a new show starts with (docs section 65: presets are the reusable
/// half of the library, cues being the ones a show walks through).
///
/// These lean on the two things a single effect cannot do on its own: a ramp
/// laid over the rig at an angle, and one effect used as a mask over another.
/// A mask is the part worth knowing about — `multiply` lets a dark effect take
/// light *away*, so a strobe, a wipe or a spinning wedge can cut a texture
/// that knows nothing about any of them.
pub fn default_presets() -> Vec<Preset> {
    vec![
        // A wedge of light going round, the way a real one does: the beam is a
        // conic ramp used as a mask, so the color underneath is untouched and
        // can be anything.
        Preset::new(
            "Lighthouse",
            stack(vec![
                layer("solid", json!({ "color": rgb(255, 170, 60), "intensity": 1.0 }), "add", 1.0),
                layer(
                    "gradient",
                    json!({ "ramp": "sweep", "start": rgb(255, 255, 255), "end": rgb(4, 4, 6), "repeat": 1.0, "speed": 0.12, "ping_pong": true, "center_x": 0.5, "center_y": 0.5, "angle": 0, "offset": 0.0, "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // Diagonal stripes travelling: one gradient, no stack. Impossible
        // before the ramp could be turned to an angle of its own.
        Preset::new(
            "Barber Pole",
            EffectSpec::new(
                "gradient",
                json!({ "ramp": "bands", "angle": 45, "start": rgb(255, 255, 255), "end": rgb(190, 0, 40), "repeat": 6.0, "speed": 0.45, "offset": 0.0, "ping_pong": false, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
            ),
        ),
        // Two ramps at right angles, one multiplied by the other: a grid that
        // drifts, out of two effects that each only know about stripes.
        Preset::new(
            "Cross Hatch",
            stack(vec![
                layer(
                    "gradient",
                    json!({ "ramp": "bands", "angle": 0, "start": rgb(0, 200, 255), "end": rgb(10, 0, 60), "repeat": 4.0, "speed": 0.2, "ping_pong": true, "offset": 0.0, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
                    "add",
                    1.0,
                ),
                layer(
                    "gradient",
                    json!({ "ramp": "bands", "angle": 90, "start": rgb(255, 255, 255), "end": rgb(40, 40, 40), "repeat": 4.0, "speed": -0.15, "ping_pong": true, "offset": 0.0, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // A texture that hard-flickers: the strobe is the mask, so what is
        // flickering stays a moving plasma rather than a flat color.
        Preset::new(
            "Strobe Veil",
            stack(vec![
                layer("plasma", json!({ "speed": 0.4, "scale": 2.5, "color_a": rgb(255, 0, 120), "color_b": rgb(0, 160, 255), "complexity": 1.2, "intensity": 1.0 }), "add", 1.0),
                layer(
                    "strobe",
                    json!({ "color": json!({ "r": 255, "g": 255, "b": 255, "w": 255 }), "background": BLACK(), "frequency": 6.0, "duty_cycle": 0.28, "decay": 0.35, "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // Blocks of the rig lit and dark, marching along it: the split comes
        // from an alternate used as a mask over one warm wash, so the wash
        // underneath can be changed without touching the pattern.
        Preset::new(
            "Checker Chase",
            stack(vec![
                layer(
                    "gradient",
                    json!({ "ramp": "bands", "angle": 90, "start": rgb(255, 180, 90), "end": rgb(255, 240, 220), "repeat": 1.0, "speed": 0.0, "ping_pong": false, "offset": 0.0, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
                    "add",
                    1.0,
                ),
                layer(
                    "alternate",
                    json!({ "color_a": rgb(255, 255, 255), "color_b": rgb(10, 10, 10), "speed": 0.5, "group_size": 8, "waveform": "square", "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // A slow color wash with every pixel shimmering on its own: `random`
        // is the mask, which is the cheapest way to make a flat wash look lit
        // rather than painted.
        Preset::new(
            "Twinkle Wash",
            stack(vec![
                layer(
                    "gradient",
                    json!({ "ramp": "bands", "angle": 20, "start": rgb(120, 80, 255), "end": rgb(255, 120, 180), "repeat": 1.0, "speed": 0.06, "ping_pong": true, "offset": 0.0, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
                    "add",
                    1.0,
                ),
                layer(
                    "random",
                    json!({ "speed": 6.0, "color_a": rgb(90, 90, 90), "color_b": rgb(255, 255, 255), "blend": 1.0, "intensity": 1.0 }),
                    "multiply",
                    0.8,
                ),
            ]),
        ),
        // A soft band of light crossing the rig, uncovering a rainbow as it
        // goes. The wipe never touches a color — it only says where the light
        // is allowed to be.
        Preset::new(
            "Reveal Sweep",
            stack(vec![
                layer("rainbow", json!({ "speed": 0.1, "spread": 1.0, "offset": 0.0, "saturation": 1.0, "intensity": 1.0 }), "add", 1.0),
                layer(
                    "wipe",
                    json!({ "color": json!({ "r": 255, "g": 255, "b": 255, "w": 255 }), "background": BLACK(), "speed": 0.25, "softness": 0.45, "ping_pong": true, "direction": "left_to_right", "axis": "rig", "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // The whole rig beating from the middle out: a radial ramp for the
        // shape of it, a breath pulse for the beat.
        Preset::new(
            "Heartbeat",
            stack(vec![
                layer(
                    "gradient",
                    json!({ "ramp": "rings", "start": rgb(255, 40, 60), "end": rgb(30, 0, 10), "repeat": 1.0, "speed": 0.0, "ping_pong": false, "offset": 0.0, "angle": 0, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
                    "add",
                    1.0,
                ),
                layer(
                    "pulse",
                    json!({ "color": rgb(255, 255, 255), "background": json!({ "r": 40, "g": 40, "b": 40, "w": 0 }), "speed": 1.1, "waveform": "breath", "floor": 0.25, "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // A stack inside a stack: three strokes fan out together, and the
        // whole fan is then dimmed toward the edges as one thing. Nesting is
        // what lets a group be treated as a single object.
        Preset::new(
            "Prism Fan",
            stack(vec![
                layer(
                    "layers",
                    json!({
                        "background": BLACK(),
                        "layers": [
                            layer("shape", json!({ "kind": "line", "color": rgb(255, 40, 120), "background": BLACK(), "points": 2, "size": 0.5, "thickness": 0.025, "softness": 0.05, "speed": 0.07, "rotation": 0.0, "center_x": 0.5, "center_y": 0.5, "aspect": 1.0, "intensity": 1.0 }), "add", 1.0),
                            layer("shape", json!({ "kind": "line", "color": rgb(60, 220, 255), "background": BLACK(), "points": 2, "size": 0.5, "thickness": 0.025, "softness": 0.05, "speed": 0.07, "rotation": 0.11, "center_x": 0.5, "center_y": 0.5, "aspect": 1.0, "intensity": 1.0 }), "add", 1.0),
                            layer("shape", json!({ "kind": "line", "color": rgb(255, 220, 80), "background": BLACK(), "points": 2, "size": 0.5, "thickness": 0.025, "softness": 0.05, "speed": 0.07, "rotation": 0.22, "center_x": 0.5, "center_y": 0.5, "aspect": 1.0, "intensity": 1.0 }), "add", 1.0),
                        ]
                    }),
                    "add",
                    1.0,
                ),
                layer(
                    "gradient",
                    json!({ "ramp": "rings", "start": rgb(255, 255, 255), "end": rgb(50, 50, 60), "repeat": 1.0, "speed": 0.0, "ping_pong": false, "offset": 0.0, "angle": 0, "center_x": 0.5, "center_y": 0.5, "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // Broken transmission: a glitch, cut by a slow strobe so it drops out
        // entirely now and then rather than tearing at a constant rate.
        Preset::new(
            "Signal Lost",
            stack(vec![
                layer(
                    "glitch",
                    json!({ "color_a": rgb(255, 0, 90), "color_b": rgb(0, 220, 255), "background": BLACK(), "rate": 10.0, "amount": 0.6, "tear": 0.3, "split": 0.06, "dropout": 0.1, "bands": 8, "intensity": 1.0 }),
                    "add",
                    1.0,
                ),
                layer(
                    "strobe",
                    json!({ "color": json!({ "r": 255, "g": 255, "b": 255, "w": 255 }), "background": json!({ "r": 20, "g": 20, "b": 20, "w": 0 }), "frequency": 1.6, "duty_cycle": 0.7, "decay": 0.5, "intensity": 1.0 }),
                    "multiply",
                    1.0,
                ),
            ]),
        ),
        // The two plain ones a rig actually needs and nothing shipped: a calm
        // thing to leave up between matches, and a warm house wash.
        Preset::new(
            "Standby",
            EffectSpec::new(
                "gradient",
                json!({ "ramp": "bands", "angle": 90, "start": rgb(0, 10, 40), "end": rgb(0, 60, 120), "repeat": 1.0, "speed": 0.04, "ping_pong": true, "offset": 0.0, "center_x": 0.5, "center_y": 0.5, "intensity": 0.7 }),
            ),
        ),
        Preset::new(
            "House Amber",
            EffectSpec::new("solid", json!({ "color": json!({ "r": 255, "g": 160, "b": 60, "w": 40 }), "intensity": 0.45 })),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect_spec::build_effect;
    use lighting_core::{Frame, GridCell, Pixel};
    use lighting_effects::RenderContext;

    fn grid(columns: usize, rows: usize) -> Vec<GridCell> {
        (0..columns)
            .flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows }))
            .collect()
    }

    /// A preset whose JSON has a typo does not fail — the builder falls back to
    /// defaults, or to a black stack — so the only way to catch one is to run
    /// it and look at whether any light came out.
    #[test]
    fn every_built_in_preset_puts_light_on_the_rig() {
        let grid = grid(10, 60);

        for preset in default_presets() {
            let mut effect = build_effect(&preset.effect, &grid);
            let mut lit = false;

            // Several moments, because some of them are dark between beats:
            // a strobe, a lightning strike or a wipe is legitimately black at
            // the instant it is sampled.
            for step in 0..12 {
                let ctx = RenderContext {
                    total_pixels: grid.len(),
                    time_seconds: step as f64 * 0.37,
                    frame_index: step,
                    seed: 0x5EED,
                    beat: step as f64 * 0.74,
                };
                let mut frame = Frame::black(grid.len());
                effect.render(&ctx, &mut frame);
                if (0..grid.len()).any(|i| frame.get(i).copied().unwrap_or(Pixel::BLACK) != Pixel::BLACK) {
                    lit = true;
                    break;
                }
            }

            assert!(lit, "preset \"{}\" never lit a single pixel", preset.name);
        }
    }

    #[test]
    fn built_in_preset_names_are_distinct() {
        let mut names: Vec<String> = default_presets().into_iter().map(|preset| preset.name).collect();
        names.sort();
        let total = names.len();
        names.dedup();
        assert_eq!(names.len(), total, "two built-in presets share a name");
    }
}
