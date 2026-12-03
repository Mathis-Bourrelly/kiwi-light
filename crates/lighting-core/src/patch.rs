use serde::{Deserialize, Serialize};

use crate::{Frame, Pixel};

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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub bars: u32,
    pub pixels_per_bar: usize,
    pub pixel_format: PixelFormat,
    pub color_order: ColorOrder,
    pub pixel_direction: PixelDirection,
    /// The universe the first pixel goes out on; the rest follow in order.
    /// Nodes disagree on where counting starts: sACN begins at 1, while many
    /// Art-Net nodes listen from 0 (a Clen CL-104PS takes 0-3 even though its
    /// screen reads "ART 1-4"). Shows saved before this existed start at 1.
    #[serde(default = "default_first_universe")]
    pub first_universe: u32,
    /// How these LEDs answer the values sent to them. Shows saved before this
    /// existed get the neutral calibration, so they look exactly as before.
    #[serde(default)]
    pub calibration: Calibration,
}

/// Corrects the frame for the real LEDs, just before it goes out. Effects
/// pick their colours on a screen, which is gamma-encoded, while an LED's
/// light grows in proportion to the value it gets: sent as is, mid tones come
/// out far too bright and gradients look washed out. The gains balance the
/// channels, e.g. to warm up a cold white LED.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calibration {
    /// 1.0 sends values unchanged; around 2.2 makes LEDs track a screen.
    pub gamma: f32,
    /// Per-channel output level, 0.0 to 1.0, applied after the gamma.
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub white: f32,
    /// How much of the grey every RGB colour contains (the lowest of its R, G
    /// and B) moves onto the white LED, 0.0 to 1.0. A pink then comes out as
    /// red plus white light rather than red with some green and blue, which
    /// reads far truer on the bars; effects need no change.
    pub white_mix: f32,
}

impl Default for Calibration {
    fn default() -> Self {
        Self { gamma: 1.0, red: 1.0, green: 1.0, blue: 1.0, white: 1.0, white_mix: 0.0 }
    }
}

impl Calibration {
    pub const MIN_GAMMA: f32 = 1.0;
    pub const MAX_GAMMA: f32 = 3.0;

    /// Clamped into range, so a bad value from a file or the UI cannot blank
    /// or overflow the output.
    pub fn sanitized(self) -> Self {
        let gain = |value: f32| if value.is_finite() { value.clamp(0.0, 1.0) } else { 1.0 };
        let gamma = if self.gamma.is_finite() { self.gamma.clamp(Self::MIN_GAMMA, Self::MAX_GAMMA) } else { 1.0 };
        Self {
            gamma,
            red: gain(self.red),
            green: gain(self.green),
            blue: gain(self.blue),
            white: gain(self.white),
            white_mix: if self.white_mix.is_finite() { self.white_mix.clamp(0.0, 1.0) } else { 0.0 },
        }
    }

    /// Moves the shared grey of R, G and B onto W, before the gamma so both
    /// work on the values the effect chose.
    fn mix_white(&self, pixel: Pixel) -> Pixel {
        if self.white_mix <= 0.0 {
            return pixel;
        }
        let grey = (pixel.r.min(pixel.g).min(pixel.b) as f32 * self.white_mix).round() as u8;
        Pixel::new(pixel.r - grey, pixel.g - grey, pixel.b - grey, pixel.w.saturating_add(grey))
    }

