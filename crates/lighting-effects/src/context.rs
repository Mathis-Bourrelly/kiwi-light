/// Everything an effect needs to render one frame, independent of the engine's
/// internals (docs section 55: effects don't know engine details).
#[derive(Debug, Clone, Copy)]
pub struct RenderContext {
    pub total_pixels: usize,
    pub time_seconds: f64,
    pub frame_index: u64,
    pub seed: u64,
    /// Beats counted on the show's tempo clock: 12.25 is a quarter of the way
    /// into beat 13. Every effect sees the same count, so anything that
    /// follows it lands on the same beat as everything else, whenever it
    /// started.
    pub beat: f64,
}

impl RenderContext {
    /// Normalized position of a pixel index in [0.0, 1.0] (docs section 58).
    pub fn position(&self, index: usize) -> f32 {
        if self.total_pixels <= 1 {
            0.0
        } else {
            index as f32 / (self.total_pixels - 1) as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_spans_zero_to_one() {
        let ctx = RenderContext { total_pixels: 60, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 };
        assert_eq!(ctx.position(0), 0.0);
        assert_eq!(ctx.position(59), 1.0);
    }

    #[test]
    fn position_is_zero_for_single_pixel() {
        let ctx = RenderContext { total_pixels: 1, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 };
        assert_eq!(ctx.position(0), 0.0);
    }
}
