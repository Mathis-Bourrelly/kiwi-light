/// The shape of a repeating brightness envelope over one cycle, in [0.0, 1.0].
///
/// This exists so `pulse` covers what used to be a separate `breath` effect:
/// the two differed only in their curve, not in anything structural, and a
/// waveform choice is a parameter, not a whole effect (docs section 18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waveform {
    /// A plain sine: even, symmetric, no dwell at the extremes.
    Sine,
    /// Eased triangle — lingers at full and at dark, the way breathing does.
    Breath,
    /// Linear up, linear down: a sharp point at each extreme.
    Triangle,
    /// Ramps up, then drops instantly — a repeating fade-in.
    Sawtooth,
    /// Hard on/off at 50% duty. For a duty cycle you can set, use `strobe`.
    Square,
}

impl Waveform {
    /// Samples the envelope. `phase` is in cycles; only its fractional part
    /// matters, and negative values wrap the same way.
    pub fn sample(self, phase: f32) -> f32 {
        let t = phase.rem_euclid(1.0);
        match self {
            Waveform::Sine => (t * std::f32::consts::TAU).sin() * 0.5 + 0.5,
            Waveform::Breath => {
                let triangle = 1.0 - (2.0 * t - 1.0).abs();
                triangle * triangle * (3.0 - 2.0 * triangle)
            }
            Waveform::Triangle => 1.0 - (2.0 * t - 1.0).abs(),
            Waveform::Sawtooth => t,
            Waveform::Square => {
                if t < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// How a one-shot transition distributes its progress over its duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    Linear,
    /// Slow at both ends, quick through the middle — the natural default for
    /// a cue crossfade, since a linear fade reads as starting abruptly.
    Smooth,
    /// Slow start, fast finish.
    EaseIn,
    /// Fast start, slow finish.
    EaseOut,
}

impl Easing {
    /// Maps linear progress in [0.0, 1.0] onto eased progress.
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::Smooth => t * t * (3.0 - 2.0 * t),
            Easing::EaseIn => t * t,
            Easing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_waveform_stays_in_range_over_a_full_cycle() {
        let waveforms =
            [Waveform::Sine, Waveform::Breath, Waveform::Triangle, Waveform::Sawtooth, Waveform::Square];
        for waveform in waveforms {
            for step in 0..64 {
                let value = waveform.sample(step as f32 / 64.0);
                assert!((0.0..=1.0).contains(&value), "{waveform:?} left range at {step}: {value}");
            }
        }
    }

    #[test]
    fn negative_phase_wraps_like_positive_phase() {
        // Effects hand this a negative phase whenever speed is negative.
        assert!((Waveform::Breath.sample(-0.25) - Waveform::Breath.sample(0.75)).abs() < 1e-6);
    }

    #[test]
    fn breath_dwells_longer_at_full_than_a_triangle_does() {
        // The eased curve is what made `breath` feel organic next to `pulse`.
        let breath = Waveform::Breath.sample(0.45);
        let triangle = Waveform::Triangle.sample(0.45);
        assert!(breath > triangle, "eased {breath} should sit above linear {triangle} near the peak");
    }

    #[test]
    fn easings_all_run_from_zero_to_one() {
        for easing in [Easing::Linear, Easing::Smooth, Easing::EaseIn, Easing::EaseOut] {
            assert!(easing.apply(0.0).abs() < 1e-6, "{easing:?} should start at 0");
            assert!((easing.apply(1.0) - 1.0).abs() < 1e-6, "{easing:?} should end at 1");
        }
    }
}
