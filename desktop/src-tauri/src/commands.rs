use lighting_core::Pixel;
use lighting_engine::{
    render_thumbnail, resolve, Cue, EffectSpec, Preset, SceneBinding, Sequence, Transition, THUMBNAIL_COLUMNS,
    THUMBNAIL_ROWS,
};
use serde::Serialize;
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use tauri::State;

use crate::engine::{
    effect_names, Diagnostics, EngineMode, ImportReport, OutputProtocol, PixelTest, SharedEngine, OSC_PORT,
};

#[derive(Serialize)]
pub struct PatchInfo {
    pub bars: u32,
    pub pixels_per_bar: usize,
    pub total_pixels: usize,
    pub first_universe: u32,
    pub universe_count: usize,
}

#[tauri::command]
pub fn get_patch_info(state: State<SharedEngine>) -> PatchInfo {
    let engine = state.lock().unwrap();
    PatchInfo {
        bars: engine.patch.bars,
        pixels_per_bar: engine.patch.pixels_per_bar,
        total_pixels: engine.rig.total_pixels(),
        first_universe: engine.patch.first_universe,
        universe_count: engine.patch.universe_count(),
    }
}

/// Returns the bar layout like add_bar/remove_bar, since the views resize
/// along with the frame.
#[tauri::command]
pub fn set_pixels_per_bar(state: State<SharedEngine>, pixels: usize) -> Result<Vec<BarLayout>, String> {
    let mut engine = state.lock().unwrap();
    engine.set_pixels_per_bar(pixels)?;
    Ok(engine.rig.bars.iter().map(bar_layout).collect())
}

#[tauri::command]
pub fn set_first_universe(state: State<SharedEngine>, universe: u32) -> Result<(), String> {
    state.lock().unwrap().set_first_universe(universe)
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
    let mut cue = Cue::new(name, EffectSpec::new(effect, params.unwrap_or(Value::Null)), transition);
    let mut engine = state.lock().unwrap();
    // The form edits the look, name and transition; what the cue links to,
    // its key and its scene stay as they were.
    if let Some(old) = engine.timeline.cues().get(index) {
        cue.look = old.look.clone();
        cue.sequence = old.sequence.clone();
        cue.key = old.key.clone();
        cue.scene = old.scene.clone();
    }
    Ok(engine.update_cue(index, cue))
}

#[tauri::command]
pub fn remove_cue(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().remove_cue(index)
}

#[tauri::command]
pub fn duplicate_cue(state: State<SharedEngine>, index: usize) -> bool {
    let mut engine = state.lock().unwrap();
    let Some(original) = engine.timeline.cues().get(index).cloned() else { return false };
    // It plays the same thing; the key and the OBS scene stay with the original.
    let mut copy = Cue::new(format!("{} copy", original.name), original.effect, original.transition);
    copy.look = original.look;
    copy.sequence = original.sequence;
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
    let mut engine = state.lock().unwrap();
    // A look saved on the workbench is the user's own: keep it for every show.
    engine.keep_preset(preset.clone());
    engine.add_preset(preset);
}

#[tauri::command]
pub fn update_preset(state: State<SharedEngine>, index: usize, name: String, effect: String, params: Option<Value>) -> bool {
    let preset = Preset::new(name, EffectSpec::new(effect, params.unwrap_or(Value::Null)));
    let mut engine = state.lock().unwrap();
    let updated = engine.update_preset(index, preset.clone());
    if updated {
        engine.keep_preset(preset);
    }
    updated
}

/// Saves a look of the library — its compiled effect and the nodes it was
/// built with — under its id, or as a new look when the id is unknown or
/// empty. Returns its id. Cues and sequences linked to it follow.
#[tauri::command]
pub fn save_look(state: State<SharedEngine>, id: String, name: String, effect: EffectSpec, graph: Option<Value>) -> String {
    let mut engine = state.lock().unwrap();
    match engine.presets.iter().position(|p| !id.is_empty() && p.id == id) {
        Some(index) => {
            let preset = Preset { id: id.clone(), name, effect, graph };
            engine.update_preset(index, preset);
            id
        }
        None => {
            let mut preset = Preset::new(name, effect);
            if !id.is_empty() {
                preset.id = id;
            }
            preset.graph = graph;
            let id = preset.id.clone();
            engine.add_preset(preset);
            id
        }
    }
}

