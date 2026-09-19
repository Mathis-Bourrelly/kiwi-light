use lighting_core::Pixel;
use lighting_engine::{Cue, EffectSpec, Preset, Transition};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::engine::{effect_names, Diagnostics, EngineMode, OutputProtocol, SharedEngine, OSC_PORT};

#[derive(Serialize)]
pub struct PatchInfo {
    pub bars: u32,
    pub pixels_per_bar: usize,
    pub total_pixels: usize,
}

#[tauri::command]
pub fn get_patch_info(state: State<SharedEngine>) -> PatchInfo {
    let engine = state.lock().unwrap();
    PatchInfo { bars: engine.patch.bars, pixels_per_bar: engine.patch.pixels_per_bar, total_pixels: engine.rig.total_pixels() }
}

#[tauri::command]
pub fn list_effects() -> Vec<&'static str> {
    effect_names()
}

#[tauri::command]
pub fn preview_effect(state: State<SharedEngine>, name: String, params: Option<Value>) {
    let spec = EffectSpec::new(name, params.unwrap_or(Value::Null));
    state.lock().unwrap().timeline.preview(&spec);
}

#[tauri::command]
pub fn list_cues(state: State<SharedEngine>) -> Vec<String> {
    state.lock().unwrap().timeline.cue_names().into_iter().map(str::to_string).collect()
}

#[tauri::command]
pub fn get_current_cue(state: State<SharedEngine>) -> usize {
    state.lock().unwrap().timeline.current_index()
}

#[tauri::command]
pub fn go_to_cue(state: State<SharedEngine>, index: usize) {
    state.lock().unwrap().timeline.go_to(index);
}

#[tauri::command]
pub fn next_cue(state: State<SharedEngine>) {
    state.lock().unwrap().timeline.advance();
}

#[tauri::command]
pub fn get_cues_detailed(state: State<SharedEngine>) -> Vec<Cue> {
    state.lock().unwrap().timeline.cues().to_vec()
}

fn build_transition(transition_type: &str, duration_seconds: Option<f64>) -> Result<Transition, String> {
    match transition_type {
        "cut" => Ok(Transition::Cut),
        "fade" => Ok(Transition::Fade { duration_seconds: duration_seconds.unwrap_or(0.5) }),
        other => Err(format!("unknown transition type: {other}")),
    }
}

#[tauri::command]
pub fn add_cue(
    state: State<SharedEngine>,
    name: String,
    effect: String,
    params: Option<Value>,
    transition_type: String,
    duration_seconds: Option<f64>,
) -> Result<(), String> {
    let transition = build_transition(&transition_type, duration_seconds)?;
    let cue = Cue::new(name, EffectSpec::new(effect, params.unwrap_or(Value::Null)), transition);
    state.lock().unwrap().add_cue(cue);
    Ok(())
}

#[tauri::command]
pub fn update_cue(
    state: State<SharedEngine>,
    index: usize,
    name: String,
    effect: String,
    params: Option<Value>,
    transition_type: String,
    duration_seconds: Option<f64>,
) -> Result<bool, String> {
    let transition = build_transition(&transition_type, duration_seconds)?;
    let cue = Cue::new(name, EffectSpec::new(effect, params.unwrap_or(Value::Null)), transition);
    Ok(state.lock().unwrap().update_cue(index, cue))
}

#[tauri::command]
pub fn remove_cue(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().remove_cue(index)
}

#[tauri::command]
pub fn duplicate_cue(state: State<SharedEngine>, index: usize) -> bool {
    let mut engine = state.lock().unwrap();
    let Some(original) = engine.timeline.cues().get(index).cloned() else { return false };
    let copy = Cue::new(format!("{} copy", original.name), original.effect, original.transition);
    engine.add_cue(copy);
    true
}

#[tauri::command]
pub fn move_cue(state: State<SharedEngine>, index: usize, direction: i32) -> bool {
    state.lock().unwrap().move_cue(index, direction)
}

#[tauri::command]
pub fn get_presets_detailed(state: State<SharedEngine>) -> Vec<Preset> {
    state.lock().unwrap().presets.clone()
}

