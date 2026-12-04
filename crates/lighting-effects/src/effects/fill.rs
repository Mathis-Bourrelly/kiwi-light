use std::f32::consts::TAU;

use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

// Filled shapes: where the other shapes draw lines and moving things, these
// fill a part of the rig — a band, a round, the ground under a horizon —
// which a colour paints and a Mix puts in front of or behind something else.
//
// Positions are fractions of the rig: x from the leftmost column (0) to the
// rightmost (1), y from the floor end of the bars (0) to the top (1).

/// Where a cell sits, in [0, 1] across the rig and up its column.
fn position(cell: &GridCell) -> (f32, f32) {
    let x = if cell.columns > 1 { cell.column as f32 / (cell.columns - 1) as f32 } else { 0.5 };
    let y = if cell.rows > 1 { cell.row as f32 / (cell.rows - 1) as f32 } else { 0.5 };
    (x, y)
}

/// Fully lit inside (`outside` ≤ 0), fading to nothing over `softness` past the edge.
fn edge(outside: f32, softness: f32) -> f32 {
    if outside <= 0.0 {
        1.0
    } else if softness > 0.0 {
        (1.0 - outside / softness).max(0.0)
    } else {
        0.0
    }
}

fn fill(grid: &[GridCell], frame: &mut Frame, background: Pixel, color: Pixel, intensity: f32, lit: impl Fn(f32, f32) -> f32) {
    for i in 0..frame.len() {
        let Some(cell) = grid.get(i) else { continue };
        let (x, y) = position(cell);
        let _ = frame.set(i, scale_pixel(lerp_pixel(background, color, lit(x, y)), intensity));
    }
}

/// A rectangle of the rig, filled: the lower third, the two outer bars, a
/// band across the middle.
pub struct Zone {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub softness: f32,
    pub intensity: f32,
}

impl Effect for Zone {
    fn render(&mut self, _ctx: &RenderContext, frame: &mut Frame) {
        let (left, right) = (self.left.min(self.right), self.left.max(self.right));
        let (bottom, top) = (self.bottom.min(self.top), self.bottom.max(self.top));
        let softness = self.softness.max(0.0);
        fill(&self.grid, frame, self.background, self.color, self.intensity, |x, y| {
            let outside = (left - x).max(x - right).max(bottom - y).max(y - top);
            edge(outside, softness)
        });
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "zone",
            "color": self.color,
            "background": self.background,
            "left": self.left,
            "right": self.right,
            "bottom": self.bottom,
            "top": self.top,
            "softness": self.softness,
            "intensity": self.intensity,
        })
    }
}

/// A filled round — a sun, a spot, or, centred below the bars, a hill.
pub struct Disc {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// May sit off the rig: below 0 or past 1, only part of it shows.
    pub center_x: f32,
    pub center_y: f32,
    /// In rig heights: 0.5 reaches from the middle to the top.
    pub radius: f32,
    /// Stretches it across the rig: 2 is twice as wide as it is tall.
    pub aspect: f32,
    pub softness: f32,
    pub intensity: f32,
}

impl Effect for Disc {
    fn render(&mut self, _ctx: &RenderContext, frame: &mut Frame) {
        let aspect = self.aspect.max(0.05);
        let radius = self.radius.max(0.0);
        let softness = self.softness.max(0.0);
        let (cx, cy) = (self.center_x, self.center_y);
        fill(&self.grid, frame, self.background, self.color, self.intensity, |x, y| {
            let (dx, dy) = ((x - cx) / aspect, y - cy);
            edge((dx * dx + dy * dy).sqrt() - radius, softness)
        });
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "disc",
            "color": self.color,
            "background": self.background,
            "center_x": self.center_x,
            "center_y": self.center_y,
            "radius": self.radius,
            "aspect": self.aspect,
            "softness": self.softness,
            "intensity": self.intensity,
        })
    }
}

/// The ground under a rolling skyline: everything below a line of hills is
/// lit. The hills can travel sideways, a landscape going by.
pub struct Horizon {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// Where the ground sits at the foot of the valleys, up the bars.
    pub height: f32,
    /// How far the hills rise above that.
    pub hills: f32,
    /// How many hills across the rig.
    pub hill_count: f32,
    /// Rig widths per second the hills travel; negative goes left.
    pub scroll: f32,
    pub softness: f32,
    pub intensity: f32,
}

