use serde::{Deserialize, Serialize};

use crate::Frame;

const DEFAULT_BAR_SPACING: f32 = 0.5;
// Bars within this many meters of each other on the floor are treated as the
// same vertical stack rather than two separate columns — comfortably above
// float noise, well below the smallest sane bar spacing.
const STACK_EPSILON: f32 = 0.01;

/// A single LED bar in the rig (docs section 8, 59). `x`/`z` and `rotation`
/// place it in the horizontal plane; `y` is a height offset above the floor,
/// letting two bars stack into one taller fixture (e.g. two 1m bars at
/// `y = 0.0` and `y = 1.0` reading as a single 2m column).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub id: u32,
    pub pixel_count: usize,
    pub x: f32,
    pub z: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub rotation: f32,
    /// The data enters this bar at its top rather than its base, as happens
    /// when a chain runs up one bar and down the next. Only the wiring order
    /// changes: effects and views still treat pixel 0 as the base.
    #[serde(default)]
    pub reversed: bool,
}

/// The physical rig: an ordered collection of bars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rig {
    pub bars: Vec<Bar>,
}

/// Where one pixel sits in the rig's logical column/row grid. Bars sharing a
/// floor position (a stack) collapse into a single column whose rows run
/// continuously from the bottom bar's base to the top bar's tip, so an effect
/// sees a 2m stack as one tall column instead of two unrelated short ones.
///
/// Indexed by *logical* sweep position, matching what [`Rig::apply_spatial_order`]
/// consumes — so a grid-aware effect and a `position()`-based one can write
/// into the same frame and both land correctly on the physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridCell {
    /// 0 = leftmost column, increasing with `x`.
    pub column: usize,
    /// How many columns the whole rig has.
    pub columns: usize,
    /// 0 = bottom pixel of this column, increasing upward across every
    /// stacked bar in it.
    pub row: usize,
    /// How many rows this column has, counting every bar stacked into it.
    pub rows: usize,
}

/// Bars sharing this rounded floor position belong to the same vertical stack.
fn stack_key(bar: &Bar) -> (i64, i64) {
    ((bar.x / STACK_EPSILON).round() as i64, (bar.z / STACK_EPSILON).round() as i64)
}

impl Rig {
    /// Builds a rig of `bar_count` bars, each with `pixels_per_bar` pixels,
    /// numbered starting at 1 (matches the docs' "Bar 01".."Bar 10" convention),
    /// laid out in a line (docs section 60: LINE is the default layout).
    pub fn uniform(bar_count: u32, pixels_per_bar: usize) -> Self {
        let bars = (1..=bar_count)
            .map(|id| {
                let x = (id as f32 - (bar_count as f32 + 1.0) / 2.0) * DEFAULT_BAR_SPACING;
                Bar { id, pixel_count: pixels_per_bar, x, z: 0.0, y: 0.0, rotation: 0.0, reversed: false }
            })
            .collect();
        Self { bars }
    }

    pub fn total_pixels(&self) -> usize {
        self.bars.iter().map(|bar| bar.pixel_count).sum()
    }

    /// Restores every bar to the default evenly-spaced line layout (docs
    /// section 60), undoing any manual repositioning.
    pub fn reset_layout(&mut self) {
        let count = self.bars.len() as f32;
        for (index, bar) in self.bars.iter_mut().enumerate() {
            bar.x = (index as f32 - (count - 1.0) / 2.0) * DEFAULT_BAR_SPACING;
            bar.z = 0.0;
            bar.y = 0.0;
            bar.rotation = 0.0;
        }
    }

    /// Appends a bar just to the right of the rightmost one, on its own stand.
    /// Ids are renumbered so `id` always matches patch position, which is also
    /// DMX order — a gap there would make the patch sheet lie.
    pub fn add_bar(&mut self, pixels_per_bar: usize) {
        let x = self.bars.iter().map(|bar| bar.x).fold(f32::NEG_INFINITY, f32::max);
        let x = if x.is_finite() { x + DEFAULT_BAR_SPACING } else { 0.0 };
        self.bars.push(Bar { id: 0, pixel_count: pixels_per_bar, x, z: 0.0, y: 0.0, rotation: 0.0, reversed: false });
        self.renumber();
    }

    /// Removes a bar. Refuses to drop the last one — a rig with no bars has
    /// nothing to render or patch.
    pub fn remove_bar(&mut self, index: usize) -> bool {
        if index >= self.bars.len() || self.bars.len() <= 1 {
            return false;
        }
        self.bars.remove(index);
        self.renumber();
        true
    }

