use serde::{Deserialize, Serialize};

const DEFAULT_BAR_SPACING: f32 = 0.5;

/// A single LED bar in the rig (docs section 8, 59). Position and yaw are in
/// the horizontal plane; height comes from pixel index, spacing is fixed per rig.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub id: u32,
    pub pixel_count: usize,
    pub x: f32,
    pub z: f32,
    #[serde(default)]
    pub rotation: f32,
}

/// The physical rig: an ordered collection of bars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rig {
    pub bars: Vec<Bar>,
}

impl Rig {
    /// Builds a rig of `bar_count` bars, each with `pixels_per_bar` pixels,
    /// numbered starting at 1 (matches the docs' "Bar 01".."Bar 10" convention),
    /// laid out in a line (docs section 60: LINE is the default layout).
    pub fn uniform(bar_count: u32, pixels_per_bar: usize) -> Self {
        let bars = (1..=bar_count)
            .map(|id| {
                let x = (id as f32 - (bar_count as f32 + 1.0) / 2.0) * DEFAULT_BAR_SPACING;
                Bar { id, pixel_count: pixels_per_bar, x, z: 0.0, rotation: 0.0 }
            })
            .collect();
        Self { bars }
    }

    pub fn total_pixels(&self) -> usize {
        self.bars.iter().map(|bar| bar.pixel_count).sum()
    }

    /// Restores every bar to the default evenly-spaced line layout (docs
    /// section 60), undoing any manual repositioning.
    pub fn reset_layout(&mut self) {
        let count = self.bars.len() as f32;
        for (index, bar) in self.bars.iter_mut().enumerate() {
            bar.x = (index as f32 - (count - 1.0) / 2.0) * DEFAULT_BAR_SPACING;
            bar.z = 0.0;
            bar.rotation = 0.0;
        }
    }

    pub fn set_bar_transform(&mut self, index: usize, x: f32, z: f32, rotation: f32) -> bool {
        match self.bars.get_mut(index) {
            Some(bar) => {
                bar.x = x;
                bar.z = z;
                bar.rotation = rotation;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_rig_matches_initial_hardware() {
        let rig = Rig::uniform(10, 60);
        assert_eq!(rig.bars.len(), 10);
        assert_eq!(rig.total_pixels(), 600);
        assert_eq!(rig.bars[0].id, 1);
        assert_eq!(rig.bars[9].id, 10);
    }

    #[test]
    fn uniform_rig_is_centered_and_evenly_spaced() {
        let rig = Rig::uniform(10, 60);
        let spacing = rig.bars[1].x - rig.bars[0].x;
        assert!((spacing - 0.5).abs() < f32::EPSILON);
        let center: f32 = rig.bars.iter().map(|b| b.x).sum::<f32>() / rig.bars.len() as f32;
        assert!(center.abs() < 1e-5);
    }

    #[test]
    fn set_bar_transform_updates_existing_bar() {
        let mut rig = Rig::uniform(3, 10);
        assert!(rig.set_bar_transform(1, 2.5, -1.0, 0.5));
        assert_eq!(rig.bars[1].x, 2.5);
        assert_eq!(rig.bars[1].z, -1.0);
        assert_eq!(rig.bars[1].rotation, 0.5);
    }

    #[test]
    fn set_bar_transform_rejects_out_of_range_index() {
        let mut rig = Rig::uniform(3, 10);
        assert!(!rig.set_bar_transform(10, 0.0, 0.0, 0.0));
    }

    #[test]
    fn reset_layout_restores_the_default_line() {
        let mut rig = Rig::uniform(4, 10);
        let original: Vec<f32> = rig.bars.iter().map(|b| b.x).collect();

        rig.set_bar_transform(0, 5.0, 3.0, 1.2);
        rig.set_bar_transform(2, -2.0, 1.0, 0.4);
        rig.reset_layout();

        let restored: Vec<f32> = rig.bars.iter().map(|b| b.x).collect();
        assert_eq!(restored, original);
        assert!(rig.bars.iter().all(|b| b.z == 0.0 && b.rotation == 0.0));
    }
}
