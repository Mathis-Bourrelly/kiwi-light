use lighting_core::GridCell;
use serde::{Deserialize, Serialize};

use crate::context::RenderContext;

/// Which way an effect travels.
///
/// Every moving effect here used to assume one answer: along the rig, pixel
/// index 0 to the far end. But a pixel bar is a *column*, and the looks a rig
/// like this is bought for — drops running down every bar at once, a meter
/// filling from the floor, a ramp from the foot of a bar to its tip — all
/// travel the other way. Same effect, other axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    /// Across the rig, bar after bar: the sweep an audience reads left to right.
    Rig,
    /// Up each bar, every column at once: the vertical look a pixel bar exists for.
    Bar,
}

/// The line an effect runs along, and where each pixel sits on it.
///
/// Holding the grid here rather than in every effect keeps the axis question
/// in one place: an effect asks for a position and gets one, without caring
/// whether it is measuring the rig or a single column.
#[derive(Debug, Clone)]
pub struct Track {
    grid: Vec<GridCell>,
    pub axis: Axis,
}

impl Track {
    pub fn new(grid: Vec<GridCell>, axis: Axis) -> Self {
        Self { grid, axis }
    }

    /// Along the rig, ignoring the grid — for effects built before the axis
    /// existed and for tests that only care about one long line.
    pub fn rig() -> Self {
        Self { grid: Vec::new(), axis: Axis::Rig }
    }

    fn cell(&self, index: usize) -> Option<&GridCell> {
        match self.axis {
            Axis::Rig => None,
            Axis::Bar => self.grid.get(index),
        }
    }

    /// How many pixels long this pixel's track is: the whole rig, or the column
    /// it belongs to. A rig with no grid falls back to its length, so an effect
    /// never divides by zero because a layout was missing.
    pub fn span(&self, ctx: &RenderContext, index: usize) -> f32 {
        match self.cell(index) {
            Some(cell) => cell.rows.max(1) as f32,
            None => ctx.total_pixels.max(1) as f32,
        }
    }

    /// How far along the track this pixel sits, in pixels.
    pub fn step(&self, index: usize) -> f32 {
        match self.cell(index) {
            Some(cell) => cell.row as f32,
            None => index as f32,
        }
    }

    /// The same, normalized to [0.0, 1.0] — 0 at the start of the rig or the
    /// foot of the bar, 1 at the far end or the tip.
    pub fn position(&self, ctx: &RenderContext, index: usize) -> f32 {
        let span = self.span(ctx, index);
        if span <= 1.0 {
            return 0.0;
        }
        self.step(index) / (span - 1.0)
    }

    /// A per-column head start, in [0.0, `amount`) of a cycle.
    ///
    /// Without it, running an effect up the bars makes every bar do exactly the
    /// same thing at exactly the same moment, which reads as one wide bar
    /// rather than a rig. The offsets come from the golden ratio rather than a
    /// random source, so neighbouring columns land far apart and the pattern
    /// stays identical from one run to the next — the determinism the whole
    /// engine depends on.
    pub fn stagger(&self, index: usize, amount: f32) -> f32 {
        if amount == 0.0 {
            return 0.0;
        }
        match self.cell(index) {
            Some(cell) => amount * (cell.column as f32 * 0.618_034).fract(),
            None => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(columns: usize, rows: usize) -> Vec<GridCell> {
        (0..columns)
            .flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows }))
            .collect()
    }

    fn ctx(total_pixels: usize) -> RenderContext {
        RenderContext { total_pixels, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }
    }

    #[test]
    fn along_the_rig_a_position_spans_the_whole_thing() {
        let track = Track::new(grid(3, 4), Axis::Rig);
        assert_eq!(track.position(&ctx(12), 0), 0.0);
        assert_eq!(track.position(&ctx(12), 11), 1.0);
        assert_eq!(track.span(&ctx(12), 5), 12.0);
    }

    #[test]
    fn along_a_bar_every_column_runs_from_its_own_foot_to_its_own_tip() {
        let track = Track::new(grid(3, 4), Axis::Bar);
        for column in 0..3 {
            let base = column * 4;
            assert_eq!(track.position(&ctx(12), base), 0.0, "column {column} starts at its foot");
            assert_eq!(track.position(&ctx(12), base + 3), 1.0, "column {column} ends at its tip");
        }
        assert_eq!(track.span(&ctx(12), 5), 4.0);
        assert_eq!(track.step(5), 1.0);
    }

    #[test]
    fn a_missing_layout_falls_back_to_the_rig() {
        let track = Track::new(Vec::new(), Axis::Bar);
        assert_eq!(track.position(&ctx(10), 9), 1.0);
        assert_eq!(track.span(&ctx(10), 9), 10.0);
    }

    #[test]
    fn stagger_gives_neighbouring_columns_different_head_starts() {
        let track = Track::new(grid(4, 4), Axis::Bar);
        let offsets: Vec<f32> = (0..4).map(|column| track.stagger(column * 4, 1.0)).collect();
        assert!(offsets.iter().all(|offset| (0.0..1.0).contains(offset)));
        for pair in offsets.windows(2) {
            assert!((pair[0] - pair[1]).abs() > 0.2, "columns should not land on top of each other: {offsets:?}");
        }
    }

    #[test]
    fn stagger_is_off_at_zero_and_along_the_rig() {
        assert_eq!(Track::new(grid(4, 4), Axis::Bar).stagger(4, 0.0), 0.0);
        assert_eq!(Track::new(grid(4, 4), Axis::Rig).stagger(4, 1.0), 0.0);
    }

    #[test]
    fn the_same_column_always_gets_the_same_head_start() {
        let track = Track::new(grid(4, 4), Axis::Bar);
        assert_eq!(track.stagger(4, 0.5), track.stagger(6, 0.5), "same column, same offset");
    }
}
