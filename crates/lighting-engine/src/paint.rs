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
        self.color.render(ctx, &mut self.fill);
        for i in 0..n {
            let (Some(mask), Some(fill)) = (self.mask.get(i), self.fill.get(i)) else { continue };
            let _ = frame.set(i, scaled(fill, level(mask)));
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
        effect.render(&RenderContext { total_pixels: pixels, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);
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