impl Horizon {
    /// The skyline at `u` (in hills), in [0, 1]: two waves of unrelated
    /// lengths, so it never looks like a plain sine.
    fn profile(u: f32) -> f32 {
        let wave = 0.65 * (TAU * u).sin() + 0.35 * (TAU * 2.7 * u + 1.7).sin();
        (wave + 1.0) / 2.0
    }
}

impl Effect for Horizon {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let travelled = self.scroll * ctx.time_seconds as f32;
        let softness = self.softness.max(0.0);
        let (height, hills, count) = (self.height, self.hills.max(0.0), self.hill_count.max(0.0));
        fill(&self.grid, frame, self.background, self.color, self.intensity, |x, y| {
            let ground = height + hills * Self::profile((x - travelled) * count);
            edge(y - ground, softness)
        });
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "horizon",
            "color": self.color,
            "background": self.background,
            "height": self.height,
            "hills": self.hills,
            "hill_count": self.hill_count,
            "scroll": self.scroll,
            "softness": self.softness,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    const WHITE: Pixel = Pixel { r: 255, g: 255, b: 255, w: 0 };

    fn render(effect: &mut dyn Effect, columns: usize, rows: usize, time: f64) -> (Frame, Vec<GridCell>) {
        let grid = Rig::uniform(columns as u32, rows).logical_grid();
        let mut frame = Frame::black(columns * rows);
        effect.render(&RenderContext { total_pixels: columns * rows, time_seconds: time, frame_index: 0, seed: 0 }, &mut frame);
        (frame, grid)
    }

    fn lit_at(frame: &Frame, grid: &[GridCell], column: usize, row: usize) -> bool {
        let i = grid.iter().position(|c| c.column == column && c.row == row).unwrap();
        frame.get(i).unwrap().r > 127
    }

    #[test]
    fn a_zone_fills_its_rectangle_and_nothing_else() {
        let grid = Rig::uniform(5, 10).logical_grid();
        let mut zone = Zone { grid, color: WHITE, background: Pixel::BLACK, left: 0.0, right: 0.5, bottom: 0.0, top: 0.3, softness: 0.0, intensity: 1.0 };
        let (frame, grid) = render(&mut zone, 5, 10, 0.0);
        assert!(lit_at(&frame, &grid, 0, 0));
        assert!(lit_at(&frame, &grid, 2, 2));
        assert!(!lit_at(&frame, &grid, 3, 0), "right of the zone");
        assert!(!lit_at(&frame, &grid, 0, 5), "above the zone");
    }

    #[test]
    fn a_disc_below_the_bars_makes_a_hill_higher_in_the_middle() {
        let grid = Rig::uniform(11, 10).logical_grid();
        let mut disc = Disc { grid, color: WHITE, background: Pixel::BLACK, center_x: 0.5, center_y: -0.6, radius: 1.0, aspect: 1.0, softness: 0.0, intensity: 1.0 };
        let (frame, grid) = render(&mut disc, 11, 10, 0.0);
        let height = |column| (0..10).filter(|&row| lit_at(&frame, &grid, column, row)).count();
        assert!(height(5) > height(0), "middle {} vs edge {}", height(5), height(0));
        assert!(height(0) > 0);
    }

    #[test]
    fn a_horizon_lights_the_ground_and_its_hills_travel() {
        let grid = Rig::uniform(11, 20).logical_grid();
        let mut horizon = Horizon { grid, color: WHITE, background: Pixel::BLACK, height: 0.2, hills: 0.3, hill_count: 1.5, scroll: 0.2, softness: 0.0, intensity: 1.0 };
        let (first, grid) = render(&mut horizon, 11, 20, 0.0);
        let (later, _) = render(&mut horizon, 11, 20, 1.0);
        for column in 0..11 {
            assert!(lit_at(&first, &grid, column, 0), "the floor end is always ground");
            assert!(!lit_at(&first, &grid, column, 19), "the top is always sky");
        }
        assert_ne!(first, later, "the hills moved");
    }
}
