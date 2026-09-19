use serde::{Deserialize, Serialize};

/// DMX channels per universe (docs section 12).
const CHANNELS_PER_UNIVERSE: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PixelFormat {
    Rgb,
    Rgbw,
}

impl PixelFormat {
    pub fn channel_count(self) -> usize {
        match self {
            PixelFormat::Rgb => 3,
            PixelFormat::Rgbw => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ColorOrder {
    Rgb,
    Rgbw,
    Grbw,
    Wrgb,
}

impl ColorOrder {
    pub fn channel_count(self) -> usize {
        match self {
            ColorOrder::Rgb => 3,
            ColorOrder::Rgbw | ColorOrder::Grbw | ColorOrder::Wrgb => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PixelDirection {
    Forward,
    Reverse,
}

/// Describes the physical hardware, independent of any single controller (docs section 11, 101).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Patch {
    pub bars: u32,
    pub pixels_per_bar: usize,
    pub pixel_format: PixelFormat,
    pub color_order: ColorOrder,
    pub pixel_direction: PixelDirection,
}

impl Patch {
    pub fn total_pixels(&self) -> usize {
        self.bars as usize * self.pixels_per_bar
    }

    fn pixels_per_universe(&self) -> usize {
        CHANNELS_PER_UNIVERSE / self.pixel_format.channel_count()
    }

    pub fn universe_count(&self) -> usize {
        let per_universe = self.pixels_per_universe();
        self.total_pixels().div_ceil(per_universe)
    }

    /// Maps each universe to its inclusive pixel range (docs section 12).
    pub fn universe_map(&self) -> Vec<UniverseRange> {
        let per_universe = self.pixels_per_universe();
        let total = self.total_pixels();
        (0..self.universe_count())
            .map(|universe_index| {
                let start = universe_index * per_universe;
                let end = ((universe_index + 1) * per_universe).min(total) - 1;
                UniverseRange { universe: universe_index as u32 + 1, start_pixel: start, end_pixel: end }
            })
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniverseRange {
    pub universe: u32,
    pub start_pixel: usize,
    pub end_pixel: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn initial_patch() -> Patch {
        Patch {
            bars: 10,
            pixels_per_bar: 60,
            pixel_format: PixelFormat::Rgbw,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
        }
    }

    #[test]
    fn initial_patch_needs_five_universes() {
        let patch = initial_patch();
        assert_eq!(patch.total_pixels(), 600);
        assert_eq!(patch.universe_count(), 5);
    }

    #[test]
    fn color_order_channel_counts_match_pixel_format() {
        assert_eq!(ColorOrder::Rgb.channel_count(), PixelFormat::Rgb.channel_count());
        assert_eq!(ColorOrder::Rgbw.channel_count(), PixelFormat::Rgbw.channel_count());
    }

    #[test]
    fn universe_map_matches_docs_table() {
        let patch = initial_patch();
        let map = patch.universe_map();
        assert_eq!(
            map,
            vec![
                UniverseRange { universe: 1, start_pixel: 0, end_pixel: 127 },
                UniverseRange { universe: 2, start_pixel: 128, end_pixel: 255 },
                UniverseRange { universe: 3, start_pixel: 256, end_pixel: 383 },
                UniverseRange { universe: 4, start_pixel: 384, end_pixel: 511 },
                UniverseRange { universe: 5, start_pixel: 512, end_pixel: 599 },
            ]
        );
    }
}