#[tauri::command]
pub fn remove_look(state: State<SharedEngine>, id: String) -> bool {
    let mut engine = state.lock().unwrap();
    let Some(index) = engine.presets.iter().position(|p| p.id == id) else { return false };
    engine.remove_preset(index)
}

/// A copy of a look, unlinked from it: its own id, its own nodes.
#[tauri::command]
pub fn duplicate_look(state: State<SharedEngine>, id: String) -> Option<String> {
    let mut engine = state.lock().unwrap();
    let original = engine.presets.iter().find(|p| p.id == id).cloned()?;
    let mut copy = Preset::new(format!("{} copy", original.name), original.effect);
    copy.graph = original.graph;
    let id = copy.id.clone();
    engine.add_preset(copy);
    Some(id)
}

#[tauri::command]
pub fn get_my_presets(state: State<SharedEngine>) -> Vec<Preset> {
    state.lock().unwrap().my_presets.clone()
}

#[tauri::command]
pub fn keep_show_preset(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().keep_show_preset(index)
}

#[tauri::command]
pub fn add_my_preset_to_show(state: State<SharedEngine>, index: usize) -> Option<String> {
    state.lock().unwrap().add_my_preset_to_show(index)
}

#[tauri::command]
pub fn remove_my_preset(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().remove_my_preset(index)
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

/// Read back alongside `get_master` and `get_current_cue` by the UI's poll, so
/// a blackout triggered over OSC shows on the button instead of leaving the
/// operator looking at a control that disagrees with the rig.
#[tauri::command]
pub fn get_blackout(state: State<SharedEngine>) -> bool {
    state.lock().unwrap().blackout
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
    pub y: f32,
    pub z: f32,
    pub rotation: f32,
    pub reversed: bool,
}

fn bar_layout(bar: &lighting_core::Bar) -> BarLayout {
    BarLayout { x: bar.x, y: bar.y, z: bar.z, rotation: bar.rotation, reversed: bar.reversed }
}

#[tauri::command]
pub fn get_bar_layout(state: State<SharedEngine>) -> Vec<BarLayout> {
    state.lock().unwrap().rig.bars.iter().map(bar_layout).collect()
}

#[tauri::command]
pub fn set_bar_position(state: State<SharedEngine>, index: usize, x: f32, y: f32, z: f32, rotation: f32) -> bool {
    state.lock().unwrap().set_bar_transform(index, x, y, z, rotation)
}

#[tauri::command]
pub fn reset_bar_layout(state: State<SharedEngine>) -> Vec<BarLayout> {
    let mut engine = state.lock().unwrap();
    engine.reset_bar_layout();
    engine.rig.bars.iter().map(bar_layout).collect()
}

#[tauri::command]
pub fn get_calibration(state: State<SharedEngine>) -> lighting_core::Calibration {
    state.lock().unwrap().patch.calibration
}

/// Returns what was stored, which may have been clamped into range.
#[tauri::command]
pub fn set_calibration(
    state: State<SharedEngine>,
    calibration: lighting_core::Calibration,
) -> lighting_core::Calibration {
    state.lock().unwrap().set_calibration(calibration)
}

#[tauri::command]
pub fn set_bar_reversed(state: State<SharedEngine>, index: usize, reversed: bool) -> Vec<BarLayout> {
    let mut engine = state.lock().unwrap();
    engine.set_bar_reversed(index, reversed);
    engine.rig.bars.iter().map(bar_layout).collect()
}

fn test_color(name: &str) -> Result<Pixel, String> {
    match name {
        "white" => Ok(Pixel::new(255, 255, 255, 255)),
        "red" => Ok(Pixel::new(255, 0, 0, 0)),
        "green" => Ok(Pixel::new(0, 255, 0, 0)),
        "blue" => Ok(Pixel::new(0, 0, 255, 0)),
        "w" => Ok(Pixel::new(0, 0, 0, 255)),
        other => Err(format!("unknown test color: {other}")),
    }
}

/// `pixel` counts from the bar's base; leave it out to light the whole bar.
#[tauri::command]
pub fn set_pixel_test(state: State<SharedEngine>, bar: usize, pixel: Option<usize>, color: String) -> Result<(), String> {
    let color = test_color(&color)?;
    state.lock().unwrap().set_pixel_test(Some(PixelTest { bar, pixel, color }))
}

#[tauri::command]
pub fn clear_pixel_test(state: State<SharedEngine>) {
    let _ = state.lock().unwrap().set_pixel_test(None);
}

#[tauri::command]
pub fn add_bar(state: State<SharedEngine>) -> Vec<BarLayout> {
    let mut engine = state.lock().unwrap();
    engine.add_bar();
    engine.rig.bars.iter().map(bar_layout).collect()
}

#[tauri::command]
pub fn remove_bar(state: State<SharedEngine>, index: usize) -> Vec<BarLayout> {
    let mut engine = state.lock().unwrap();
    engine.remove_bar(index);
    engine.rig.bars.iter().map(bar_layout).collect()
}

/// What the sequence player is doing right now, for the progress bar and for
/// the panel to follow a sequence somebody else started — over OSC, say.
#[derive(Serialize)]
pub struct SequenceStatus {
    /// `None` when nothing is playing and the rig is back on the cue stack.
    pub name: Option<String>,
    pub step: Option<usize>,
    pub steps: Option<usize>,
    pub elapsed_seconds: Option<f64>,
    /// How long the current step lasts, or `None` for one that waits on a GO.
    pub hold_seconds: Option<f64>,
    pub waiting_for_go: bool,
}

#[tauri::command]
pub fn get_sequences(state: State<SharedEngine>) -> Vec<Sequence> {
    state.lock().unwrap().sequences.clone()
}

#[tauri::command]
pub fn add_sequence(state: State<SharedEngine>, sequence: Sequence) {
    state.lock().unwrap().add_sequence(sequence);
}

#[tauri::command]
pub fn update_sequence(state: State<SharedEngine>, index: usize, sequence: Sequence) -> bool {
    state.lock().unwrap().update_sequence(index, sequence)
}

#[tauri::command]
pub fn remove_sequence(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().remove_sequence(index)
}

#[tauri::command]
pub fn duplicate_sequence(state: State<SharedEngine>, index: usize) -> bool {
    let mut engine = state.lock().unwrap();
    let Some(original) = engine.sequences.get(index).cloned() else { return false };
    let mut copy = original;
    copy.name = format!("{} copy", copy.name);
    engine.add_sequence(copy);
    true
}

#[tauri::command]
pub fn play_sequence(state: State<SharedEngine>, index: usize) -> bool {
    state.lock().unwrap().play_sequence(index)
}

#[tauri::command]
pub fn stop_sequence(state: State<SharedEngine>) {
    state.lock().unwrap().timeline.stop_sequence();
}

#[tauri::command]
pub fn get_sequence_status(state: State<SharedEngine>) -> SequenceStatus {
    let engine = state.lock().unwrap();
    let progress = engine.timeline.running_step_progress();
    SequenceStatus {
        name: engine.timeline.running_sequence_name().map(str::to_string),
        step: engine.timeline.running_step(),
        steps: engine.timeline.running_step_count(),
        elapsed_seconds: progress.map(|(elapsed, _)| elapsed),
        hold_seconds: progress.and_then(|(_, hold)| hold),
        waiting_for_go: engine.timeline.waiting_for_go(),
    }
}

#[tauri::command]
pub fn get_scene_bindings(state: State<SharedEngine>) -> Vec<SceneBinding> {
    state.lock().unwrap().bindings.clone()
}

#[tauri::command]
pub fn set_scene_bindings(state: State<SharedEngine>, bindings: Vec<SceneBinding>) {
    state.lock().unwrap().set_bindings(bindings);
}

/// One loop of an effect, small enough to sit on a button.
#[derive(Serialize)]
pub struct ThumbnailStrip {
    pub columns: usize,
    pub rows: usize,
    pub frames: usize,
    pub fps: f64,
    /// One base64 string per requested effect: `frames` × `columns` × `rows`
    /// RGB triplets, pixel-major within a frame, in grid order.
    pub data: Vec<String>,
}

/// How long a thumbnail loop lasts and how finely it is sampled. Slow enough
/// that a sweep reads as a sweep, short enough that a wall of them stays small.
const THUMBNAIL_FRAMES: usize = 24;
const THUMBNAIL_SECONDS: f64 = 2.4;
/// Fixed, so a thumbnail looks the same every time the panel opens — the rig's
/// own seed is free to differ.
const THUMBNAIL_SEED: u64 = 0x11C0;

const BASE64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let packed = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for shift in [18, 12, 6, 0] {
            out.push(BASE64_ALPHABET[(packed >> shift & 0x3F) as usize] as char);
        }
    }
    // Pad out the bytes the last chunk didn't really carry.
    let padding = (3 - bytes.len() % 3) % 3;
    out.truncate(out.len() - padding);
    out.push_str(&"=".repeat(padding));
    out
}

