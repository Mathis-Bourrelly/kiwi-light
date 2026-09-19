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
}
