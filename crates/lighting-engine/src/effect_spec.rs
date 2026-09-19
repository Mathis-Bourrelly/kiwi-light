use lighting_core::Pixel;
use lighting_effects::{
    Alternate, Aurora, Breath, CenterOut, Chase, Circle, Comet, Direction, Effect, Embers, Fade, Fire, Flash, Gradient,
    Lava, Leaves, Lightning, Mirror, OutsideIn, Plasma, Pulse, Rain, Rainbow, Randomize, Ripple, Solid, Sparkle, Strobe,
    Water, Wave, Wind, Wipe,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A serializable description of an effect and its parameters (docs section 13:
/// effects are stored parametrically, never as raw frames).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectSpec {
    pub effect: String,
    #[serde(default)]
    pub params: Value,
}

impl EffectSpec {
    pub fn new(effect: impl Into<String>, params: Value) -> Self {
        Self { effect: effect.into(), params }
    }
}

fn num(params: &Value, key: &str, default: f32) -> f32 {
    params.get(key).and_then(Value::as_f64).map(|v| v as f32).unwrap_or(default)
}

fn integer(params: &Value, key: &str, default: u64) -> u64 {
    params.get(key).and_then(Value::as_u64).unwrap_or(default)
}

fn color(params: &Value, key: &str, default: Pixel) -> Pixel {
    let Some(c) = params.get(key) else { return default };
    Pixel::new(
        c.get("r").and_then(Value::as_u64).unwrap_or(default.r as u64) as u8,
        c.get("g").and_then(Value::as_u64).unwrap_or(default.g as u64) as u8,
        c.get("b").and_then(Value::as_u64).unwrap_or(default.b as u64) as u8,
        c.get("w").and_then(Value::as_u64).unwrap_or(default.w as u64) as u8,
    )
}

fn direction(params: &Value, key: &str, default: Direction) -> Direction {
    match params.get(key).and_then(Value::as_str) {
        Some("right_to_left") => Direction::RightToLeft,
        Some("left_to_right") => Direction::LeftToRight,
        _ => default,
    }
}

/// Builds a live effect from its spec. `pixels_per_bar` comes from the patch,
/// not the DSL — geometry is hardware, not an effect parameter (docs section 101).
pub fn build_effect(spec: &EffectSpec, pixels_per_bar: usize) -> Box<dyn Effect + Send> {
    let p = &spec.params;
    match spec.effect.as_str() {
        "solid" => Box::new(Solid { color: color(p, "color", Pixel::new(0, 120, 255, 0)) }),
        "fade" => Box::new(Fade {
            from: color(p, "from", Pixel::BLACK),
            to: color(p, "to", Pixel::new(255, 0, 80, 0)),
            duration_seconds: num(p, "duration", 3.0) as f64,
        }),
        "pulse" => Box::new(Pulse { color: color(p, "color", Pixel::new(200, 0, 0, 0)), speed: num(p, "speed", 0.5) }),
        "gradient" => Box::new(Gradient {
            start: color(p, "start", Pixel::new(255, 0, 0, 0)),
            end: color(p, "end", Pixel::new(0, 0, 255, 0)),
        }),
        "strobe" => Box::new(Strobe {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            frequency_hz: num(p, "frequency", 5.0),
            duty_cycle: num(p, "duty_cycle", 0.3),
        }),
        "flash" => Box::new(Flash {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            duration_seconds: num(p, "duration", 0.2) as f64,
        }),
        "chase" => Box::new(Chase {
            color: color(p, "color", Pixel::new(255, 120, 0, 0)),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 15.0),
            size: integer(p, "size", 5) as usize,
            direction: direction(p, "direction", Direction::LeftToRight),
        }),
        "sparkle" => {
            Box::new(Sparkle { color: color(p, "color", Pixel::new(255, 255, 255, 255)), density: num(p, "density", 0.15) })
        }
        "fire" => Box::new(Fire {
            pixels_per_bar,
            height: num(p, "height", 0.75),
            turbulence: num(p, "turbulence", 0.6),
            speed: num(p, "speed", 2.5),
        }),
        "rainbow" => Box::new(Rainbow {
            speed: num(p, "speed", 0.2),
            spread: num(p, "spread", 1.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "wipe" => Box::new(Wipe {
            color: color(p, "color", Pixel::new(255, 255, 255, 255)),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.5),
            direction: direction(p, "direction", Direction::LeftToRight),
        }),
        "random" => Box::new(Randomize { speed: num(p, "speed", 2.0) }),
        "breath" => Box::new(Breath { color: color(p, "color", Pixel::new(0, 120, 255, 0)), speed: num(p, "speed", 0.3) }),
        "mirror" => Box::new(Mirror {
            color: color(p, "color", Pixel::new(0, 200, 255, 0)),
            speed: num(p, "speed", 0.3),
            width: num(p, "width", 0.1),
        }),
        "center_out" => Box::new(CenterOut {
            color: color(p, "color", Pixel::new(255, 255, 255, 0)),
            speed: num(p, "speed", 0.5),
            width: num(p, "width", 0.1),
        }),
        "outside_in" => Box::new(OutsideIn {
            color: color(p, "color", Pixel::new(255, 255, 255, 0)),
            speed: num(p, "speed", 0.5),
            width: num(p, "width", 0.1),
        }),
        "alternate" => Box::new(Alternate {
            color_a: color(p, "color_a", Pixel::new(255, 0, 0, 0)),
            color_b: color(p, "color_b", Pixel::new(0, 0, 255, 0)),
            speed: num(p, "speed", 1.0),
            group_size: integer(p, "group_size", 5) as usize,
        }),
        "plasma" => Box::new(Plasma {
            speed: num(p, "speed", 0.5),
            scale: num(p, "scale", 3.0),
            intensity: num(p, "intensity", 1.0),
        }),
        "comet" => Box::new(Comet {
            color: color(p, "color", Pixel::new(255, 200, 0, 0)),
            background: color(p, "background", Pixel::BLACK),
            speed: num(p, "speed", 0.4),
            tail: num(p, "tail", 0.2),
            direction: direction(p, "direction", Direction::LeftToRight),
        }),
        "water" => Box::new(Water { speed: num(p, "speed", 0.5), choppiness: num(p, "choppiness", 0.4), intensity: num(p, "intensity", 1.0) }),
        "lava" => Box::new(Lava { speed: num(p, "speed", 0.2), crust: num(p, "crust", 0.55), intensity: num(p, "intensity", 1.0) }),
        "aurora" => Box::new(Aurora { pixels_per_bar, speed: num(p, "speed", 0.15), scale: num(p, "scale", 2.0) }),
        "lightning" => Box::new(Lightning {
            pixels_per_bar,
            color: color(p, "color", Pixel::new(220, 220, 255, 255)),
            strike_chance: num(p, "strike_chance", 0.08),
            decay: num(p, "decay", 8.0),
        }),
        "embers" => Box::new(Embers { pixels_per_bar, density: num(p, "density", 0.15), speed: num(p, "speed", 1.0) }),
        "rain" => Box::new(Rain { pixels_per_bar, density: num(p, "density", 0.15), speed: num(p, "speed", 3.0) }),
        "ripple" => Box::new(Ripple {
            color: color(p, "color", Pixel::new(80, 180, 255, 60)),
            period: num(p, "period", 3.0),
            frequency: num(p, "frequency", 8.0),
            speed: num(p, "speed", 6.0),
        }),
        "wind" => Box::new(Wind {
            color: color(p, "color", Pixel::new(220, 230, 210, 0)),
            speed: num(p, "speed", 0.4),
            width: num(p, "width", 0.3),
            gustiness: num(p, "gustiness", 0.6),
        }),
        "leaves" => Box::new(Leaves {
            density: num(p, "density", 0.12),
            speed: num(p, "speed", 1.0),
            direction: direction(p, "direction", Direction::LeftToRight),
        }),
        "circle" => Box::new(Circle {
            pixels_per_bar,
            color: color(p, "color", Pixel::new(0, 180, 255, 40)),
            speed: num(p, "speed", 0.4),
            width: num(p, "width", 0.15),
            intensity: num(p, "intensity", 1.0),
        }),
        _ => Box::new(Wave {
            color: color(p, "color", Pixel::new(0, 80, 255, 20)),
            speed: num(p, "speed", 0.3),
            width: num(p, "width", 0.15),
            tail: num(p, "tail", 0.35),
            direction: direction(p, "direction", Direction::LeftToRight),
            intensity: num(p, "intensity", 1.0),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_effects::RenderContext;
    use lighting_core::Frame;
    use serde_json::json;

    #[test]
    fn solid_uses_custom_color_from_params() {
        let spec = EffectSpec::new("solid", json!({ "color": { "r": 10, "g": 20, "b": 30, "w": 40 } }));
        let mut effect = build_effect(&spec, 60);
        let mut frame = Frame::black(5);
        let ctx = RenderContext { total_pixels: 5, time_seconds: 0.0, frame_index: 0, seed: 0 };
        effect.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(10, 20, 30, 40));
    }

    #[test]
    fn missing_params_fall_back_to_defaults() {
        let spec = EffectSpec::new("wave", Value::Null);
        let _ = build_effect(&spec, 60);
    }

    #[test]
    fn unknown_effect_falls_back_to_wave() {
        let spec = EffectSpec::new("does-not-exist", Value::Null);
        let _ = build_effect(&spec, 60);
    }
}
