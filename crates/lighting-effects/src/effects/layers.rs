use lighting_core::{Frame, Pixel};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::context::RenderContext;
use crate::effect::Effect;

/// How a layer is mixed into what is already there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    /// Light adds up, the way two lamps pointed at the same wall do. The
    /// honest default for putting sparks over a wash — and the one that
    /// saturates to white if you stack too much.
    Add,
    /// The brighter of the two wins, channel by channel. Keeps colors from
    /// washing out to white the way `add` does.
    Lighten,
    /// The layer covers what is under it wherever it is lit, and lets it
    /// through where it is dark. This is what makes a moving shape read as an
    /// object in front of a background rather than as a glow added to it.
    Over,
    /// The layer darkens what is under it — a mask. A white shape on black,
    /// multiplied over a rainbow, cuts that shape out of the rainbow.
    Multiply,
    /// The layer punches a dark hole in what is under it wherever it is lit:
    /// a beam cut out of a rainbow is a dark band sweeping through it.
    Cut,
}

/// One effect in the stack, with how it is mixed in.
pub struct Layer {
    pub effect: Box<dyn Effect + Send>,
    pub blend: Blend,
    /// How much of this layer lands, in [0.0, 1.0].
    pub opacity: f32,
}

/// Several effects playing at once, stacked bottom to top.
///
/// Until now a cue was one effect, so a rig could show a fire *or* a sparkle,
/// never a sparkle over a fire. This is the composite: each layer renders on
/// its own — it has no idea it is in a stack — and the results are mixed. The
/// engine builds the children, so any effect can be a layer, including
/// another stack.
pub struct Layers {
    pub layers: Vec<Layer>,
    /// What the bottom of the stack starts from, before any layer.
    pub background: Pixel,
}

fn channel(base: u8, top: u8, blend: Blend, opacity: f32, coverage: f32) -> u8 {
    let base_f = base as f32;
    let top_f = top as f32;
    let mixed = match blend {
        Blend::Add => base_f + top_f * opacity,
        Blend::Lighten => base_f.max(top_f * opacity),
        // Premultiplied "over": the layer hides what is under it in proportion
        // to how much of the pixel it covers, and adds its own light on top.
        // Taking the opaque part from the layer's own brightness alone would
        // make a dim wash only half-cover the black under it, which is wrong —
        // a dim blue wash over black is a dim blue wash, not a darker one.
        Blend::Over => base_f * (1.0 - opacity * coverage) + top_f * opacity,
        // A mask has no business being transparent where it is dark: dark is
        // precisely where it has to cut the light away.
        Blend::Multiply => base_f + (base_f * top_f / 255.0 - base_f) * opacity,
        Blend::Cut => base_f * (1.0 - opacity * coverage),
    };
    mixed.clamp(0.0, 255.0) as u8
}

/// How present a layer's pixel is, in [0.0, 1.0] — its brightest channel.
///
/// Effects have no alpha channel: they say "black" where they mean "nothing
/// here". Reading coverage from brightness is what lets `over` show a
/// background through the dark parts of the layer above it, without every
/// effect having to grow an opacity map of its own.
fn coverage(pixel: Pixel) -> f32 {
    pixel.r.max(pixel.g).max(pixel.b).max(pixel.w) as f32 / 255.0
}

impl Effect for Layers {
    fn prepare(&mut self, ctx: &RenderContext) {
        for layer in &mut self.layers {
            layer.effect.prepare(ctx);
        }
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        for i in 0..frame.len() {
            let _ = frame.set(i, self.background);
        }

        let mut scratch = Frame::black(frame.len());
        for layer in &mut self.layers {
            let opacity = layer.opacity.clamp(0.0, 1.0);
            if opacity == 0.0 {
                continue;
            }

            // Each layer gets a clean frame: one that painted only half the rig
            // must not inherit the layer below it as its own output, or
            // `multiply` and `over` would read the wrong thing as "its" pixel.
            scratch.blackout();
            layer.effect.render(ctx, &mut scratch);

            for i in 0..frame.len() {
                let base = *frame.get(i).unwrap_or(&Pixel::BLACK);
                let top = *scratch.get(i).unwrap_or(&Pixel::BLACK);
                let covered = coverage(top);

                let mixed = Pixel::new(
                    channel(base.r, top.r, layer.blend, opacity, covered),
                    channel(base.g, top.g, layer.blend, opacity, covered),
                    channel(base.b, top.b, layer.blend, opacity, covered),
                    channel(base.w, top.w, layer.blend, opacity, covered),
                );
                let _ = frame.set(i, mixed);
            }
        }
    }

    fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.effect.reset();
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "layers",
            "background": self.background,
            "layers": self
                .layers
                .iter()
                .map(|layer| json!({
                    "blend": layer.blend,
                    "opacity": layer.opacity,
                    "effect": layer.effect.parameters(),
                }))
                .collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Solid;

