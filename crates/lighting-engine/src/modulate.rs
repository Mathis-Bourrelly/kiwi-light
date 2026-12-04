use lighting_core::{Frame, GridCell};
use lighting_effects::{hsv_to_pixel, Effect, RenderContext};
use serde_json::{json, Value};

use crate::effect_spec::{build_effect_at, EffectSpec};

/// Where a modulated value comes from, read from the clock.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// Steps through its values, one every `every` seconds: fast, slow, fast…
    Alternate { values: Vec<Value>, every: f64 },
    /// A new number between `min` and `max` every `every` seconds.
    Random { min: f64, max: f64, every: f64, salt: u64 },
    /// A new fully saturated colour every `every` seconds.
    RandomColor { every: f64, salt: u64 },
    /// Swings between `min` and `max` over `every` seconds.
    Wave { min: f64, max: f64, every: f64, shape: Shape },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Sine,
    Triangle,
    Ramp,
    Square,
}

/// One parameter of the look, and what drives it. `path` points into the
/// look's parameters the JSON-pointer way: `/speed`, `/layers/1/opacity`.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub path: String,
    pub source: Source,
}

fn every(value: &Value) -> f64 {
    value.get("every").and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(1.0)
}

fn number(value: &Value, key: &str, default: f64) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(default)
}

impl Source {
    pub fn parse(value: &Value) -> Option<Source> {
        let salt = value.get("salt").and_then(Value::as_u64).unwrap_or(0);
        match value.get("type")?.as_str()? {
            "alternate" => {
                let values = value.get("values")?.as_array()?.clone();
                (!values.is_empty()).then_some(Source::Alternate { values, every: every(value) })
            }
            "random" => Some(Source::Random {
                min: number(value, "min", 0.0),
                max: number(value, "max", 1.0),
                every: every(value),
                salt,
            }),
            "random_color" => Some(Source::RandomColor { every: every(value), salt }),
            "wave" => Some(Source::Wave {
                min: number(value, "min", 0.0),
                max: number(value, "max", 1.0),
                every: every(value),
                shape: match value.get("shape").and_then(Value::as_str) {
                    Some("triangle") => Shape::Triangle,
                    Some("ramp") => Shape::Ramp,
                    Some("square") => Shape::Square,
                    _ => Shape::Sine,
                },
            }),
            _ => None,
        }
    }

    /// The value at this time. Random ones are drawn from the slot number, so
    /// the same moment always gives the same value: a preview and the show agree.
    pub fn value_at(&self, time: f64) -> Value {
        match self {
            Source::Alternate { values, every } => {
                let slot = (time / every).floor().rem_euclid(values.len() as f64) as usize;
                values[slot.min(values.len() - 1)].clone()
            }
            Source::Random { min, max, every, salt } => {
                let t = unit(*salt, (time / every).floor() as i64);
                json!(round(min + (max - min) * t))
            }
            Source::RandomColor { every, salt } => {
                let hue = unit(*salt, (time / every).floor() as i64) as f32;
                let pixel = hsv_to_pixel(hue, 1.0, 1.0);
                json!({ "r": pixel.r, "g": pixel.g, "b": pixel.b, "w": 0 })
            }
            Source::Wave { min, max, every, shape } => {
                let phase = (time / every).rem_euclid(1.0);
                let level = match shape {
                    Shape::Sine => 0.5 - 0.5 * (phase * std::f64::consts::TAU).cos(),
                    Shape::Triangle => 1.0 - (2.0 * phase - 1.0).abs(),
                    Shape::Ramp => phase,
                    Shape::Square => {
                        if phase < 0.5 {
                            0.0
                        } else {
                            1.0
                        }
                    }
                };
                json!(round(min + (max - min) * level))
            }
        }
    }
}