    fn renumber(&mut self) {
        for (index, bar) in self.bars.iter_mut().enumerate() {
            bar.id = index as u32 + 1;
        }
    }

    pub fn set_bar_reversed(&mut self, index: usize, reversed: bool) -> bool {
        match self.bars.get_mut(index) {
            Some(bar) => {
                bar.reversed = reversed;
                true
            }
            None => false,
        }
    }

    /// Where a bar's first pixel sits in a frame in patch order.
    pub fn bar_offset(&self, index: usize) -> Option<usize> {
        (index < self.bars.len()).then(|| self.bars[..index].iter().map(|bar| bar.pixel_count).sum())
    }

    /// Turns a frame in patch order, where each bar starts at its base, into
    /// the order the pixels sit on the wire: a reversed bar is flipped end to
    /// end. Applied last, just before output, so nothing upstream needs to
    /// know how the bars were cabled.
    pub fn to_wire_order(&self, frame: &Frame) -> Frame {
        let mut wired = frame.clone();
        let mut offset = 0;
        for bar in &self.bars {
            if bar.reversed {
                for pixel in 0..bar.pixel_count {
                    let source = offset + bar.pixel_count - 1 - pixel;
                    if let Some(value) = frame.get(source).copied() {
                        let _ = wired.set(offset + pixel, value);
                    }
                }
            }
            offset += bar.pixel_count;
        }
        wired
    }

    pub fn set_bar_transform(&mut self, index: usize, x: f32, y: f32, z: f32, rotation: f32) -> bool {
        match self.bars.get_mut(index) {
            Some(bar) => {
                bar.x = x;
                bar.y = y;
                bar.z = z;
                bar.rotation = rotation;
                true
            }
            None => false,
        }
    }

