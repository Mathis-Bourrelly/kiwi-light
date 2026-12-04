//! Looks built the way the node editor builds them — shapes painted with
//! colours, mixes, cut-outs, moving colours — rendered end to end. Each one is a look
//! someone would actually want on the bars, and each checks that the pieces
//! still fit together.

use crate::effect_spec::{build_effect, EffectSpec, EFFECT_NAMES};
use lighting_core::{Frame, GridCell, Pixel, Rig};
use lighting_effects::RenderContext;
use serde_json::{json, Value};

const BARS: usize = 10;
const PIXELS: usize = 60;

/// Effects that fill the rig with colour; every other one draws a shape.
const COLOURS: &[&str] = &["solid", "gradient", "rainbow", "random", "plasma", "aurora", "lava", "water", "noise", "fade"];

fn grid() -> Vec<GridCell> {
    Rig::uniform(BARS as u32, PIXELS).logical_grid()
}

fn render_at(spec: &Value, time_seconds: f64) -> Frame {
    let spec: EffectSpec = serde_json::from_value(spec.clone()).unwrap();
    let mut effect = build_effect(&spec, &grid());
    let mut frame = Frame::black(BARS * PIXELS);
    let ctx = RenderContext { total_pixels: BARS * PIXELS, time_seconds, frame_index: 0, seed: 0 };
    effect.prepare(&ctx);
    effect.render(&ctx, &mut frame);
    frame
}

fn render(spec: &Value) -> Frame {
    render_at(spec, 0.7)
}

fn level(p: &Pixel) -> u8 {
    p.r.max(p.g).max(p.b).max(p.w)
}

fn rgb(r: u8, g: u8, b: u8) -> Value {
    json!({ "r": r, "g": g, "b": b, "w": 0 })
}

/// Fire's colours, laid by brightness: deep red embers, a yellow core.
fn fire_colours() -> Value {
    json!({ "effect": "gradient", "params": { "ramp": "brightness", "start": rgb(200, 0, 0), "end": rgb(255, 220, 60) } })
}

fn painted(shape: Value, colour: Value) -> Value {
    json!({ "effect": "paint", "params": { "shape": shape, "color": colour } })
}

fn layer(look: Value, blend: &str) -> Value {
    json!({ "effect": look["effect"], "params": look["params"], "blend": blend, "opacity": 1.0 })
}

#[test]
fn every_shape_draws_in_white_light_until_it_is_painted() {
    for name in EFFECT_NAMES.iter().filter(|n| !COLOURS.contains(n) && **n != "layers") {
        // Glitch tears the colour channels apart on purpose; the others stay grey.
        if *name == "glitch" {
            continue;
        }
        for time in [0.4, 1.3, 2.9] {
            let frame = render_at(&json!({ "effect": name, "params": {} }), time);
            for p in frame.iter() {
                assert!(p.r == p.g && p.g == p.b, "{name} drew {p:?} at {time}s: a shape's default light is white");
            }
        }
    }
}

#[test]
fn a_white_fire_painted_by_brightness_burns_red_at_the_edges_and_yellow_in_the_core() {
    let fire = render(&painted(json!({ "effect": "fire", "params": {} }), fire_colours()));
    let warmth = |p: &Pixel| p.g as f32 / p.r.max(1) as f32;
    let (mut dim, mut bright) = (Vec::new(), Vec::new());
    for p in fire.iter() {
        assert!(p.b <= p.r && p.b <= 60, "no blue in a fire painted red to yellow: {p:?}");
        match level(p) {
            20..=90 => dim.push(warmth(p)),
            200..=255 => bright.push(warmth(p)),
            _ => {}
        }
    }
    assert!(!dim.is_empty() && !bright.is_empty(), "the flame needs both embers and a core");
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    assert!(mean(&bright) > mean(&dim) + 0.2, "the core should be yellower than the edges: {} vs {}", mean(&bright), mean(&dim));
}