/// Renders every requested effect offscreen, for the moving previews on the
/// effect and preset buttons. Batched because the library asks for the whole
/// wall at once, and done in one pass off the live timeline so browsing the
/// panel never touches what the rig is playing.
#[tauri::command]
pub fn render_effect_thumbnails(state: State<SharedEngine>, specs: Vec<EffectSpec>) -> ThumbnailStrip {
    // A link shows the look it points at.
    let looks = state.lock().unwrap().looks();
    thumbnails(&looks, specs)
}

fn thumbnails(looks: &std::collections::HashMap<String, EffectSpec>, specs: Vec<EffectSpec>) -> ThumbnailStrip {
    let data = specs
        .iter()
        .map(|spec| {
            let spec = resolve(spec, looks);
            let frames =
                render_thumbnail(&spec, THUMBNAIL_COLUMNS, THUMBNAIL_ROWS, THUMBNAIL_FRAMES, THUMBNAIL_SECONDS, THUMBNAIL_SEED);
            let mut bytes = Vec::with_capacity(frames.len() * THUMBNAIL_COLUMNS * THUMBNAIL_ROWS * 3);
            for frame in &frames {
                for pixel in frame.iter() {
                    // The white channel has no place of its own on screen, so
                    // it lifts the three colors the way it does on a real RGBW
                    // fixture — same rule as the 2D and 3D views.
                    bytes.push(pixel.r.saturating_add(pixel.w));
                    bytes.push(pixel.g.saturating_add(pixel.w));
                    bytes.push(pixel.b.saturating_add(pixel.w));
                }
            }
            base64(&bytes)
        })
        .collect();

    ThumbnailStrip {
        columns: THUMBNAIL_COLUMNS,
        rows: THUMBNAIL_ROWS,
        frames: THUMBNAIL_FRAMES,
        fps: THUMBNAIL_FRAMES as f64 / THUMBNAIL_SECONDS,
        data,
    }
}

