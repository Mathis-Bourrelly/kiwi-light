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

    /// Clears any internal state so the effect can be replayed deterministically.
    fn reset(&mut self) {}

    /// Current parameter values, for introspection/UI (docs section 18).
    fn parameters(&self) -> serde_json::Value;
}
