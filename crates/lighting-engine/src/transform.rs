use lighting_core::{Frame, GridCell, Pixel};
use lighting_effects::{Effect, RenderContext};
use serde_json::{json, Value};

// Bricks that take a whole look and change it: move it, cut its dim light
// away, turn it down. Built by the node editor around whatever is plugged
// into their Look input.

fn level(pixel: &Pixel) -> f32 {
    pixel.r.max(pixel.g).max(pixel.b).max(pixel.w) as f32 / 255.0
}

fn scaled(pixel: &Pixel, factor: f32) -> Pixel {
    let at = |channel: u8| (channel as f32 * factor).round().clamp(0.0, 255.0) as u8;
    Pixel::new(at(pixel.r), at(pixel.g), at(pixel.b), at(pixel.w))
}

fn mixed(a: &Pixel, b: &Pixel, t: f32) -> [f32; 4] {
    let at = |x: u8, y: u8| x as f32 + (y as f32 - x as f32) * t;
    [at(a.r, b.r), at(a.g, b.g), at(a.b, b.b), at(a.w, b.w)]
}

/// A look shifted across and up the rig, still or travelling: a landscape
/// going by, a pattern sliding off one side. With Wrap, what leaves one side
/// comes back on the other; without, the space it leaves is dark.
pub struct Move {
    source: Box<dyn Effect + Send>,
    /// Frame index of each (column, row), for reading the look elsewhere.
    at: Vec<Vec<Option<usize>>>,
    grid: Vec<GridCell>,
    buffer: Frame,
    /// Where it stands, in rig widths and heights.
    pub offset_x: f32,
    pub offset_y: f32,
    /// How fast it travels, in rig widths (heights) per second.
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub wrap: bool,
}

impl Move {
    pub fn new(source: Box<dyn Effect + Send>, grid: &[GridCell], offset_x: f32, offset_y: f32, scroll_x: f32, scroll_y: f32, wrap: bool) -> Self {
        let columns = grid.iter().map(|c| c.column + 1).max().unwrap_or(0);
        let mut at = vec![Vec::new(); columns];
        for (i, cell) in grid.iter().enumerate() {
            let column = &mut at[cell.column];
            if column.len() <= cell.row {
                column.resize(cell.row + 1, None);
            }
            column[cell.row] = Some(i);
        }
        Self { source, at, grid: grid.to_vec(), buffer: Frame::black(0), offset_x, offset_y, scroll_x, scroll_y, wrap }
    }

    /// The look at a whole column and row, wrapped round or dark off the rig.
    fn pixel(&self, column: i64, row: i64) -> Pixel {
        let columns = self.at.len() as i64;
        if columns == 0 {
            return Pixel::BLACK;
        }
        let column = if self.wrap { column.rem_euclid(columns) } else { column };
        if column < 0 || column >= columns {
            return Pixel::BLACK;
        }
        let cells = &self.at[column as usize];
        let rows = cells.len() as i64;
        let row = if self.wrap && rows > 0 { row.rem_euclid(rows) } else { row };
        if row < 0 || row >= rows {
            return Pixel::BLACK;
        }
        cells[row as usize].and_then(|i| self.buffer.get(i).copied()).unwrap_or(Pixel::BLACK)
    }

    /// The look at a point between pixels, blended from the four around it
    /// so a slow scroll glides instead of stepping.
    fn sample(&self, column: f32, row: f32) -> Pixel {
        let (c0, r0) = (column.floor(), row.floor());
        let (fx, fy) = (column - c0, row - r0);
        let (c0, r0) = (c0 as i64, r0 as i64);
        let bottom = mixed(&self.pixel(c0, r0), &self.pixel(c0 + 1, r0), fx);
        let top = mixed(&self.pixel(c0, r0 + 1), &self.pixel(c0 + 1, r0 + 1), fx);
        let at = |k: usize| (bottom[k] + (top[k] - bottom[k]) * fy).round().clamp(0.0, 255.0) as u8;
        Pixel::new(at(0), at(1), at(2), at(3))
    }
}

