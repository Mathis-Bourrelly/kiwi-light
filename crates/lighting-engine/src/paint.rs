use lighting_core::{Frame, Pixel};
use lighting_effects::{Effect, RenderContext};
use serde_json::{json, Value};

/// A shape painted with a colour.
///
/// The shape says where the light is and how bright; the colour says what
/// colour it is there. Each pixel takes the colour effect's colour at the
/// shape's brightness — its brightest channel — so the shape's own colour no
/// longer matters: a spiral painted with a gradient turns in the gradient's
/// colours.
pub struct Paint {
    shape: Box<dyn Effect + Send>,
    color: Box<dyn Effect + Send>,
    mask: Frame,
    fill: Frame,
}

impl Paint {
    pub fn new(shape: Box<dyn Effect + Send>, color: Box<dyn Effect + Send>) -> Self {
        Self { shape, color, mask: Frame::black(0), fill: Frame::black(0) }
    }
}

fn level(pixel: &Pixel) -> u32 {
    pixel.r.max(pixel.g).max(pixel.b).max(pixel.w) as u32
}

/// Where a colour laid by brightness reaches full strength: 60% of the
/// shape's light. That colour has already turned the light into colour, dim
/// red to bright yellow; dimming it by the same light again would square the
/// fall-off and leave the body of a flame dull. So the light only fades it
/// out at the dim end — the curve fire had with its own ember, flame and tip.
const FULL_FROM: u32 = 153;

fn lit_level(level: u32) -> u32 {
    (level * 255 / FULL_FROM).min(255)
}

fn scaled(pixel: &Pixel, level: u32) -> Pixel {
    let at = |channel: u8| ((channel as u32 * level + 127) / 255) as u8;
    Pixel::new(at(pixel.r), at(pixel.g), at(pixel.b), at(pixel.w))
}

impl Effect for Paint {
    fn prepare(&mut self, ctx: &RenderContext) {
        self.shape.prepare(ctx);
        self.color.prepare(ctx);
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let n = frame.len();
        if self.mask.len() != n {
            self.mask = Frame::black(n);
            self.fill = Frame::black(n);
        }
        self.mask.blackout();
        self.fill.blackout();
        self.shape.render(ctx, &mut self.mask);
        // A colour laid by brightness reads the shape's light to pick its own.
        self.color.render_lit(ctx, &self.mask, &mut self.fill);
        let by_brightness = self.color.lays_by_brightness();
        for i in 0..n {
            let (Some(mask), Some(fill)) = (self.mask.get(i), self.fill.get(i)) else { continue };
            let light = if by_brightness { lit_level(level(mask)) } else { level(mask) };
            let _ = frame.set(i, scaled(fill, light));
        }
    }

    fn reset(&mut self) {
        self.shape.reset();
        self.color.reset();
    }

    fn parameters(&self) -> Value {
        json!({ "type": "paint", "shape": self.shape.parameters(), "color": self.color.parameters() })
    }
}

#[cfg(test)]
mod tests {
    use crate::effect_spec::{build_effect, EffectSpec};
    use lighting_core::{Frame, Pixel, Rig};
    use lighting_effects::RenderContext;
    use serde_json::json;

    fn render(spec: &EffectSpec, pixels: usize) -> Frame {
        let grid = Rig::uniform(1, pixels).logical_grid();
        let mut effect = build_effect(spec, &grid);
        let mut frame = Frame::black(pixels);
        effect.render(&RenderContext { total_pixels: pixels, time_seconds: 0.0, frame_index: 0, seed: 0 }, &mut frame);
        frame
    }

    #[test]
    fn the_shape_takes_the_colour_of_the_colour_effect() {
        // A dim red shape painted pure green comes out green, at the shape's brightness.
        let spec = EffectSpec::new(
            "paint",
            json!({
                "shape": { "effect": "solid", "params": { "color": { "r": 128, "g": 0, "b": 0, "w": 0 } } },
                "color": { "effect": "solid", "params": { "color": { "r": 0, "g": 200, "b": 0, "w": 0 } } }
            }),
        );
        assert_eq!(*render(&spec, 3).get(1).unwrap(), Pixel::new(0, 100, 0, 0));
    }