/// What is in a file, read without importing any of it.
///
/// An operator handed a file by someone else should be able to see what they
/// are about to add to their show before it lands in it.
#[derive(Serialize)]
pub struct BundleSummary {
    pub name: String,
    pub cues: Vec<String>,
    pub presets: Vec<String>,
    pub sequences: Vec<String>,
}

#[tauri::command]
pub fn inspect_bundle_file(state: State<SharedEngine>, path: String) -> Result<BundleSummary, String> {
    let engine = state.lock().unwrap();
    let bundle = engine.read_bundle_file(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(BundleSummary {
        name: bundle.name,
        cues: bundle.cues.iter().map(|c| c.name.clone()).collect(),
        presets: bundle.presets.iter().map(|p| p.name.clone()).collect(),
        sequences: bundle.sequences.iter().map(|s| s.name.clone()).collect(),
    })
}

#[tauri::command]
pub fn export_bundle_file(
    state: State<SharedEngine>,
    path: String,
    name: String,
    cues: Vec<usize>,
    presets: Vec<usize>,
    sequences: Vec<usize>,
) -> Result<(), String> {
    let engine = state.lock().unwrap();
    let bundle = engine.bundle_of(name, &cues, &presets, &sequences);
    engine.export_bundle(std::path::Path::new(&path), &bundle).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_bundle_file(state: State<SharedEngine>, path: String) -> Result<ImportReport, String> {
    let mut engine = state.lock().unwrap();
    let bundle = engine.read_bundle_file(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(engine.import_bundle(bundle))
}

#[tauri::command]
pub fn export_show_file(state: State<SharedEngine>, path: String, name: String) -> Result<(), String> {
    let engine = state.lock().unwrap();
    engine.export_show_to(std::path::Path::new(&path), &name).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_show_file(state: State<SharedEngine>, path: String) -> Result<(), String> {
    let mut engine = state.lock().unwrap();
    engine.open_show(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_version_info() -> crate::version::VersionInfo {
    crate::version::version_info()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_encoding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0u8, 255, 128]), "AP+A");
    }

    #[test]
    fn a_thumbnail_carries_one_rgb_triplet_per_pixel_per_frame() {
        let strip = thumbnails(&Default::default(), vec![EffectSpec::new("solid", Value::Null)]);
        let bytes = strip.data[0].trim_end_matches('=').len() * 3 / 4;
        assert_eq!(bytes, strip.frames * strip.columns * strip.rows * 3);
    }

    #[test]
    fn the_white_channel_lifts_the_color_channels() {
        let white = json!({ "color": { "r": 0, "g": 0, "b": 0, "w": 200 }, "intensity": 1.0 });
        let strip = thumbnails(&Default::default(), vec![EffectSpec::new("solid", white)]);
        assert!(strip.data[0].starts_with(&base64(&[200, 200, 200])[..4]));
    }

    #[test]
    fn exporting_a_selection_and_importing_it_back_adds_numbered_copies() {
        use crate::engine::EngineState;
        use std::sync::{Arc, Mutex};

        let dir = tempfile::tempdir().unwrap();
        let show = dir.path().join("show.lighting");
        let file = dir.path().join("looks.kiwilooks");

        let engine: SharedEngine = Arc::new(Mutex::new(EngineState::for_tests(show)));
        // A new show already comes with the built-in presets, so the one this
        // test is about goes on the end.
        let mine = {
            let mut state = engine.lock().unwrap();
            state.add_preset(Preset::new("Warm", EffectSpec::new("solid", Value::Null)));
            state.presets.len() - 1
        };

        {
            let state = engine.lock().unwrap();
            let bundle = state.bundle_of("Selection", &[0], &[mine], &[]);
            assert_eq!(bundle.cues.len(), 1);
            assert_eq!(bundle.presets.len(), 1);
            state.export_bundle(&file, &bundle).unwrap();
        }

        let (before_cues, before_presets) = {
            let state = engine.lock().unwrap();
            (state.timeline.cue_names().len(), state.presets.len())
        };

        let report = {
            let mut state = engine.lock().unwrap();
            let bundle = state.read_bundle_file(&file).unwrap();
            state.import_bundle(bundle)
        };

        assert_eq!(report.cues, 1);
        assert_eq!(report.presets, 1);
        assert_eq!(report.renamed.len(), 2, "both names were taken already: {:?}", report.renamed);

        let state = engine.lock().unwrap();
        assert_eq!(state.timeline.cue_names().len(), before_cues + 1);
        assert_eq!(state.presets.len(), before_presets + 1);
        assert!(state.presets.iter().any(|p| p.name == "Warm (2)"));
    }

    #[test]
    fn opening_a_show_file_replaces_what_is_on_the_console() {
        use crate::engine::EngineState;

        let dir = tempfile::tempdir().unwrap();
        let mine = EngineState::for_tests(dir.path().join("mine.lighting"));
        let other_path = dir.path().join("other.lighting");

        {
            let mut other = EngineState::for_tests(dir.path().join("other-working.lighting"));
            other.add_preset(Preset::new("From the venue", EffectSpec::new("solid", Value::Null)));
            other.export_show_to(&other_path, "Venue").unwrap();
        }

        let mut mine = mine;
        assert!(!mine.presets.iter().any(|p| p.name == "From the venue"));
        let before = mine.presets.len();

        mine.open_show(&other_path).unwrap();

        // The venue's show had one preset more than the built-ins; opening it
        // replaced the list rather than merging into it.
        assert_eq!(mine.presets.len(), before + 1);
        assert_eq!(mine.presets.last().unwrap().name, "From the venue");
    }

    #[test]
    fn every_listed_effect_renders_a_thumbnail() {
        let specs = effect_names().iter().map(|name| EffectSpec::new(*name, Value::Null)).collect();
        let strip = thumbnails(&Default::default(), specs);
        assert_eq!(strip.data.len(), effect_names().len());
        assert!(strip.data.iter().all(|d| !d.is_empty()));
    }
}