impl Effect for Move {
    fn prepare(&mut self, ctx: &RenderContext) {
        self.source.prepare(ctx);
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let n = frame.len();
        if self.buffer.len() != n {
            self.buffer = Frame::black(n);
        }
        self.buffer.blackout();
        self.source.render(ctx, &mut self.buffer);
        let t = ctx.time_seconds as f32;
        let (dx, dy) = (self.offset_x + self.scroll_x * t, self.offset_y + self.scroll_y * t);
        for i in 0..n {
            let Some(cell) = self.grid.get(i) else { continue };
            let rows = self.at.get(cell.column).map_or(1, Vec::len) as f32;
            let column = cell.column as f32 - dx * self.at.len() as f32;
            let row = cell.row as f32 - dy * rows;
            let _ = frame.set(i, self.sample(column, row));
        }
    }

    fn reset(&mut self) {
        self.source.reset();
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "move",
            "source": self.source.parameters(),
            "offset_x": self.offset_x,
            "offset_y": self.offset_y,
            "scroll_x": self.scroll_x,
            "scroll_y": self.scroll_y,
            "wrap": self.wrap,
        })
    }
}

/// A look's light remapped: dimmer than Black point goes dark, brighter
/// than White point goes full, what is between spreads over the whole range.
/// Close together, the two make a threshold — a few clouds out of a noise
/// field, a hard mask out of a soft one.
pub struct Levels {
    source: Box<dyn Effect + Send>,
    pub black_point: f32,
    pub white_point: f32,
}

impl Levels {
    pub fn new(source: Box<dyn Effect + Send>, black_point: f32, white_point: f32) -> Self {
        Self { source, black_point, white_point }
    }

    /// The new brightness for a brightness in [0, 1].
    fn remap(&self, light: f32) -> f32 {
        let (black, white) = (self.black_point.clamp(0.0, 1.0), self.white_point.clamp(0.0, 1.0));
        if white <= black {
            return if light > black { 1.0 } else { 0.0 };
        }
        ((light - black) / (white - black)).clamp(0.0, 1.0)
    }
}

impl Effect for Levels {
    fn prepare(&mut self, ctx: &RenderContext) {
        self.source.prepare(ctx);
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        self.source.render(ctx, frame);
        for i in 0..frame.len() {
            let Some(pixel) = frame.get(i).copied() else { continue };
            let light = level(&pixel);
            // The colour stays; only how bright it is changes.
            let next = if light > 0.0 { scaled(&pixel, self.remap(light) / light) } else { Pixel::BLACK };
            let _ = frame.set(i, next);
        }
    }

    fn reset(&mut self) {
        self.source.reset();
    }

    fn parameters(&self) -> Value {
        json!({ "type": "levels", "source": self.source.parameters(), "black_point": self.black_point, "white_point": self.white_point })
    }
}

/// A whole look turned down — and, with a Wave on Brightness, breathing, or
/// fading in and out.
pub struct Dim {
    source: Box<dyn Effect + Send>,
    pub brightness: f32,
}

impl Dim {
    pub fn new(source: Box<dyn Effect + Send>, brightness: f32) -> Self {
        Self { source, brightness }
    }
}

impl Effect for Dim {
    fn prepare(&mut self, ctx: &RenderContext) {
        self.source.prepare(ctx);
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        self.source.render(ctx, frame);
        let amount = self.brightness.clamp(0.0, 1.0);
        for i in 0..frame.len() {
            if let Some(pixel) = frame.get(i).copied() {
                let _ = frame.set(i, scaled(&pixel, amount));
            }
        }
    }

    fn reset(&mut self) {
        self.source.reset();
    }

    fn parameters(&self) -> Value {
        json!({ "type": "dim", "source": self.source.parameters(), "brightness": self.brightness })
    }
}

#[cfg(test)]
mod tests {
    use crate::effect_spec::{build_effect, EffectSpec};
    use lighting_core::{Frame, Pixel, Rig};
    use lighting_effects::RenderContext;
    use serde_json::{json, Value};