    #[test]
    fn where_the_shape_is_dark_nothing_shows() {
        let spec = EffectSpec::new(
            "paint",
            json!({
                "shape": { "effect": "solid", "params": { "intensity": 0.0 } },
                "color": { "effect": "rainbow", "params": {} }
            }),
        );
        assert!(render(&spec, 8).iter().all(|p| *p == Pixel::BLACK));
    }

    #[test]
    fn a_colour_by_brightness_is_not_dimmed_twice() {
        // A grey at 160 picks a colour 63% of the way to yellow and keeps it
        // at full strength: the old fire's flame, not a dim orange.
        let spec = EffectSpec::new(
            "paint",
            json!({
                "shape": { "effect": "solid", "params": { "color": { "r": 160, "g": 160, "b": 160, "w": 0 } } },
                "color": { "effect": "gradient", "params": { "ramp": "brightness", "start": { "r": 255, "g": 0, "b": 0, "w": 0 }, "end": { "r": 255, "g": 200, "b": 0, "w": 0 } } }
            }),
        );
        let flame = *render(&spec, 3).get(1).unwrap();
        assert_eq!(flame.r, 255);
        assert!((120..=130).contains(&flame.g), "{flame:?}");

        // Dim embers still fade towards black.
        let embers = EffectSpec::new(
            "paint",
            json!({
                "shape": { "effect": "solid", "params": { "color": { "r": 50, "g": 50, "b": 50, "w": 0 } } },
                "color": { "effect": "gradient", "params": { "ramp": "brightness", "start": { "r": 255, "g": 0, "b": 0, "w": 0 }, "end": { "r": 255, "g": 200, "b": 0, "w": 0 } } }
            }),
        );
        let ember = *render(&embers, 3).get(1).unwrap();
        assert!((75..=90).contains(&ember.r), "{ember:?}");
    }

    #[test]
    fn a_gradient_colours_a_full_shape_pixel_by_pixel() {
        let gradient = json!({ "effect": "gradient", "params": { "angle": 0, "start": { "r": 255, "g": 0, "b": 0, "w": 0 }, "end": { "r": 0, "g": 0, "b": 255, "w": 0 } } });
        let painted = render(
            &EffectSpec::new("paint", json!({ "shape": { "effect": "solid", "params": { "color": { "r": 255, "g": 255, "b": 255, "w": 0 } } }, "color": gradient })),
            10,
        );
        let alone = render(&EffectSpec::new("gradient", gradient["params"].clone()), 10);
        assert_eq!(painted, alone);
    }
}

/// Two looks, and a mask that fades from one to the other.
///
/// Where the mask is dark the first look shows, where it is bright the
/// second, and in between a mix of the two: a noise cloud drifting between a
/// fire and a sea, each pixel at the cloud's level there.
pub struct Between {
    mask: Box<dyn Effect + Send>,
    low: Box<dyn Effect + Send>,
    high: Box<dyn Effect + Send>,
    intensity: f32,
    frames: [Frame; 3],
}

impl Between {
    pub fn new(mask: Box<dyn Effect + Send>, low: Box<dyn Effect + Send>, high: Box<dyn Effect + Send>, intensity: f32) -> Self {
        Self { mask, low, high, intensity, frames: [Frame::black(0), Frame::black(0), Frame::black(0)] }
    }
}

fn mix(low: &Pixel, high: &Pixel, level: u32, intensity: f32) -> Pixel {
    let at = |a: u8, b: u8| {
        let mixed = (a as u32 * (255 - level) + b as u32 * level + 127) / 255;
        (mixed as f32 * intensity).round().clamp(0.0, 255.0) as u8
    };
    Pixel::new(at(low.r, high.r), at(low.g, high.g), at(low.b, high.b), at(low.w, high.w))
}

