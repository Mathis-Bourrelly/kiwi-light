use lighting_core::{Frame, GridCell, Pixel};
use lighting_effects::{Effect, RenderContext};
use serde_json::Value;

/// Effects that draw along one line: the rig taken as one long string of
/// pixels, bar after bar.
///
/// Read pixel by pixel, that line climbs each bar before moving on to the
/// next, so whatever they draw leans: a rainbow's bands, a bounce's head
/// tilt across each bar. Held straight, each pixel instead reads the line at
/// its own place on the rig — its bar, and its height at an angle — so at 0°
/// bands stand straight up every bar.
///
/// These are the ones with a head or bands, read at their brightest across a
/// bar so a thin head still lights it. Textures — water, lava, plasma, wind,
/// glitch — measure each pixel's place themselves instead (`Projection`), to
/// keep their glints and sparks on single pixels.
pub const LINE_EFFECTS: &[&str] = &["bounce", "rainbow", "center_out", "outside_in", "mirror", "ripple", "shockwave"];

/// Effects that run along a line only when their axis is the rig.
pub const RIG_AXIS_EFFECTS: &[&str] = &["wave", "chase", "comet"];

/// Whether an effect draws along the rig's line, and so is held straight.
pub fn draws_along_line(effect: &str, params: &Value) -> bool {
    if LINE_EFFECTS.contains(&effect) {
        return true;
    }
    let along_rig = params.get("axis").and_then(Value::as_str).map_or(true, |axis| axis == "rig");
    RIG_AXIS_EFFECTS.contains(&effect) && along_rig
}

/// Which stretch of the line a pixel shows: the brightest point from `from`
/// to `to`, so a head narrower than the gap between two bars still lights
/// the bar it crosses.
#[derive(Debug, Clone, Copy)]
struct Footprint {
    from: usize,
    to: usize,
    center: usize,
}

pub struct Straight {
    inner: Box<dyn Effect + Send>,
    footprints: Vec<Footprint>,
    line: Frame,
}

impl Straight {
    /// Holds a line effect straight on this grid, turned `angle` degrees: 0
    /// runs left to right with upright bands, 90 runs up the bars.
    pub fn wrap(inner: Box<dyn Effect + Send>, grid: &[GridCell], angle: f32) -> Box<dyn Effect + Send> {
        match Self::footprints(grid, angle) {
            Some(footprints) => Box::new(Self { inner, line: Frame::black(footprints.len()), footprints }),
            None => inner,
        }
    }

    fn footprints(grid: &[GridCell], angle: f32) -> Option<Vec<Footprint>> {
        if grid.len() < 2 {
            return None;
        }
        // Snapped, so 90° runs exactly up the bars and not a hair across them.
        let snap = |v: f32| (v * 1e5).round() / 1e5;
        let (sin, cos) = angle.to_radians().sin_cos();
        let (sin, cos) = (snap(sin), snap(cos));
        let placed: Vec<(f32, f32)> = grid
            .iter()
            .map(|cell| {
                let columns = cell.columns.max(1) as f32;
                let rows = cell.rows.max(1) as f32;
                let x = (cell.column as f32 + 0.5) / columns;
                let y = (cell.row as f32 + 0.5) / rows;
                // Half the room the pixel takes up along the line.
                let half = 0.5 * (cos.abs() / columns + sin.abs() / rows);
                (x * cos + y * sin, half)
            })
            .collect();
        let low = placed.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let high = placed.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let span = high - low;
        // One bar seen side-on: there is no line across it to read.
        if span < 1e-4 {
            return None;
        }
        let last = (grid.len() - 1) as f32;
        let slot = |at: f32| (((at - low) / span).clamp(0.0, 1.0) * last).round() as usize;
        Some(
            placed
                .iter()
                .map(|&(at, half)| Footprint { from: slot(at - half), to: slot(at + half), center: slot(at) })
                .collect(),
        )
    }
}

fn brightness(pixel: &Pixel) -> u32 {
    pixel.r as u32 + pixel.g as u32 + pixel.b as u32 + pixel.w as u32
}

impl Effect for Straight {
    fn prepare(&mut self, ctx: &RenderContext) {
        self.inner.prepare(&RenderContext { total_pixels: self.footprints.len(), ..*ctx });
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        // A frame of another size than the grid: draw it as it comes.
        if frame.len() != self.footprints.len() {
            self.inner.render(ctx, frame);
            return;
        }
        self.line.blackout();
        self.inner.render(&RenderContext { total_pixels: self.line.len(), ..*ctx }, &mut self.line);
        for (i, footprint) in self.footprints.iter().enumerate() {
            let mut best = self.line.get(footprint.center).copied().unwrap_or(Pixel::BLACK);
            for slot in footprint.from..=footprint.to {
                if let Some(pixel) = self.line.get(slot) {
                    if brightness(pixel) > brightness(&best) {
                        best = *pixel;
                    }
                }
            }
            let _ = frame.set(i, best);
        }
    }

