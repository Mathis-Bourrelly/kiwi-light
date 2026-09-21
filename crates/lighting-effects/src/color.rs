use lighting_core::{Frame, Pixel};

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

pub fn lerp_pixel(a: Pixel, b: Pixel, t: f32) -> Pixel {
    let t = t.clamp(0.0, 1.0);
    Pixel::new(lerp_u8(a.r, b.r, t), lerp_u8(a.g, b.g, t), lerp_u8(a.b, b.b, t), lerp_u8(a.w, b.w, t))
}

fn scale_u8(v: u8, factor: f32) -> u8 {
    (v as f32 * factor).round().clamp(0.0, 255.0) as u8
}

pub fn scale_pixel(p: Pixel, factor: f32) -> Pixel {
    let factor = factor.clamp(0.0, 1.0);
    Pixel::new(scale_u8(p.r, factor), scale_u8(p.g, factor), scale_u8(p.b, factor), scale_u8(p.w, factor))
}

pub fn fill(frame: &mut Frame, color: Pixel) {
    for i in 0..frame.len() {
        let _ = frame.set(i, color);
    }
}

/// Converts HSV (each in [0.0, 1.0]) to a Pixel with W=0. Used by effects that
/// cycle through the color wheel (rainbow, plasma) rather than a fixed color.
pub fn hsv_to_pixel(h: f32, s: f32, v: f32) -> Pixel {
    let h = h.rem_euclid(1.0) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    let i = h.floor() as i32;
    let f = h - h.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));

    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };

    let to_u8 = |c: f32| (c * 255.0).round().clamp(0.0, 255.0) as u8;
    Pixel::new(to_u8(r), to_u8(g), to_u8(b), 0)
}

/// Multi-stop gradient lookup: `stops` are `(position, color)` pairs sorted by
/// position, spanning [0.0, 1.0]. Shared by textured effects (fire, water,
/// lava, ...) so each one doesn't reimplement its own gradient walk.
/// A color's hue, saturation and value, each in [0.0, 1.0]. Grey and black
/// have no meaningful hue, so they report 0.0 — callers that sweep between two
/// colors should treat a zero saturation as "take the other one's hue".
pub fn pixel_to_hsv(p: Pixel) -> (f32, f32, f32) {
    let (r, g, b) = (p.r as f32 / 255.0, p.g as f32 / 255.0, p.b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta <= f32::EPSILON {
        return (0.0, 0.0, max);
    }

    let sector = if max == r {
        (g - b) / delta
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    ((sector / 6.0).rem_euclid(1.0), delta / max, max)
}

/// Rotates a color's hue, keeping its saturation and brightness.
///
/// Grey and black have no hue to rotate, so they pass through untouched, and
/// the white channel is carried over as-is: it is a separate physical LED, not
/// part of the RGB hue.
pub fn shift_hue(p: Pixel, amount: f32) -> Pixel {
    if amount == 0.0 {
        return p;
    }
    let (hue, saturation, value) = pixel_to_hsv(p);
    if saturation <= f32::EPSILON {
        return p;
    }
    let shifted = hsv_to_pixel(hue + amount, saturation, value);
    Pixel::new(shifted.r, shifted.g, shifted.b, p.w)
}

/// Blends two colors *around the color wheel* rather than straight through
/// RGB space: green to violet travels via cyan and blue, the way a hue sweep
/// does, instead of passing through the muddy grey that a direct RGB blend
/// gives. This is what lets an effect be defined by two colors the operator
/// picks instead of by an abstract hue offset.
pub fn hue_sweep(a: Pixel, b: Pixel, t: f32) -> Pixel {
    let t = t.clamp(0.0, 1.0);
    let (a_hue, a_sat, a_val) = pixel_to_hsv(a);
    let (b_hue, b_sat, b_val) = pixel_to_hsv(b);

    // A greyscale endpoint has no hue of its own; borrowing the other end's
    // keeps the sweep from lurching to red on its way in or out of white.
    let a_hue = if a_sat <= f32::EPSILON { b_hue } else { a_hue };
    let b_hue = if b_sat <= f32::EPSILON { a_hue } else { b_hue };

    // Take the short way round, so adjacent colors never sweep the long arc.
    let mut delta = b_hue - a_hue;
    if delta > 0.5 {
        delta -= 1.0;
    } else if delta < -0.5 {
        delta += 1.0;
    }

    let swept = hsv_to_pixel(a_hue + delta * t, a_sat + (b_sat - a_sat) * t, a_val + (b_val - a_val) * t);
    let white = (a.w as f32 + (b.w as f32 - a.w as f32) * t).round().clamp(0.0, 255.0) as u8;
    Pixel::new(swept.r, swept.g, swept.b, white)
}

pub fn palette(stops: &[(f32, Pixel)], t: f32) -> Pixel {
    let t = t.clamp(0.0, 1.0);
    for window in stops.windows(2) {
        let (pos_a, color_a) = window[0];
        let (pos_b, color_b) = window[1];
        if t <= pos_b {
            let span = pos_b - pos_a;
            let local_t = if span > 0.0 { (t - pos_a) / span } else { 0.0 };
            return lerp_pixel(color_a, color_b, local_t);
        }
    }
    stops[stops.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lerp_pixel_at_extremes() {
        let a = Pixel::new(0, 0, 0, 0);
        let b = Pixel::new(200, 100, 50, 255);
        assert_eq!(lerp_pixel(a, b, 0.0), a);
        assert_eq!(lerp_pixel(a, b, 1.0), b);
    }

    #[test]
    fn scale_pixel_zero_is_black() {
        let p = Pixel::new(255, 255, 255, 255);
        assert_eq!(scale_pixel(p, 0.0), Pixel::BLACK);
        assert_eq!(scale_pixel(p, 1.0), p);
    }

    #[test]
    fn hsv_primary_colors() {
        assert_eq!(hsv_to_pixel(0.0, 1.0, 1.0), Pixel::new(255, 0, 0, 0));
        assert_eq!(hsv_to_pixel(1.0 / 3.0, 1.0, 1.0), Pixel::new(0, 255, 0, 0));
        assert_eq!(hsv_to_pixel(2.0 / 3.0, 1.0, 1.0), Pixel::new(0, 0, 255, 0));
    }

    #[test]
    fn hsv_zero_saturation_is_grayscale() {
        let p = hsv_to_pixel(0.5, 0.0, 0.6);
        assert_eq!(p, Pixel::new(153, 153, 153, 0));
    }

    #[test]
    fn palette_interpolates_between_stops() {
        let stops = [(0.0, Pixel::new(0, 0, 0, 0)), (1.0, Pixel::new(200, 0, 0, 0))];
        assert_eq!(palette(&stops, 0.0), Pixel::new(0, 0, 0, 0));
        assert_eq!(palette(&stops, 1.0), Pixel::new(200, 0, 0, 0));
        assert_eq!(palette(&stops, 0.5), Pixel::new(100, 0, 0, 0));
    }

    #[test]
    fn fill_sets_every_pixel() {
        let mut frame = Frame::black(5);
        let color = Pixel::new(1, 2, 3, 4);
        fill(&mut frame, color);
        assert!(frame.iter().all(|p| *p == color));
    }
}