#[test]
fn a_spiral_of_fire_turns_over_the_sea() {
    let spiral = json!({ "effect": "spiral", "params": { "softness": 0.0 } });
    let fire_spiral = painted(spiral.clone(), json!({ "effect": "gradient", "params": { "start": rgb(255, 60, 0), "end": rgb(255, 200, 0) } }));
    let sea = json!({ "effect": "water", "params": {} });
    let look = json!({ "effect": "layers", "params": { "layers": [layer(sea, "add"), layer(fire_spiral, "over")] } });

    let mask = render(&spiral);
    let frame = render(&look);
    let (mut arms, mut sea_pixels) = (0, 0);
    for (m, p) in mask.iter().zip(frame.iter()) {
        if level(m) == 255 {
            assert!(p.r > p.b, "an arm should burn: {p:?}");
            arms += 1;
        } else if level(m) == 0 {
            assert!(p.b >= p.r, "between the arms is the sea: {p:?}");
            sea_pixels += 1;
        }
    }
    assert!(arms > 20 && sea_pixels > 20, "{arms} arm pixels, {sea_pixels} sea pixels");
}

#[test]
fn a_beam_cut_out_of_a_rainbow_leaves_a_dark_band_sweeping_through_it() {
    let beam = json!({ "effect": "beam", "params": { "softness": 0.0, "width": 0.2 } });
    let rainbow = json!({ "effect": "rainbow", "params": {} });
    let look = json!({ "effect": "layers", "params": { "layers": [layer(rainbow.clone(), "add"), layer(beam.clone(), "cut")] } });

    let band = render(&beam);
    let alone = render(&rainbow);
    let cut = render(&look);
    let mut holes = 0;
    for i in 0..cut.len() {
        let (b, r, c) = (band.get(i).unwrap(), alone.get(i).unwrap(), cut.get(i).unwrap());
        if level(b) == 255 {
            assert_eq!(*c, Pixel::BLACK, "the beam punches a hole");
            holes += 1;
        } else if level(b) == 0 {
            assert_eq!(c, r, "outside the beam the rainbow is untouched");
        }
    }
    assert!(holes > 0);
}

#[test]
fn a_rainbow_bounce_lands_on_each_side_in_turn() {
    // A round trip a second: half a second to cross the rig.
    let look = painted(json!({ "effect": "bounce", "params": { "speed": 1.0, "ease": 0.6 } }), json!({ "effect": "rainbow", "params": {} }));
    let brightest_bar = |time: f64| {
        let frame = render_at(&look, time);
        let mut totals = [0u32; BARS];
        for (i, p) in frame.iter().enumerate() {
            totals[i / PIXELS] += level(p) as u32;
        }
        (0..BARS).max_by_key(|b| totals[*b]).unwrap()
    };
    let (first, second, third) = (brightest_bar(0.0), brightest_bar(0.5), brightest_bar(1.0));
    assert!(first.abs_diff(second) >= BARS - 2, "half a second later it is across the rig: bar {first} then {second}");
    assert_eq!(first, third, "a second later it is back");
}

#[test]
fn a_driven_brightness_gradient_still_reads_the_shape_it_paints() {
    // A modifier wraps the colour; the colour must still see the shape.
    let shape = json!({ "effect": "solid", "params": { "color": rgb(128, 128, 128) } });
    let colour = json!({ "effect": "modulate", "params": {
        "look": { "effect": "gradient", "params": { "ramp": "brightness", "start": rgb(255, 0, 0), "end": rgb(0, 0, 255) } },
        "bindings": [{ "path": "/end", "source": { "type": "alternate", "every": 1, "values": [rgb(0, 0, 255)] } }]
    } });
    let frame = render(&painted(shape, colour));
    let first = *frame.get(0).unwrap();
    assert!(first.r > 40 && first.b > 40, "half-bright grey reads half-way along the ramp: {first:?}");
    assert!(frame.iter().all(|p| *p == first), "by brightness, not by place: an even grey is one colour");
}

#[test]
fn on_its_own_a_brightness_gradient_shows_its_ramp() {
    let frame = render(&json!({ "effect": "gradient", "params": { "ramp": "brightness" } }));
    assert_ne!(frame.get(0), frame.get(frame.len() - 1), "with no shape to read it lies as bands");
}