    fn reset(&mut self) {
        self.inner.reset();
    }

    fn parameters(&self) -> Value {
        self.inner.parameters()
    }
}

#[cfg(test)]
mod tests {
    use crate::effect_spec::{build_effect, EffectSpec};
    use lighting_core::{Frame, Pixel, Rig};
    use lighting_effects::RenderContext;
    use serde_json::json;

    const BARS: usize = 6;
    const PIXELS: usize = 10;

    fn render(spec: &EffectSpec, time_seconds: f64) -> Frame {
        let grid = Rig::uniform(BARS as u32, PIXELS).logical_grid();
        let mut effect = build_effect(spec, &grid);
        let mut frame = Frame::black(BARS * PIXELS);
        effect.render(&RenderContext { total_pixels: BARS * PIXELS, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);
        frame
    }

    /// The pixels of one bar, foot to tip, wherever the rig puts them.
    fn bar(frame: &Frame, column: usize) -> Vec<Pixel> {
        let grid = Rig::uniform(BARS as u32, PIXELS).logical_grid();
        let mut cells: Vec<(usize, Pixel)> = grid
            .iter()
            .enumerate()
            .filter(|(_, cell)| cell.column == column)
            .map(|(i, cell)| (cell.row, *frame.get(i).unwrap()))
            .collect();
        cells.sort_by_key(|c| c.0);
        cells.into_iter().map(|c| c.1).collect()
    }

    #[test]
    fn a_rainbow_stands_straight_up_every_bar() {
        let frame = render(&EffectSpec::new("rainbow", json!({ "spread": 1.0 })), 0.0);
        for column in 0..BARS {
            let pixels = bar(&frame, column);
            assert!(pixels.iter().all(|p| *p == pixels[0]), "bar {column} is not one colour: {pixels:?}");
        }
        assert_ne!(bar(&frame, 0)[0], bar(&frame, 3)[0]);
    }

    #[test]
    fn a_bounce_lights_whole_bars() {
        let frame = render(&EffectSpec::new("bounce", json!({ "speed": 0.25, "width": 0.05, "tail": 0.0 })), 1.0);
        for column in 0..BARS {
            let pixels = bar(&frame, column);
            assert!(pixels.iter().all(|p| *p == pixels[0]), "bar {column} is cut: {pixels:?}");
        }
        assert!((0..BARS).any(|c| bar(&frame, c)[0] != Pixel::BLACK), "the head shows somewhere");
    }

    #[test]
    fn at_ninety_degrees_the_bands_run_up_the_bars() {
        let frame = render(&EffectSpec::new("rainbow", json!({ "spread": 1.0, "angle": 90 })), 0.0);
        for column in 1..BARS {
            assert_eq!(bar(&frame, column), bar(&frame, 0));
        }
        let first = bar(&frame, 0);
        assert_ne!(first[0], first[PIXELS - 1]);
    }

    #[test]
    fn glassy_water_stands_straight() {
        let frame = render(&EffectSpec::new("water", json!({ "foam": 0.0 })), 0.4);
        for column in 0..BARS {
            let pixels = bar(&frame, column);
            assert!(pixels.iter().all(|p| *p == pixels[0]), "bar {column} leans: {pixels:?}");
        }
    }

    #[test]
    fn water_foam_glints_on_single_pixels_not_whole_bars() {
        let spray = Pixel::new(255, 255, 255, 255);
        let spec = EffectSpec::new("water", json!({ "choppiness": 0.0, "spray": spray }));
        for step in 0..20 {
            let frame = render(&spec, step as f64 * 0.37);
            for column in 0..BARS {
                let pixels = bar(&frame, column);
                let glints = pixels.iter().filter(|p| **p == spray).count();
                assert!(glints < PIXELS, "bar {column} went all foam at step {step}");
            }
        }
    }

    #[test]
    fn a_chase_up_each_bar_is_left_alone() {
        let spec = EffectSpec::new("chase", json!({ "axis": "bar", "size": 2, "speed": 0.0 }));
        let frame = render(&spec, 0.0);
        let pixels = bar(&frame, 0);
        assert!(pixels.iter().any(|p| *p != pixels[0]), "a chase up the bar still runs up it");
    }
}
