use lighting_core::{ColorOrder, Frame, Patch, Pixel};

/// Maps a rendered frame onto DMX channel bytes per universe, in the patch's
/// configured color order (docs section 10: color-order mapping only happens
/// in the output layer, never inside effects).
pub fn frame_to_universes(frame: &Frame, patch: &Patch) -> Vec<(u16, Vec<u8>)> {
    patch
        .universe_map()
        .into_iter()
        .map(|range| {
            let mut data = Vec::with_capacity((range.end_pixel - range.start_pixel + 1) * patch.color_order.channel_count());
            for pixel_index in range.start_pixel..=range.end_pixel {
                let pixel = frame.get(pixel_index).copied().unwrap_or(Pixel::BLACK);
                data.extend_from_slice(&channels_for(pixel, patch.color_order));
            }
            (range.universe as u16, data)
        })
        .collect()
}

fn channels_for(p: Pixel, order: ColorOrder) -> Vec<u8> {
    match order {
        ColorOrder::Rgb => vec![p.r, p.g, p.b],
        ColorOrder::Rgbw => vec![p.r, p.g, p.b, p.w],
        ColorOrder::Grbw => vec![p.g, p.r, p.b, p.w],
        ColorOrder::Wrgb => vec![p.w, p.r, p.g, p.b],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::{PixelDirection, PixelFormat};

    fn patch_with(color_order: ColorOrder) -> Patch {
        Patch { bars: 1, pixels_per_bar: 2, pixel_format: PixelFormat::Rgbw, color_order, pixel_direction: PixelDirection::Forward, first_universe: 1, calibration: Default::default() }
    }

    #[test]
    fn honors_grbw_color_order() {
        let mut frame = Frame::black(2);
        frame.set(0, Pixel::new(10, 20, 30, 40)).unwrap();
        let universes = frame_to_universes(&frame, &patch_with(ColorOrder::Grbw));
        assert_eq!(&universes[0].1[0..4], &[20, 10, 30, 40]);
    }

    #[test]
    fn covers_every_universe_from_the_patch() {
        let frame = Frame::black(600);
        let patch = Patch {
            bars: 10,
            pixels_per_bar: 60,
            pixel_format: PixelFormat::Rgbw,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
            first_universe: 1,
            calibration: Default::default(),
        };
        let universes = frame_to_universes(&frame, &patch);
        assert_eq!(universes.len(), 5);
        assert_eq!(universes[4].1.len(), 88 * 4);
    }
}
