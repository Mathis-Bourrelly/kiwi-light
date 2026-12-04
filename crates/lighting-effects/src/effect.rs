use lighting_core::Frame;

use crate::context::RenderContext;

/// Common interface every effect implements; the engine never needs to know
/// an effect's internal details (docs section 55).
pub trait Effect {
    /// Called once before the first render, e.g. to cache derived state.
    fn prepare(&mut self, ctx: &RenderContext) {
        let _ = ctx;
    }

    /// Renders this effect's contribution into `frame` for the given instant.
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame);

    /// Renders with the light of a shape it colours at hand: `light` holds
    /// that shape, pixel for pixel. Only a colour that reads brightness — a
    /// gradient laid by brightness — uses it; everything else draws as usual.
    fn render_lit(&mut self, ctx: &RenderContext, light: &Frame, frame: &mut Frame) {
        let _ = light;
        self.render(ctx, frame);
    }

    /// Whether this colour picks itself from the light of the shape it paints
    /// (a gradient laid by brightness): the shape's light is then already in
    /// the colour, and painting should not dim by it a second time.
    fn lays_by_brightness(&self) -> bool {
        false
    }

    /// Clears any internal state so the effect can be replayed deterministically.
    fn reset(&mut self) {}

    /// Current parameter values, for introspection/UI (docs section 18).
    fn parameters(&self) -> serde_json::Value;
}