    /// One lookup table per channel, built once per frame rather than doing
    /// four `powf` calls for every pixel.
    fn table(&self, gain: f32) -> [u8; 256] {
        let mut table = [0u8; 256];
        for (value, out) in table.iter_mut().enumerate() {
            let level = (value as f32 / 255.0).powf(self.gamma) * gain;
            *out = (level * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        table
    }

    pub fn apply(&self, frame: &Frame) -> Frame {
        let calibration = self.sanitized();
        if calibration == Self::default() {
            return frame.clone();
        }
        let [red, green, blue, white] =
            [calibration.red, calibration.green, calibration.blue, calibration.white].map(|gain| calibration.table(gain));
        let mut out = Frame::black(frame.len());
        for (index, pixel) in frame.iter().enumerate() {
            let pixel = calibration.mix_white(*pixel);
            let corrected =
                Pixel::new(red[pixel.r as usize], green[pixel.g as usize], blue[pixel.b as usize], white[pixel.w as usize]);
            let _ = out.set(index, corrected);
        }
        out
    }
}

fn default_first_universe() -> u32 {
    1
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
                UniverseRange { universe: self.first_universe + universe_index as u32, start_pixel: start, end_pixel: end }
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
            first_universe: 1,
            calibration: Default::default(),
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

    #[test]
    fn universes_count_up_from_the_first_universe() {
        let patch = Patch { first_universe: 0, ..initial_patch() };
        let universes: Vec<u32> = patch.universe_map().iter().map(|range| range.universe).collect();
        assert_eq!(universes, vec![0, 1, 2, 3, 4]);
    }

    fn one_pixel(pixel: Pixel) -> Frame {
        let mut frame = Frame::black(1);
        frame.set(0, pixel).unwrap();
        frame
    }

    #[test]
    fn the_default_calibration_changes_nothing() {
        let frame = one_pixel(Pixel::new(10, 128, 200, 255));
        assert_eq!(Calibration::default().apply(&frame), frame);
    }

    #[test]
    fn gamma_darkens_mid_tones_and_keeps_both_ends() {
        let calibration = Calibration { gamma: 2.2, ..Calibration::default() };
        let out = calibration.apply(&one_pixel(Pixel::new(0, 128, 255, 64)));
        let pixel = out.get(0).unwrap();
        assert_eq!(pixel.r, 0);
        assert_eq!(pixel.g, 56, "half a screen value is about a fifth of the light");
        assert_eq!(pixel.b, 255);
        assert_eq!(pixel.w, 12);
    }

    #[test]
    fn gains_scale_each_channel_on_its_own() {
        let calibration = Calibration { white: 0.5, blue: 0.0, ..Calibration::default() };
        let out = calibration.apply(&one_pixel(Pixel::new(200, 200, 200, 200)));
        assert_eq!(out.get(0), Some(&Pixel::new(200, 200, 0, 100)));
    }

    #[test]
    fn out_of_range_settings_are_clamped() {
        let wild =
            Calibration { gamma: 50.0, red: 4.0, green: -1.0, blue: f32::NAN, white: 1.0, white_mix: 2.0 }.sanitized();
        assert_eq!(wild, Calibration { gamma: 3.0, red: 1.0, green: 0.0, blue: 1.0, white: 1.0, white_mix: 1.0 });
    }

    #[test]
    fn white_mix_moves_the_shared_grey_onto_the_white_led() {
        let calibration = Calibration { white_mix: 1.0, ..Calibration::default() };
        let pink = calibration.apply(&one_pixel(Pixel::new(255, 128, 192, 0)));
        assert_eq!(pink.get(0), Some(&Pixel::new(127, 0, 64, 128)));

        let half = Calibration { white_mix: 0.5, ..Calibration::default() };
        let grey = half.apply(&one_pixel(Pixel::new(100, 100, 100, 250)));
        assert_eq!(grey.get(0), Some(&Pixel::new(50, 50, 50, 255)), "W saturates instead of wrapping");
    }

    #[test]
    fn white_mix_leaves_pure_colours_alone() {
        let calibration = Calibration { white_mix: 1.0, ..Calibration::default() };
        let red = one_pixel(Pixel::new(255, 0, 0, 0));
        assert_eq!(calibration.apply(&red), red);
    }

    #[test]
    fn a_calibration_saved_before_white_mix_still_loads() {
        let json = r#"{"gamma":2.2,"red":1.0,"green":1.0,"blue":0.9,"white":0.8}"#;
        let calibration: Calibration = serde_json::from_str(json).unwrap();
        assert_eq!(calibration.white_mix, 0.0);
        assert_eq!(calibration.blue, 0.9);
    }

    #[test]
    fn a_patch_saved_without_a_first_universe_starts_at_one() {
        let json = r#"{"bars":1,"pixels_per_bar":10,"pixel_format":"RGBW","color_order":"RGBW","pixel_direction":"forward"}"#;
        let patch: Patch = serde_json::from_str(json).unwrap();
        assert_eq!(patch.first_universe, 1);
        assert_eq!(patch.calibration, Calibration::default());
    }
}