#[tauri::command]
pub fn add_preset(state: State<SharedEngine>, name: String, effect: String, params: Option<Value>) {
    let preset = Preset::new(name, EffectSpec::new(effect, params.unwrap_or(Value::Null)));
    state.lock().unwrap().add_preset(preset);
}

#[tauri::command]
pub fn update_preset(state: State<SharedEngine>, index: usize, name: String, effect: String, params: Option<Value>) -> bool {
    let preset = Preset::new(name, EffectSpec::new(effect, params.unwrap_or(Value::Null)));
    state.lock().unwrap().update_preset(index, preset)
}

#[tauri::command]
pub fn remove_preset(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().remove_preset(index)
}

#[tauri::command]
pub fn duplicate_preset(state: State<SharedEngine>, index: usize) -> bool {
    let mut engine = state.lock().unwrap();
    let Some(original) = engine.presets.get(index).cloned() else { return false };
    let copy = Preset::new(format!("{} copy", original.name), original.effect);
    engine.add_preset(copy);
    true
}

#[tauri::command]
pub fn get_frame(state: State<SharedEngine>) -> Vec<Pixel> {
    let mut engine = state.lock().unwrap();
    engine.render_display_frame().iter().cloned().collect()
}

#[tauri::command]
pub fn get_mode(state: State<SharedEngine>) -> EngineMode {
    state.lock().unwrap().mode
}

#[tauri::command]
pub fn run_preflight(state: State<SharedEngine>) -> Vec<String> {
    state.lock().unwrap().run_preflight()
}

#[tauri::command]
pub fn arm(state: State<SharedEngine>, ip: String, protocol: String) -> Result<(), Vec<String>> {
    let parsed = ip.parse().map_err(|_| vec![format!("invalid IPv4 address: {ip}")])?;
    let protocol = match protocol.as_str() {
        "artnet" => OutputProtocol::ArtNet,
        "sacn" => OutputProtocol::Sacn,
        other => return Err(vec![format!("unknown output protocol: {other}")]),
    };
    state.lock().unwrap().arm(parsed, protocol)
}

#[tauri::command]
pub fn go_live(state: State<SharedEngine>) -> Result<(), String> {
    state.lock().unwrap().go_live()
}

#[tauri::command]
pub fn disarm(state: State<SharedEngine>) {
    state.lock().unwrap().disarm();
}

#[tauri::command]
pub fn set_blackout(state: State<SharedEngine>, active: bool) {
    state.lock().unwrap().blackout = active;
}

#[tauri::command]
pub fn get_master(state: State<SharedEngine>) -> f32 {
    state.lock().unwrap().master
}

#[tauri::command]
pub fn get_osc_port() -> u16 {
    OSC_PORT
}

#[tauri::command]
pub fn set_master(state: State<SharedEngine>, value: f32) {
    state.lock().unwrap().set_master(value);
}

#[tauri::command]
pub fn get_diagnostics(state: State<SharedEngine>) -> Diagnostics {
    state.lock().unwrap().diagnostics.clone()
}

#[derive(Serialize)]
pub struct BarLayout {
    pub x: f32,
    pub z: f32,
    pub rotation: f32,
}

#[tauri::command]
pub fn get_bar_layout(state: State<SharedEngine>) -> Vec<BarLayout> {
    state.lock().unwrap().rig.bars.iter().map(|bar| BarLayout { x: bar.x, z: bar.z, rotation: bar.rotation }).collect()
}

#[tauri::command]
pub fn set_bar_position(state: State<SharedEngine>, index: usize, x: f32, z: f32, rotation: f32) -> bool {
    state.lock().unwrap().set_bar_transform(index, x, z, rotation)
}

#[tauri::command]
pub fn reset_bar_layout(state: State<SharedEngine>) -> Vec<BarLayout> {
    let mut engine = state.lock().unwrap();
    engine.reset_bar_layout();
    engine.rig.bars.iter().map(|bar| BarLayout { x: bar.x, z: bar.z, rotation: bar.rotation }).collect()
}
