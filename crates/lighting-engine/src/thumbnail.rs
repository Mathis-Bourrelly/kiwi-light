use lighting_core::{Frame, GridCell};
use lighting_effects::RenderContext;

use crate::effect_spec::{build_effect, EffectSpec};

/// Shape of the miniature rig an effect is rendered on for its thumbnail.
/// Wide enough that a chase reads as movement, tall enough that column-aware
/// effects (fire, meter, equalizer) still show their vertical structure.
///
/// The count is also what decides how sharp a thumbnail can be, and it is a
/// balance rather than a maximum: the strip is drawn only about four times this
/// size on screen, so a coarser grid would smear every LED into a soft blob,
/// while a finer one would thin a five-pixel chase block down to something
/// invisible and cost a wall of thumbnails real bandwidth for detail nobody can
/// see at button size.
pub const THUMBNAIL_COLUMNS: usize = 40;
pub const THUMBNAIL_ROWS: usize = 16;

/// A stand-in rig: `columns` side-by-side bars of `rows` pixels each, laid out
/// exactly the way `Rig::logical_grid` describes a real one, so an effect sees
/// the same kind of world it will play on.
pub fn thumbnail_grid(columns: usize, rows: usize) -> Vec<GridCell> {
    (0..columns).flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows })).collect()
}

/// Renders an effect offscreen into a short loop of frames.
///
/// Nothing here touches the live timeline: the effect is built fresh on its own
/// miniature grid and stepped through synthetic times, so asking for a
/// thumbnail can never disturb what is on the rig.
///
/// The clock runs from 0 to `duration_seconds` across `frames` steps. Cyclic
/// effects line up with themselves at the loop point; free-running ones (fire,
/// wind) simply cut back — a thumbnail is a sample of the look, not a faithful
/// playback.
pub fn render_thumbnail(
    spec: &EffectSpec,
    columns: usize,
    rows: usize,
    frames: usize,
    duration_seconds: f64,
    seed: u64,
) -> Vec<Frame> {
    let grid = thumbnail_grid(columns, rows);
    let total_pixels = grid.len();
    let mut effect = build_effect(spec, &grid);

    (0..frames)
        .map(|index| {
            let time_seconds = if frames == 0 { 0.0 } else { duration_seconds * index as f64 / frames as f64 };
            // At 120 BPM, so a look that follows the beat moves in its thumbnail.
            let ctx = RenderContext { total_pixels, time_seconds, frame_index: index as u64, seed, beat: time_seconds * 2.0 };
            let mut frame = Frame::black(total_pixels);
            effect.render(&ctx, &mut frame);
            frame
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn render(effect: &str, params: serde_json::Value) -> Vec<Frame> {
        render_thumbnail(&EffectSpec::new(effect, params), THUMBNAIL_COLUMNS, THUMBNAIL_ROWS, 12, 2.0, 7)
    }

    #[test]
    fn grid_describes_side_by_side_columns() {
        let grid = thumbnail_grid(3, 2);
        assert_eq!(grid.len(), 6);
        assert_eq!(grid[0], GridCell { column: 0, columns: 3, row: 0, rows: 2 });
        assert_eq!(grid[5], GridCell { column: 2, columns: 3, row: 1, rows: 2 });
    }

    #[test]
    fn renders_the_requested_number_of_frames_at_the_requested_size() {
        let frames = render("solid", json!({}));
        assert_eq!(frames.len(), 12);
        assert!(frames.iter().all(|f| f.len() == THUMBNAIL_COLUMNS * THUMBNAIL_ROWS));
    }

    #[test]
    fn a_still_effect_gives_identical_frames() {
        let frames = render("solid", json!({ "color": { "r": 255, "g": 0, "b": 0, "w": 0 } }));
        assert!(frames.windows(2).all(|pair| pair[0].iter().eq(pair[1].iter())));
    }

    #[test]
    fn a_moving_effect_gives_different_frames() {
        // Fast enough to move from one column of the thumbnail to the next.
        let frames = render("chase", json!({ "speed": 20.0 }));
        assert!(frames.windows(2).any(|pair| !pair[0].iter().eq(pair[1].iter())));
    }

    #[test]
    fn column_aware_effects_see_the_rows() {
        // Fire is hottest at the base of each column. On a flat one-row grid it
        // would have nothing to climb, so this is what proves the thumbnail rig
        // has real vertical structure.
        let frames = render("fire", json!({}));
        let brightness = |p: &lighting_core::Pixel| p.r as u32 + p.g as u32 + p.b as u32 + p.w as u32;
        let base: u32 = frames.iter().map(|f| brightness(f.get(0).unwrap())).sum();
        let tip: u32 = frames.iter().map(|f| brightness(f.get(THUMBNAIL_ROWS - 1).unwrap())).sum();
        assert!(base > tip, "base {base} should burn hotter than tip {tip}");
    }

    #[test]
    fn rendering_a_thumbnail_is_independent_of_call_order() {
        let first = render("wave", json!({}));
        let second = render("wave", json!({}));
        assert!(first.iter().zip(&second).all(|(a, b)| a.iter().eq(b.iter())));
    }
}