/// Three decimals: enough for any parameter, and a wave that has not moved
/// that much does not cost a rebuild.
fn round(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// A number in [0, 1) that depends only on the salt and the slot.
fn unit(salt: u64, slot: i64) -> f64 {
    let mut z = salt ^ (slot as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// A look whose parameters move with the music.
///
/// Effects take their parameters once, when built, so this rebuilds the look
/// whenever a driven value changes — on each switch of an alternation, each
/// new random draw, each step of a wave. The look's clock comes from the
/// frame being drawn, so a rebuilt effect carries on where it was.
pub struct Modulated {
    look: EffectSpec,
    bindings: Vec<Binding>,
    grid: Vec<GridCell>,
    depth: usize,
    inner: Option<Box<dyn Effect + Send>>,
    applied: Vec<Value>,
}

impl Modulated {
    pub fn new(look: EffectSpec, bindings: Vec<Binding>, grid: &[GridCell], depth: usize) -> Self {
        Self { look, bindings, grid: grid.to_vec(), depth, inner: None, applied: Vec::new() }
    }

    /// The look's parameters with the driven ones set to these values.
    fn params_with(&self, values: &[Value]) -> Value {
        let mut params = match &self.look.params {
            Value::Object(_) => self.look.params.clone(),
            _ => json!({}),
        };
        for (binding, value) in self.bindings.iter().zip(values) {
            if let Some(slot) = params.pointer_mut(&binding.path) {
                *slot = value.clone();
            } else if let (Some(key), Value::Object(map)) = (binding.path.strip_prefix('/'), &mut params) {
                if !key.contains('/') {
                    map.insert(key.to_string(), value.clone());
                }
            }
        }
        params
    }
}

impl Modulated {
    /// The look as the driven values stand at this time, rebuilt if they moved.
    fn current(&mut self, ctx: &RenderContext) -> &mut Box<dyn Effect + Send> {
        let values: Vec<Value> = self.bindings.iter().map(|b| b.source.value_at(ctx.time_seconds)).collect();
        if self.inner.is_none() || values != self.applied {
            let spec = EffectSpec::new(self.look.effect.clone(), self.params_with(&values));
            let mut effect = build_effect_at(&spec, &self.grid, self.depth + 1);
            effect.prepare(ctx);
            self.inner = Some(effect);
            self.applied = values;
        }
        self.inner.as_mut().expect("built just above")
    }
}

impl Effect for Modulated {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        self.current(ctx).render(ctx, frame);
    }

    fn render_lit(&mut self, ctx: &RenderContext, light: &Frame, frame: &mut Frame) {
        self.current(ctx).render_lit(ctx, light, frame);
    }

    fn lays_by_brightness(&self) -> bool {
        match &self.inner {
            Some(inner) => inner.lays_by_brightness(),
            None => self.look.effect == "gradient" && self.look.params.get("ramp").and_then(Value::as_str) == Some("brightness"),
        }
    }

    fn reset(&mut self) {
        self.inner = None;
    }

    fn parameters(&self) -> Value {
        json!({ "type": "modulate", "look": { "effect": self.look.effect, "params": self.look.params } })
    }
}

/// Reads the bindings of a `modulate` spec, skipping any it cannot follow.
pub fn parse_bindings(params: &Value) -> Vec<Binding> {
    params
        .get("bindings")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| {
            let path = entry.get("path")?.as_str()?.to_string();
            let source = Source::parse(entry.get("source")?)?;
            Some(Binding { path, source })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::{Pixel, Rig};

    fn red_at(effect: &mut Modulated, time: f64) -> u8 {
        let ctx = RenderContext { total_pixels: 4, time_seconds: time, frame_index: 0, seed: 0 };
        let mut frame = Frame::black(4);
        effect.render(&ctx, &mut frame);
        frame.get(0).copied().unwrap_or(Pixel::BLACK).r
    }

    fn solid_alternating(every: f64) -> Modulated {
        let grid = Rig::uniform(1, 4).logical_grid();
        let look = EffectSpec::new("solid", json!({ "color": { "r": 10, "g": 0, "b": 0, "w": 0 } }));
        let bindings = parse_bindings(&json!({ "bindings": [{
            "path": "/color",
            "source": { "type": "alternate", "every": every, "values": [
                { "r": 200, "g": 0, "b": 0, "w": 0 },
                { "r": 50, "g": 0, "b": 0, "w": 0 }
            ] }
        }] }));
        Modulated::new(look, bindings, &grid, 0)
    }

    #[test]
    fn alternate_switches_every_n_seconds() {
        let mut effect = solid_alternating(4.0);
        assert_eq!(red_at(&mut effect, 0.5), 200);
        assert_eq!(red_at(&mut effect, 3.9), 200);
        assert_eq!(red_at(&mut effect, 4.1), 50);
        assert_eq!(red_at(&mut effect, 8.0), 200);
    }

    #[test]
    fn a_random_value_holds_for_its_slot_and_stays_in_range() {
        let source = Source::Random { min: 2.0, max: 3.0, every: 2.0, salt: 7 };
        let a = source.value_at(4.1).as_f64().unwrap();
        assert_eq!(a, source.value_at(5.9).as_f64().unwrap());
        for second in 0..50 {
            let v = source.value_at(second as f64).as_f64().unwrap();
            assert!((2.0..=3.0).contains(&v), "{v}");
        }
    }

    #[test]
    fn a_wave_runs_from_min_to_max_and_back() {
        let source = Source::Wave { min: 0.0, max: 10.0, every: 4.0, shape: Shape::Triangle };
        assert_eq!(source.value_at(0.0).as_f64(), Some(0.0));
        assert_eq!(source.value_at(2.0).as_f64(), Some(10.0));
        assert_eq!(source.value_at(3.0).as_f64(), Some(5.0));
    }

    #[test]
    fn a_nested_path_reaches_into_a_stack() {
        let grid = Rig::uniform(1, 4).logical_grid();
        let look = EffectSpec::new("layers", json!({ "layers": [{ "effect": "solid", "opacity": 1.0 }] }));
        let bindings = vec![Binding { path: "/layers/0/opacity".into(), source: Source::Alternate { values: vec![json!(0.25)], every: 1.0 } }];
        let effect = Modulated::new(look, bindings, &grid, 0);
        assert_eq!(effect.params_with(&[json!(0.25)])["layers"][0]["opacity"], json!(0.25));
    }

    #[test]
    fn unknown_sources_are_skipped() {
        let bindings = parse_bindings(&json!({ "bindings": [
            { "path": "/speed", "source": { "type": "nonsense" } },
            { "path": "/speed", "source": { "type": "random", "min": 1, "max": 2 } }
        ] }));
        assert_eq!(bindings.len(), 1);
    }
}
