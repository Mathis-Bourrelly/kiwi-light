/// Deterministic random effects must derive every value from (seed, ...) rather
/// than wall-clock entropy (docs section 20, section 2.4). This is a splitmix64
/// hash, not a general-purpose PRNG: given the same inputs it always returns the
/// same output, with no external dependency or hidden state.
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

/// A deterministic pseudo-random value in [0.0, 1.0) for the given seed and coordinates.
pub fn deterministic_unit(seed: u64, a: u64, b: u64) -> f32 {
    let mixed = splitmix64(seed ^ splitmix64(a).wrapping_mul(0x9E3779B1) ^ splitmix64(b).wrapping_mul(0x85EBCA6B));
    (mixed >> 11) as f32 / (1u64 << 53) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_inputs_produce_same_output() {
        assert_eq!(deterministic_unit(123, 4, 5), deterministic_unit(123, 4, 5));
    }

    #[test]
    fn different_seeds_usually_differ() {
        assert_ne!(deterministic_unit(1, 4, 5), deterministic_unit(2, 4, 5));
    }

    #[test]
    fn output_is_within_unit_range() {
        for i in 0..1000u64 {
            let v = deterministic_unit(42, i, 0);
            assert!((0.0..1.0).contains(&v));
        }
    }
}