impl Effect for Between {
    fn prepare(&mut self, ctx: &RenderContext) {
        self.mask.prepare(ctx);
        self.low.prepare(ctx);
        self.high.prepare(ctx);
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let n = frame.len();
        if self.frames[0].len() != n {
            self.frames = [Frame::black(n), Frame::black(n), Frame::black(n)];
        }
        let [mask, low, high] = &mut self.frames;
        for f in [&mut *mask, &mut *low, &mut *high] {
            f.blackout();
        }
        self.mask.render(ctx, mask);
        self.low.render(ctx, low);
        self.high.render(ctx, high);
        let intensity = self.intensity.clamp(0.0, 1.0);
        for i in 0..n {
            let (Some(m), Some(a), Some(b)) = (mask.get(i), low.get(i), high.get(i)) else { continue };
            let _ = frame.set(i, mix(a, b, level(m), intensity));
        }
    }

    fn reset(&mut self) {
        self.mask.reset();
        self.low.reset();
        self.high.reset();
    }

    fn parameters(&self) -> Value {
        json!({ "type": "between", "mask": self.mask.parameters(), "low": self.low.parameters(), "high": self.high.parameters() })
    }
}

#[cfg(test)]
mod between_tests {
    use crate::effect_spec::{build_effect, EffectSpec};
    use lighting_core::{Frame, Pixel, Rig};
    use lighting_effects::RenderContext;
    use serde_json::json;

    fn render(spec: &EffectSpec, pixels: usize) -> Frame {
        let grid = Rig::uniform(1, pixels).logical_grid();
        let mut effect = build_effect(spec, &grid);
        let mut frame = Frame::black(pixels);
        effect.render(&RenderContext { total_pixels: pixels, time_seconds: 0.3, frame_index: 0, seed: 0 }, &mut frame);
        frame
    }

    fn solid(r: u8, g: u8, b: u8) -> serde_json::Value {
        json!({ "effect": "solid", "params": { "color": { "r": r, "g": g, "b": b, "w": 0 } } })
    }

    #[test]
    fn a_dark_mask_shows_the_low_look_and_a_bright_one_the_high() {
        let dark = render(&EffectSpec::new("between", json!({ "mask": solid(0, 0, 0), "low": solid(200, 0, 0), "high": solid(0, 0, 200) })), 3);
        assert_eq!(*dark.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
        let bright = render(&EffectSpec::new("between", json!({ "mask": solid(255, 255, 255), "low": solid(200, 0, 0), "high": solid(0, 0, 200) })), 3);
        assert_eq!(*bright.get(0).unwrap(), Pixel::new(0, 0, 200, 0));
    }

    #[test]
    fn half_way_is_half_of_each() {
        let half = render(&EffectSpec::new("between", json!({ "mask": solid(128, 128, 128), "low": solid(200, 0, 0), "high": solid(0, 0, 200) })), 3);
        assert_eq!(*half.get(0).unwrap(), Pixel::new(100, 0, 100, 0));
    }

    #[test]
    fn a_noise_mask_between_two_solids_is_the_noise_in_those_colours() {
        let noise = |low: serde_json::Value, high: serde_json::Value| {
            json!({ "effect": "noise", "params": { "low": low, "high": high, "scale": 3.0 } })
        };
        let black = json!({ "r": 0, "g": 0, "b": 0, "w": 0 });
        let white = json!({ "r": 255, "g": 255, "b": 255, "w": 0 });
        let red = json!({ "r": 255, "g": 0, "b": 0, "w": 0 });
        let blue = json!({ "r": 0, "g": 0, "b": 255, "w": 0 });
        let between = render(
            &EffectSpec::new("between", json!({ "mask": noise(black, white), "low": { "effect": "solid", "params": { "color": red } }, "high": { "effect": "solid", "params": { "color": blue } } })),
            30,
        );
        let direct = render(&EffectSpec::new("noise", noise(red, blue)["params"].clone()), 30);
        for i in 0..30 {
            let (a, b) = (between.get(i).unwrap(), direct.get(i).unwrap());
            assert!((a.r as i32 - b.r as i32).abs() <= 2 && (a.b as i32 - b.b as i32).abs() <= 2, "pixel {i}: {a:?} vs {b:?}");
        }
    }
}
