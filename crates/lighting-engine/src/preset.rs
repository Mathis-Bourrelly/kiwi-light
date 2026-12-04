use serde::{Deserialize, Serialize};

use crate::effect_spec::EffectSpec;

/// A named, reusable effect configuration (docs section 65): unlike a cue, a
/// preset carries no transition — it's just "this effect with these params,
/// saved under a name" so it can be reused across many cues.
///
/// In the library a preset is a *look*: it has an id that cues, sequences and
/// other looks link to, and the node graph it was built with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    /// Stable across renames; empty in shows saved before looks were linked,
    /// until the show is opened and one is given.
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub effect: EffectSpec,
    /// The nodes it was built with, kept as the editor wrote them. The engine
    /// plays `effect`, which the editor compiles from them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<serde_json::Value>,
}

impl Preset {
    pub fn new(name: impl Into<String>, effect: EffectSpec) -> Self {
        Self { id: new_id(), name: name.into(), effect, graph: None }
    }

    /// Gives it an id if it has none yet. True when it had to.
    pub fn ensure_id(&mut self) -> bool {
        if self.id.is_empty() {
            self.id = new_id();
            return true;
        }
        false
    }
}

/// A short id nobody else has: the time and a counter, mixed.
pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut z = nanos ^ COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    format!("{:012x}", (z ^ (z >> 31)) & 0xFFFF_FFFF_FFFF)
}