    fn render(spec: Value, columns: usize, rows: usize, time: f64) -> (Frame, Vec<lighting_core::GridCell>) {
        let grid = Rig::uniform(columns as u32, rows).logical_grid();
        let spec = EffectSpec::new(spec["effect"].as_str().unwrap(), spec["params"].clone());
        let mut effect = build_effect(&spec, &grid);
        let mut frame = Frame::black(columns * rows);
        effect.render(&RenderContext { total_pixels: columns * rows, time_seconds: time, frame_index: 0, seed: 0 }, &mut frame);
        (frame, grid)
    }

    fn at(frame: &Frame, grid: &[lighting_core::GridCell], column: usize, row: usize) -> Pixel {
        *frame.get(grid.iter().position(|c| c.column == column && c.row == row).unwrap()).unwrap()
    }

    /// The left column lit, the rest dark.
    fn left_bar() -> Value {
        json!({ "effect": "zone", "params": { "left": 0.0, "right": 0.05, "bottom": 0.0, "top": 1.0 } })
    }

    #[test]
    fn move_shifts_a_look_across_and_wraps_it_round() {
        let (frame, grid) = render(json!({ "effect": "move", "params": { "source": left_bar(), "offset_x": 0.25, "wrap": true } }), 4, 3, 0.0);
        assert_eq!(at(&frame, &grid, 0, 0), Pixel::BLACK);
        assert!(at(&frame, &grid, 1, 0).r > 250, "a quarter of four columns is one column over");

        let (round, grid) = render(json!({ "effect": "move", "params": { "source": left_bar(), "offset_x": -0.25, "wrap": true } }), 4, 3, 0.0);
        assert!(at(&round, &grid, 3, 1).r > 250, "off the left side, back on the right");
        let (gone, grid) = render(json!({ "effect": "move", "params": { "source": left_bar(), "offset_x": -0.25, "wrap": false } }), 4, 3, 0.0);
        assert_eq!(at(&gone, &grid, 3, 1), Pixel::BLACK, "without wrap it is gone");
    }

    #[test]
    fn move_scrolls_with_time_and_glides_between_columns() {
        let spec = json!({ "effect": "move", "params": { "source": left_bar(), "scroll_x": 0.25, "wrap": true } });
        let (later, grid) = render(spec.clone(), 4, 3, 2.0);
        assert!(at(&later, &grid, 2, 0).r > 250, "two seconds at a quarter rig a second");
        let (between, grid) = render(spec, 4, 3, 0.5);
        let (a, b) = (at(&between, &grid, 0, 0).r, at(&between, &grid, 1, 0).r);
        assert!(a > 100 && b > 100, "halfway, both columns half lit: {a} {b}");
    }

    #[test]
    fn levels_cut_the_dim_light_and_push_the_bright_to_full() {
        let grey = |level: u8| json!({ "effect": "solid", "params": { "color": { "r": level, "g": level / 2, "b": 0, "w": 0 } } });
        let levels = |source: Value| json!({ "effect": "levels", "params": { "source": source, "black_point": 0.4, "white_point": 0.6 } });
        let (dim, _) = render(levels(grey(80)), 2, 2, 0.0);
        assert_eq!(*dim.get(0).unwrap(), Pixel::BLACK);
        let (bright, _) = render(levels(grey(170)), 2, 2, 0.0);
        let p = *bright.get(0).unwrap();
        assert_eq!(p.r, 255, "brighter than the white point goes full");
        assert!((126..=129).contains(&p.g), "and keeps its colour: {p:?}");
    }

    #[test]
    fn dim_turns_a_whole_look_down() {
        let (frame, _) = render(json!({ "effect": "dim", "params": { "source": { "effect": "solid", "params": { "color": { "r": 200, "g": 100, "b": 0, "w": 0 } } }, "brightness": 0.5 } }), 2, 2, 0.0);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(100, 50, 0, 0));
    }

    #[test]
    fn a_brick_with_nothing_plugged_in_is_dark() {
        for effect in ["move", "levels", "dim"] {
            let (frame, _) = render(json!({ "effect": effect, "params": {} }), 3, 3, 1.0);
            assert!(frame.iter().all(|p| *p == Pixel::BLACK), "{effect}");
        }
    }
}
