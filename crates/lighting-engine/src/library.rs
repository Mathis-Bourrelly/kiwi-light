//! Looks that point at other looks.
//!
//! A look kept in the show's library can be used in many places — a cue, a
//! clip of a sequence, a layer of another look — and each of those holds a
//! link to it rather than a copy: `{ "effect": "look", "params": { "id": … } }`.
//! Editing the look then changes every place that uses it. The engine follows
//! the links just before it builds an effect.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::effect_spec::EffectSpec;

/// How many links deep a look may point before the chain is cut: a look that
/// ends up linking back to itself goes dark instead of looping forever.
const MAX_LINKS: usize = 8;

fn dark() -> Value {
    json!({ "effect": "solid", "params": { "intensity": 0.0 } })
}

/// The look with every link in it replaced by what it links to now. A link to
/// a look that no longer exists is dark.
pub fn resolve(spec: &EffectSpec, looks: &HashMap<String, EffectSpec>) -> EffectSpec {
    let value = json!({ "effect": spec.effect, "params": spec.params });
    let resolved = follow(&value, looks, 0);
    EffectSpec::new(
        resolved.get("effect").and_then(Value::as_str).unwrap_or("solid"),
        resolved.get("params").cloned().unwrap_or(Value::Null),
    )
}

fn follow(value: &Value, looks: &HashMap<String, EffectSpec>, depth: usize) -> Value {
    match value {
        Value::Object(map) if map.get("effect").and_then(Value::as_str) == Some("look") => {
            let id = map.get("params").and_then(|p| p.get("id")).and_then(Value::as_str);
            match id.and_then(|id| looks.get(id)) {
                Some(target) if depth < MAX_LINKS => {
                    // A layer keeps its own blend and opacity around the look it links to.
                    let mut linked = map.clone();
                    linked.insert("effect".into(), json!(target.effect));
                    linked.insert("params".into(), target.params.clone());
                    follow(&Value::Object(linked), looks, depth + 1)
                }
                _ => {
                    let mut gone = map.clone();
                    if let Value::Object(dark) = dark() {
                        gone.extend(dark);
                    }
                    Value::Object(gone)
                }
            }
        }
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), follow(v, looks, depth))).collect()),
        Value::Array(items) => Value::Array(items.iter().map(|v| follow(v, looks, depth)).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(id: &str) -> Value {
        json!({ "effect": "look", "params": { "id": id } })
    }

    fn library() -> HashMap<String, EffectSpec> {
        let mut looks = HashMap::new();
        looks.insert("red".to_string(), EffectSpec::new("solid", json!({ "color": { "r": 255, "g": 0, "b": 0, "w": 0 } })));
        looks.insert("loop".to_string(), EffectSpec::new("look", json!({ "id": "loop" })));
        looks
    }

    #[test]
    fn a_link_plays_the_look_it_points_at() {
        let resolved = resolve(&EffectSpec::new("look", json!({ "id": "red" })), &library());
        assert_eq!(resolved.effect, "solid");
        assert_eq!(resolved.params["color"]["r"], json!(255));
    }

    #[test]
    fn a_link_inside_a_stack_keeps_its_blend() {
        let mut layer = link("red");
        layer["blend"] = json!("over");
        let stack = EffectSpec::new("layers", json!({ "layers": [layer] }));
        let resolved = resolve(&stack, &library());
        assert_eq!(resolved.params["layers"][0]["effect"], json!("solid"));
        assert_eq!(resolved.params["layers"][0]["blend"], json!("over"));
    }

    #[test]
    fn a_missing_or_looping_link_goes_dark() {
        let gone = resolve(&EffectSpec::new("look", json!({ "id": "nowhere" })), &library());
        assert_eq!((gone.effect.as_str(), gone.params["intensity"].as_f64()), ("solid", Some(0.0)));
        let looping = resolve(&EffectSpec::new("look", json!({ "id": "loop" })), &library());
        assert_eq!(looping.effect, "solid");
    }
}
