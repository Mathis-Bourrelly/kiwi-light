use serde::{Deserialize, Serialize};

/// A single RGBW pixel. The engine always manipulates pixels in this form;
/// physical color-order mapping happens only in the output layer (see docs section 10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pixel {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub w: u8,
}

impl Pixel {
    pub const BLACK: Pixel = Pixel { r: 0, g: 0, b: 0, w: 0 };

    pub fn new(r: u8, g: u8, b: u8, w: u8) -> Self {
        Self { r, g, b, w }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_pixel_is_all_zero() {
        assert_eq!(Pixel::BLACK, Pixel::new(0, 0, 0, 0));
    }

    #[test]
    fn serializes_roundtrip() {
        let p = Pixel::new(255, 0, 50, 0);
        let json = serde_json::to_string(&p).unwrap();
        let back: Pixel = serde_json::from_str(&json).unwrap();
        assert_eq!(p, back);
    }
}
