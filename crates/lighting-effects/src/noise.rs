use crate::random::deterministic_unit;

/// Smooth 1D value noise: interpolates between deterministic random values at
/// integer lattice points, so nearby inputs produce nearby outputs (unlike raw
/// hashing, which is white noise). `channel` lets multiple independent noise
/// streams share the same seed without correlating.
pub fn value_noise_1d(seed: u64, channel: u64, x: f32) -> f32 {
    let x0 = x.floor();
    let t = x - x0;
    let i0 = x0 as i64 as u64;
    let i1 = i0.wrapping_add(1);

    let a = deterministic_unit(seed, channel, i0);
    let b = deterministic_unit(seed, channel, i1);

    let smooth_t = t * t * (3.0 - 2.0 * t);
    a + (b - a) * smooth_t
}

/// Smooth 2D value noise: the same idea as `value_noise_1d` on a lattice of
/// squares, interpolating the four corners of the cell a point falls in.
///
/// An effect that draws on the rig's real layout needs a field that varies in
/// both directions; a 1D field run over a 2D rig gives stripes, which is what
/// every texture built on it ends up looking like.
pub fn value_noise_2d(seed: u64, channel: u64, x: f32, y: f32) -> f32 {
    let x0 = x.floor();
    let y0 = y.floor();
    let tx = x - x0;
    let ty = y - y0;

    // The lattice coordinate is mixed into one key so the two axes cannot
    // alias onto each other: a point at (3, 4) must not hash like (4, 3).
    let corner = |ix: i64, iy: i64| {
        let key = (ix as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (iy as u64).wrapping_mul(0xC2B2AE3D27D4EB4F);
        deterministic_unit(seed, channel, key)
    };

    let (ix, iy) = (x0 as i64, y0 as i64);
    let a = corner(ix, iy);
    let b = corner(ix + 1, iy);
    let c = corner(ix, iy + 1);
    let d = corner(ix + 1, iy + 1);

    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);

    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

/// Several octaves of 2D noise stacked, each half the size and half the weight
/// of the one before: the difference between a soft blob and something with
/// detail in it at more than one scale.
pub fn fbm_2d(seed: u64, channel: u64, x: f32, y: f32, octaves: u32) -> f32 {
    let mut value = 0.0;
    let mut amplitude = 1.0;
    let mut total = 0.0;
    let mut frequency = 1.0;

    for octave in 0..octaves.clamp(1, 6) {
        value += amplitude * value_noise_2d(seed, channel + octave as u64 * 101, x * frequency, y * frequency);
        total += amplitude;
        amplitude *= 0.5;
        frequency *= 2.0;
    }

    if total > 0.0 {
        value / total
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_continuous_at_lattice_points() {
        let a = value_noise_1d(1, 0, 2.0);
        let b = value_noise_1d(1, 0, 2.0001);
        assert!((a - b).abs() < 0.01);
    }

    #[test]
    fn same_inputs_are_deterministic() {
        assert_eq!(value_noise_1d(7, 2, 3.42), value_noise_1d(7, 2, 3.42));
    }

    #[test]
    fn stays_within_unit_range() {
        for i in 0..200 {
            let x = i as f32 * 0.1;
            let v = value_noise_1d(5, 1, x);
            assert!((0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn two_dimensional_noise_is_continuous() {
        let a = value_noise_2d(1, 0, 2.0, 3.0);
        let b = value_noise_2d(1, 0, 2.0001, 3.0001);
        assert!((a - b).abs() < 0.01, "{a} vs {b}");
    }

    #[test]
    fn two_dimensional_noise_stays_within_unit_range() {
        for i in 0..60 {
            for j in 0..60 {
                let v = value_noise_2d(5, 1, i as f32 * 0.37, j as f32 * 0.21);
                assert!((0.0..=1.0).contains(&v), "{v}");
            }
        }
    }

    #[test]
    fn the_two_axes_do_not_alias_onto_each_other() {
        // A field where (3, 4) looks like (4, 3) is a field with a diagonal
        // seam running through every texture built on it.
        assert_ne!(value_noise_2d(9, 0, 3.0, 4.0), value_noise_2d(9, 0, 4.0, 3.0));
    }

    #[test]
    fn stacking_octaves_stays_within_unit_range_and_adds_detail() {
        let mut coarse_changes = 0.0;
        let mut detailed_changes = 0.0;

        for i in 0..200 {
            let x = i as f32 * 0.05;
            let coarse = fbm_2d(3, 0, x, 0.5, 1);
            let detailed = fbm_2d(3, 0, x, 0.5, 4);
            assert!((0.0..=1.0).contains(&coarse));
            assert!((0.0..=1.0).contains(&detailed));

            if i > 0 {
                coarse_changes += (coarse - fbm_2d(3, 0, x - 0.05, 0.5, 1)).abs();
                detailed_changes += (detailed - fbm_2d(3, 0, x - 0.05, 0.5, 4)).abs();
            }
        }

        assert!(detailed_changes > coarse_changes, "more octaves should wobble more, not less");
    }
}
