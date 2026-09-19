use crate::pixel::Pixel;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("pixel index {index} out of bounds (frame has {len} pixels)")]
    IndexOutOfBounds { index: usize, len: usize },
}

/// A full lighting frame: one RGBW value per pixel in the rig.
/// The renderer produces frames; the output worker consumes them (docs section 3, 29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pixels: Vec<Pixel>,
}

impl Frame {
    pub fn black(pixel_count: usize) -> Self {
        Self { pixels: vec![Pixel::BLACK; pixel_count] }
    }

    pub fn len(&self) -> usize {
        self.pixels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pixels.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Pixel> {
        self.pixels.get(index)
    }

    pub fn set(&mut self, index: usize, pixel: Pixel) -> Result<(), FrameError> {
        let len = self.pixels.len();
        let slot = self
            .pixels
            .get_mut(index)
            .ok_or(FrameError::IndexOutOfBounds { index, len })?;
        *slot = pixel;
        Ok(())
    }

    pub fn blackout(&mut self) {
        for pixel in &mut self.pixels {
            *pixel = Pixel::BLACK;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Pixel> {
        self.pixels.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_frame_has_requested_length() {
        let frame = Frame::black(600);
        assert_eq!(frame.len(), 600);
        assert!(frame.iter().all(|p| *p == Pixel::BLACK));
    }

    #[test]
    fn set_and_get_roundtrip() {
        let mut frame = Frame::black(4);
        frame.set(2, Pixel::new(10, 20, 30, 40)).unwrap();
        assert_eq!(frame.get(2), Some(&Pixel::new(10, 20, 30, 40)));
    }

    #[test]
    fn set_out_of_bounds_errors() {
        let mut frame = Frame::black(4);
        assert_eq!(
            frame.set(10, Pixel::BLACK),
            Err(FrameError::IndexOutOfBounds { index: 10, len: 4 })
        );
    }

    #[test]
    fn blackout_zeroes_all_pixels() {
        let mut frame = Frame::black(3);
        frame.set(0, Pixel::new(1, 2, 3, 4)).unwrap();
        frame.blackout();
        assert!(frame.iter().all(|p| *p == Pixel::BLACK));
    }
}