    fn ctx() -> RenderContext {
        RenderContext { total_pixels: 4, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn solid(color: Pixel) -> Box<dyn Effect + Send> {
        Box::new(Solid { color, intensity: 1.0 })
    }

    /// Lights only the first pixel, leaving the rest untouched — a stand-in for
    /// any effect that covers part of the rig.
    struct Spot(Pixel);
    impl Effect for Spot {
        fn render(&mut self, _ctx: &RenderContext, frame: &mut Frame) {
            let _ = frame.set(0, self.0);
        }
        fn parameters(&self) -> serde_json::Value {
            json!({ "type": "spot" })
        }
    }

    fn render(layers: Vec<Layer>, background: Pixel) -> Frame {
        let mut effect = Layers { layers, background };
        let mut frame = Frame::black(4);
        effect.render(&ctx(), &mut frame);
        frame
    }

    fn layer(effect: Box<dyn Effect + Send>, blend: Blend, opacity: f32) -> Layer {
        Layer { effect, blend, opacity }
    }

    #[test]
    fn an_empty_stack_shows_its_background() {
        let frame = render(Vec::new(), Pixel::new(10, 20, 30, 0));
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(10, 20, 30, 0));
    }

    #[test]
    fn add_sums_the_light_the_way_two_lamps_do() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(100, 0, 0, 0)), Blend::Add, 1.0),
                layer(solid(Pixel::new(0, 50, 0, 0)), Blend::Add, 1.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(100, 50, 0, 0));
    }

    #[test]
    fn add_saturates_instead_of_wrapping_round_to_dark() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(200, 0, 0, 0)), Blend::Add, 1.0),
                layer(solid(Pixel::new(200, 0, 0, 0)), Blend::Add, 1.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(frame.get(0).unwrap().r, 255);
    }

    #[test]
    fn lighten_keeps_the_brighter_of_the_two() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(200, 30, 0, 0)), Blend::Lighten, 1.0),
                layer(solid(Pixel::new(50, 90, 0, 0)), Blend::Lighten, 1.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 90, 0, 0));
    }

    #[test]
    fn over_covers_where_the_layer_is_lit_and_lets_the_background_through_where_it_is_dark() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(0, 0, 200, 0)), Blend::Over, 1.0),
                layer(Box::new(Spot(Pixel::new(255, 0, 0, 0))), Blend::Over, 1.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 0, 0, 0), "the spot covers the wash");
        assert_eq!(*frame.get(1).unwrap(), Pixel::new(0, 0, 200, 0), "everywhere else the wash shows");
    }

    #[test]
    fn multiply_masks_what_is_under_it() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(200, 200, 200, 0)), Blend::Over, 1.0),
                layer(Box::new(Spot(Pixel::new(255, 0, 0, 0))), Blend::Multiply, 1.0),
            ],
            Pixel::BLACK,
        );
        // Where the mask is white the wash survives; its other channels are cut.
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(200, 0, 0, 0));
        assert_eq!(*frame.get(1).unwrap(), Pixel::BLACK, "and where the mask is dark, nothing gets through");
    }

    #[test]
    fn opacity_scales_how_much_of_a_layer_lands() {
        let frame = render(
            vec![layer(solid(Pixel::new(200, 0, 0, 0)), Blend::Add, 0.5)],
            Pixel::BLACK,
        );
        assert_eq!(frame.get(0).unwrap().r, 100);
    }

    #[test]
    fn a_layer_at_zero_opacity_is_skipped_entirely() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(0, 0, 200, 0)), Blend::Add, 1.0),
                layer(solid(Pixel::new(255, 0, 0, 0)), Blend::Over, 0.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 200, 0));
    }

    #[test]
    fn a_layer_cannot_read_the_one_below_it_as_its_own_output() {
        // The spot only writes pixel 0. Were it handed the wash below it as
        // its starting frame, every other pixel would come back lit and this
        // mask would let the wash straight through instead of cutting it.
        let frame = render(
            vec![
                layer(solid(Pixel::new(0, 0, 200, 0)), Blend::Over, 1.0),
                layer(Box::new(Spot(Pixel::new(255, 255, 255, 0))), Blend::Multiply, 1.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(*frame.get(1).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn the_stack_is_applied_bottom_to_top() {
        let frame = render(
            vec![
                layer(solid(Pixel::new(255, 0, 0, 0)), Blend::Over, 1.0),
                layer(solid(Pixel::new(0, 255, 0, 0)), Blend::Over, 1.0),
            ],
            Pixel::BLACK,
        );
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 255, 0, 0), "the last layer wins");
    }

    #[test]
    fn parameters_report_every_layer() {
        let effect = Layers {
            layers: vec![layer(solid(Pixel::new(1, 2, 3, 0)), Blend::Add, 0.8)],
            background: Pixel::BLACK,
        };
        let params = effect.parameters();
        assert_eq!(params["layers"][0]["blend"], json!("add"));
        assert_eq!(params["layers"][0]["opacity"].as_f64().unwrap() as f32, 0.8);
        assert_eq!(params["layers"][0]["effect"]["type"], json!("solid"));
    }
}