    /// Maps each pixel's place in an effect's logical sweep (0 = start, last =
    /// end) to its physical index in patch/DMX order, so effects that ramp
    /// color by index — nearly all of them, via `RenderContext::position` —
    /// automatically sweep across the rig in real spatial order instead of
    /// raw wiring order: left-to-right by `x` (ties broken by `z`), and
    /// continuously bottom-to-top through any bars stacked on one another
    /// (same `x`/`z`, ordered by `y`) rather than as two independent repeats.
    /// A bar's own `rotation` doesn't affect this — bars stand vertically, so
    /// spinning one around its mounting pole doesn't change which end its
    /// pixels start from.
    fn spatial_bar_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.bars.len()).collect();
        order.sort_by(|&a, &b| {
            let (bar_a, bar_b) = (&self.bars[a], &self.bars[b]);
            stack_key(bar_a)
                .cmp(&stack_key(bar_b))
                .then_with(|| bar_a.y.partial_cmp(&bar_b.y).unwrap_or(std::cmp::Ordering::Equal))
        });
        order
    }

    /// Remaps a rendered frame (indexed by logical sweep position) onto
    /// physical pixel indices per [`Rig::spatial_bar_order`]. Pixels beyond
    /// what this rig accounts for (a size mismatch) pass through unmoved.
    pub fn apply_spatial_order(&self, frame: &Frame) -> Frame {
        let mut result = Frame::black(frame.len());
        let mut logical_index = 0;
        let bases: Vec<usize> = self
            .bars
            .iter()
            .scan(0, |offset, bar| {
                let base = *offset;
                *offset += bar.pixel_count;
                Some(base)
            })
            .collect();

        for bar_index in self.spatial_bar_order() {
            let bar = &self.bars[bar_index];
            let physical_base = bases[bar_index];
            for local in 0..bar.pixel_count {
                if let Some(pixel) = frame.get(logical_index).copied() {
                    let _ = result.set(physical_base + local, pixel);
                }
                logical_index += 1;
            }
        }
        result
    }

    /// One [`GridCell`] per pixel, in logical sweep order: which column the
    /// pixel is in and how high up that column it sits. Effects that build a
    /// picture from the rig's shape — a flame rising up each column, a ring
    /// expanding across the whole 2D grid — read this instead of slicing the
    /// frame into fixed `pixels_per_bar` chunks, which silently treats a
    /// stacked 2m fixture as two separate 1m ones.
    pub fn logical_grid(&self) -> Vec<GridCell> {
        if self.bars.is_empty() {
            return Vec::new();
        }

        let order = self.spatial_bar_order();
        let mut bar_column = vec![0usize; self.bars.len()];
        let mut bar_row = vec![0usize; self.bars.len()];
        let mut column = 0usize;
        let mut row = 0usize;
        let mut previous_key: Option<(i64, i64)> = None;

        for &bar_index in &order {
            let key = stack_key(&self.bars[bar_index]);
            match previous_key {
                Some(previous) if previous == key => row += 1,
                Some(_) => {
                    column += 1;
                    row = 0;
                }
                None => row = 0,
            }
            bar_column[bar_index] = column;
            bar_row[bar_index] = row;
            previous_key = Some(key);
        }

        let columns = column + 1;
        // Row counts are in pixels, not bars: a column of two 60-pixel bars is
        // 120 rows tall, and an effect asking "how far up am I?" gets a ratio
        // spanning the whole stack.
        let mut rows_per_column = vec![0usize; columns];
        for &bar_index in &order {
            rows_per_column[bar_column[bar_index]] += self.bars[bar_index].pixel_count;
        }

        let mut cells = Vec::with_capacity(self.total_pixels());
        for &bar_index in &order {
            let bar = &self.bars[bar_index];
            let column = bar_column[bar_index];
            let row_base = bar_row[bar_index] * bar.pixel_count;
            for local in 0..bar.pixel_count {
                cells.push(GridCell { column, columns, row: row_base + local, rows: rows_per_column[column] });
            }
        }
        cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pixel;

    fn numbered(count: usize) -> Frame {
        let mut frame = Frame::black(count);
        for index in 0..count {
            frame.set(index, Pixel::new(index as u8, 0, 0, 0)).unwrap();
        }
        frame
    }

    fn reds(frame: &Frame) -> Vec<u8> {
        frame.iter().map(|pixel| pixel.r).collect()
    }

    #[test]
    fn wire_order_flips_only_the_reversed_bars() {
        let mut rig = Rig::uniform(3, 3);
        rig.set_bar_reversed(1, true);
        assert_eq!(reds(&rig.to_wire_order(&numbered(9))), vec![0, 1, 2, 5, 4, 3, 6, 7, 8]);
    }

    #[test]
    fn wire_order_leaves_an_unreversed_rig_alone() {
        let rig = Rig::uniform(2, 4);
        assert_eq!(rig.to_wire_order(&numbered(8)), numbered(8));
    }

    #[test]
    fn bar_offsets_count_the_pixels_before_each_bar() {
        let rig = Rig::uniform(3, 10);
        assert_eq!(rig.bar_offset(0), Some(0));
        assert_eq!(rig.bar_offset(2), Some(20));
        assert_eq!(rig.bar_offset(3), None);
    }

    #[test]
    fn a_bar_saved_without_a_direction_is_not_reversed() {
        let json = r#"{"id":1,"pixel_count":10,"x":0.0,"z":0.0}"#;
        let bar: Bar = serde_json::from_str(json).unwrap();
        assert!(!bar.reversed);
    }

    #[test]
    fn uniform_rig_matches_initial_hardware() {
        let rig = Rig::uniform(10, 60);
        assert_eq!(rig.bars.len(), 10);
        assert_eq!(rig.total_pixels(), 600);
        assert_eq!(rig.bars[0].id, 1);
        assert_eq!(rig.bars[9].id, 10);
    }

    #[test]
    fn uniform_rig_is_centered_and_evenly_spaced() {
        let rig = Rig::uniform(10, 60);
        let spacing = rig.bars[1].x - rig.bars[0].x;
        assert!((spacing - 0.5).abs() < f32::EPSILON);
        let center: f32 = rig.bars.iter().map(|b| b.x).sum::<f32>() / rig.bars.len() as f32;
        assert!(center.abs() < 1e-5);
    }

    #[test]
    fn set_bar_transform_updates_existing_bar() {
        let mut rig = Rig::uniform(3, 10);
        assert!(rig.set_bar_transform(1, 2.5, 1.0, -1.0, 0.5));
        assert_eq!(rig.bars[1].x, 2.5);
        assert_eq!(rig.bars[1].y, 1.0);
        assert_eq!(rig.bars[1].z, -1.0);
        assert_eq!(rig.bars[1].rotation, 0.5);
    }

    #[test]
    fn set_bar_transform_rejects_out_of_range_index() {
        let mut rig = Rig::uniform(3, 10);
        assert!(!rig.set_bar_transform(10, 0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn stacking_two_bars_puts_the_second_directly_above_the_first() {
        let mut rig = Rig::uniform(2, 60);
        // Stack bar 2 on top of bar 1: same x/z, one bar-length up.
        let base = rig.bars[0].clone();
        assert!(rig.set_bar_transform(1, base.x, 1.0, base.z, base.rotation));
        assert_eq!(rig.bars[1].x, rig.bars[0].x);
        assert_eq!(rig.bars[1].z, rig.bars[0].z);
        assert_eq!(rig.bars[1].y, 1.0);
    }

    #[test]
    fn reset_layout_restores_the_default_line() {
        let mut rig = Rig::uniform(4, 10);
        let original: Vec<f32> = rig.bars.iter().map(|b| b.x).collect();

        rig.set_bar_transform(0, 5.0, 2.0, 3.0, 1.2);
        rig.set_bar_transform(2, -2.0, 0.5, 1.0, 0.4);
        rig.reset_layout();

        let restored: Vec<f32> = rig.bars.iter().map(|b| b.x).collect();
        assert_eq!(restored, original);
        assert!(rig.bars.iter().all(|b| b.z == 0.0 && b.y == 0.0 && b.rotation == 0.0));
    }

    #[test]
    fn spatial_order_matches_patch_order_for_the_default_line_layout() {
        // Nothing moved, so the physical wiring order is already the spatial
        // order — a no-op remap.
        let rig = Rig::uniform(3, 4);
        let mut frame = Frame::black(12);
        for i in 0..12 {
            let _ = frame.set(i, lighting_core_test_pixel(i as u8));
        }
        let remapped = rig.apply_spatial_order(&frame);
        for i in 0..12 {
            assert_eq!(remapped.get(i), frame.get(i));
        }
    }

    #[test]
    fn spatial_order_stitches_a_stacked_bar_above_its_base_regardless_of_patch_order() {
        // Bar 1 (patch index 1) is physically stacked on top of bar 0, but
        // patch-wise bar 1 comes right after bar 0 already — reorder the
        // patch so the stacked bar is NOT adjacent, and confirm spatial order
        // still stitches it directly above its base.
        let mut rig = Rig::uniform(3, 2);
        // Bar 2 (index 2) sits far to the side; bar 1 (index 1) stacks on bar 0 (index 0).
        rig.bars[2].x = 10.0;
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut frame = Frame::black(6);
        for i in 0..6 {
            let _ = frame.set(i, lighting_core_test_pixel(i as u8));
        }
        let remapped = rig.apply_spatial_order(&frame);

        // Logical sweep: bar0 (pixels 0,1) then bar1 stacked on it (pixels 2,3)
        // form one continuous 4-pixel column at physical bar0/bar1 slots,
        // then bar2 (pixels 4,5) — the far-away bar — comes last.
        assert_eq!(remapped.get(0), frame.get(0)); // bar0 local 0
        assert_eq!(remapped.get(1), frame.get(1)); // bar0 local 1
        assert_eq!(remapped.get(2), frame.get(2)); // bar1 local 0 (stacked directly above)
        assert_eq!(remapped.get(3), frame.get(3)); // bar1 local 1
        assert_eq!(remapped.get(4), frame.get(4)); // bar2 local 0 (far to the side, last)
        assert_eq!(remapped.get(5), frame.get(5)); // bar2 local 1
    }

    #[test]
    fn spatial_order_sweeps_left_to_right_when_bar_x_order_is_reversed() {
        // Patch order is bar0, bar1 but bar1 is physically to the LEFT of
        // bar0 — the sweep should visit bar1's pixels first.
        let mut rig = Rig::uniform(2, 2);
        let (x0, x1) = (rig.bars[0].x, rig.bars[1].x);
        rig.bars[0].x = x1;
        rig.bars[1].x = x0;

        let mut frame = Frame::black(4);
        for i in 0..4 {
            let _ = frame.set(i, lighting_core_test_pixel(i as u8));
        }
        let remapped = rig.apply_spatial_order(&frame);

        // Logical pixels 0,1 (start of sweep) land on bar1 (now leftmost);
        // logical pixels 2,3 land on bar0.
        assert_eq!(remapped.get(2), frame.get(0));
        assert_eq!(remapped.get(3), frame.get(1));
        assert_eq!(remapped.get(0), frame.get(2));
        assert_eq!(remapped.get(1), frame.get(3));
    }

    fn lighting_core_test_pixel(v: u8) -> crate::Pixel {
        crate::Pixel::new(v, v, v, v)
    }

    #[test]
    fn grid_gives_each_standalone_bar_its_own_column() {
        let rig = Rig::uniform(3, 4);
        let grid = rig.logical_grid();
        assert_eq!(grid.len(), 12);
        assert!(grid.iter().all(|cell| cell.columns == 3 && cell.rows == 4));
        assert_eq!(grid[0], GridCell { column: 0, columns: 3, row: 0, rows: 4 });
        assert_eq!(grid[3], GridCell { column: 0, columns: 3, row: 3, rows: 4 });
        assert_eq!(grid[4], GridCell { column: 1, columns: 3, row: 0, rows: 4 });
    }

    #[test]
    fn stacked_bars_share_one_column_with_continuous_rows() {
        // Bar 1 stacked on bar 0; bar 2 stands alone off to the side. The
        // stack must read as a single 8-row column, not two 4-row ones.
        let mut rig = Rig::uniform(3, 4);
        rig.bars[2].x = 10.0;
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let grid = rig.logical_grid();
        assert_eq!(grid.len(), 12);
        assert!(grid.iter().all(|cell| cell.columns == 2));

        // Logical pixels 0..8 are the stacked column, bottom bar then top bar,
        // rows running 0..8 without restarting at the seam.
        for (logical, expected_row) in (0..8).zip(0..8) {
            assert_eq!(grid[logical].column, 0, "logical {logical} should be in the stacked column");
            assert_eq!(grid[logical].row, expected_row);
            assert_eq!(grid[logical].rows, 8, "stacked column is two bars tall");
        }
        // The lone bar keeps its own single-bar column.
        assert_eq!(grid[8], GridCell { column: 1, columns: 2, row: 0, rows: 4 });
        assert_eq!(grid[11], GridCell { column: 1, columns: 2, row: 3, rows: 4 });
    }

    #[test]
    fn grid_columns_follow_x_order_not_patch_order() {
        let mut rig = Rig::uniform(2, 2);
        let (x0, x1) = (rig.bars[0].x, rig.bars[1].x);
        rig.bars[0].x = x1;
        rig.bars[1].x = x0;

        // Logical column 0 is whichever bar is physically leftmost — bar 1.
        let grid = rig.logical_grid();
        assert_eq!(grid[0].column, 0);
        assert_eq!(grid[2].column, 1);
    }

    #[test]
    fn add_bar_appends_to_the_right_of_the_rig() {
        let mut rig = Rig::uniform(3, 60);
        let rightmost = rig.bars.iter().map(|b| b.x).fold(f32::NEG_INFINITY, f32::max);
        rig.add_bar(60);

        assert_eq!(rig.bars.len(), 4);
        assert_eq!(rig.total_pixels(), 240);
        assert_eq!(rig.bars[3].x, rightmost + 0.5);
        assert_eq!(rig.bars[3].y, 0.0, "a new bar stands on its own base");
        assert_eq!(rig.bars[3].id, 4, "ids stay in patch order");
    }

    #[test]
    fn remove_bar_renumbers_the_ones_left() {
        let mut rig = Rig::uniform(3, 60);
        assert!(rig.remove_bar(0));
        assert_eq!(rig.bars.len(), 2);
        assert_eq!(rig.total_pixels(), 120);
        assert_eq!(rig.bars.iter().map(|b| b.id).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn remove_bar_refuses_to_empty_the_rig() {
        let mut rig = Rig::uniform(1, 60);
        assert!(!rig.remove_bar(0));
        assert_eq!(rig.bars.len(), 1);
    }

    #[test]
    fn remove_bar_rejects_out_of_range_index() {
        let mut rig = Rig::uniform(3, 60);
        assert!(!rig.remove_bar(9));
        assert_eq!(rig.bars.len(), 3);
    }

    #[test]
    fn a_bar_added_next_to_a_stack_is_its_own_column() {
        // Regression guard: the new bar must not land inside an existing
        // stack's floor position, which would silently make it a third row.
        let mut rig = Rig::uniform(2, 4);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);
        rig.add_bar(4);

        let grid = rig.logical_grid();
        assert_eq!(grid.iter().map(|c| c.columns).max(), Some(2));
        assert_eq!(grid[0].rows, 8, "the stack is still two bars tall");
        assert_eq!(grid[8].rows, 4, "the new bar stands alone");
    }

    #[test]
    fn grid_of_an_empty_rig_is_empty() {
        let rig = Rig { bars: Vec::new() };
        assert!(rig.logical_grid().is_empty());
    }
}
