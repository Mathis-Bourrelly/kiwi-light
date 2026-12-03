use lighting_core::Patch;

/// Checks that must pass before allowing SIMULATION -> LIVE (docs section 52).
/// Returns the list of problems found; empty means the patch is ready.
pub fn preflight(patch: &Patch) -> Vec<String> {
    let mut errors = Vec::new();

    if patch.bars == 0 {
        errors.push("patch has no bars configured".to_string());
    }
    if patch.pixels_per_bar == 0 {
        errors.push("patch has no pixels per bar configured".to_string());
    }
    if patch.color_order.channel_count() != patch.pixel_format.channel_count() {
        errors.push("color order does not match the pixel format's channel count".to_string());
    }

    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::{ColorOrder, PixelDirection, PixelFormat};

    #[test]
    fn valid_patch_has_no_errors() {
        let patch = Patch {
            bars: 10,
            pixels_per_bar: 60,
            pixel_format: PixelFormat::Rgbw,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
            first_universe: 1,
            calibration: Default::default(),
        };
        assert!(preflight(&patch).is_empty());
    }

    #[test]
    fn zero_bars_is_rejected() {
        let patch = Patch {
            bars: 0,
            pixels_per_bar: 60,
            pixel_format: PixelFormat::Rgbw,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
            first_universe: 1,
            calibration: Default::default(),
        };
        assert!(!preflight(&patch).is_empty());
    }

    #[test]
    fn mismatched_channel_counts_are_rejected() {
        let patch = Patch {
            bars: 10,
            pixels_per_bar: 60,
            pixel_format: PixelFormat::Rgb,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
            first_universe: 1,
            calibration: Default::default(),
        };
        assert!(!preflight(&patch).is_empty());
    }
}
