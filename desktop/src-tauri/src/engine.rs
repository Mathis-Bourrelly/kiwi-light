use std::io;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lighting_core::{Calibration, ColorOrder, Frame, Patch, Pixel, PixelDirection, PixelFormat, Rig};
use lighting_engine::{
    default_presets, load_show, new_id, read_bundle, save_show, settle_spec, tournament_cues, unique_name,
    write_bundle, Bundle, Cue, Preset, SceneBinding, Sequence, Show, ShowError, Timeline, Transition,
};
use lighting_osc::{decode_message, OscArg, OscMessage};
use lighting_output::{frame_to_universes, preflight, ArtNetOutput, OutputBackend, SacnOutput};
use serde::Serialize;

const SEED: u64 = 42;
const OUTPUT_HZ: u64 = 40;
/// How often a running sequence is checked for its next step. Fine enough that
/// a step boundary lands within a frame of its time, and cheap: a tick that has
/// nothing to do is a lock and a comparison.
const SHOW_CLOCK_HZ: u64 = 40;

/// Fixed listening port for external control (docs section 32: Stream Deck,
/// TouchOSC, third-party consoles). Supported addresses:
///   /cue/go   i   -> jump to cue index
///   /cue/next     -> advance to the next cue, or step a waiting sequence on
///   /scene    s   -> play the sequence bound to scene `s`, else the sequence
///                    or cue of that name (case-insensitive)
///   /scene/<name> -> same, for OBS plugins that embed the name in the address
///                    itself (e.g. "OSC for OBS": set its prefix to "/scene/"
///                    and its target port to OSC_PORT); underscores -> spaces
///   /sequence s   -> play the sequence named `s`
///   /sequence/stop-> stop the running sequence, leaving its look up
///   /blackout i|f -> toggle blackout (0 = off, anything else = on)
///   /master   f|i -> set master intensity, in [0.0, 1.0]
pub const OSC_PORT: u16 = 9000;

/// Bounds for the patch settings the UI can change. A 2 m bar at 144 px/m is
/// 288 pixels, so 1000 leaves room; 32767 is the highest universe Art-Net's
/// 15-bit port address and sACN can both carry.
const MAX_PIXELS_PER_BAR: usize = 1000;
const MAX_UNIVERSE: u32 = 32767;

// In development: outside src-tauri/ and desktop/ on purpose, since both are
// watched by `tauri dev` and `vite` — saving inside them would trigger a full
// app rebuild on every cue change or bar drag.
//
// In a packaged build that repo path is meaningless: it's baked in at compile
// time and names a directory on whatever machine did the build, which won't
// exist on the machine running the app. So a release keeps the show alongside
// the app's own data instead.
fn show_path() -> PathBuf {
    if cfg!(debug_assertions) {
        return PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../show.lighting"));
    }

    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    let directory = base.join("com.kiwilight.app");
    // Best effort: if this fails, saving reports the error through the usual
    // path rather than taking the app down at startup.
    let _ = std::fs::create_dir_all(&directory);
    directory.join("show.lighting")
}

pub fn default_patch() -> Patch {
    Patch {
        bars: 10,
        pixels_per_bar: 60,
        pixel_format: PixelFormat::Rgbw,
        color_order: ColorOrder::Rgbw,
        pixel_direction: PixelDirection::Forward,
        first_universe: 1,
        calibration: Default::default(),
    }
}

/// The effects the picker offers. Defined once, next to the builder that has
/// to handle each of them (`lighting_engine::EFFECT_NAMES`), so a new effect
/// cannot be added to one and forgotten in the other.
pub fn effect_names() -> Vec<&'static str> {
    lighting_engine::EFFECT_NAMES.to_vec()
}

/// Which output protocol carries the frame to the network (docs section 30, 31, 73).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputProtocol {
    ArtNet,
    Sacn,
}

/// Production states (docs section 24): the AI/UI can never jump straight to
/// LIVE — SIMULATION -> ARMED requires a passing preflight, ARMED -> LIVE
/// requires an explicit user action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineMode {
    Simulation,
    Armed,
    Live,
}

/// Health signals for the monitoring dashboard and watchdog (docs section 27, 46).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Diagnostics {
    pub output_fps: f32,
    pub frame_time_ms: f32,
    pub output_errors: u64,
    pub last_error: Option<String>,
    /// Whether the OSC port is actually open. It matters far more now that
    /// shows are fired from outside: without it, a port taken by another
    /// program looks exactly like OBS not sending anything.
    pub osc_listening: bool,
    /// Why the port could not be opened, if it could not.
    pub osc_error: Option<String>,
    /// The last address that arrived, and whether anything answered it — the
    /// quickest way to tell "OBS is not sending" from "the name does not match".
    pub osc_last_message: Option<String>,
    pub osc_messages: u64,
}

pub struct EngineState {
    pub patch: Patch,
    pub rig: Rig,
    pub timeline: Timeline,
    pub mode: EngineMode,
    pub blackout: bool,
    /// Master intensity, applied after effect composition and before output
    /// (docs section 53), in [0.0, 1.0].
    pub master: f32,
    pub diagnostics: Diagnostics,
    pub presets: Vec<Preset>,
    pub sequences: Vec<Sequence>,
    /// Where this engine saves. Held rather than recomputed on every write, so
    /// a test can point an engine at a scratch file instead of the real show.
    show_path: PathBuf,
    /// Which OBS scene starts which sequence. Empty is the normal case: a
    /// scene finds a sequence of the same name without any binding.
    pub bindings: Vec<SceneBinding>,
    /// While set, the frame is this single test pattern instead of the show.
    /// Never saved: it is a bench tool, and a show reopened later must play.
    pub pixel_test: Option<PixelTest>,
    /// "My presets": the looks the user keeps across every show. Saved in a
    /// file of their own next to the show, so opening another show keeps them.
    pub my_presets: Vec<Preset>,
    my_presets_path: PathBuf,
    output: Option<Box<dyn OutputBackend + Send>>,
}

/// Where My presets are kept: beside the show file, never inside it.
fn my_presets_path(show_path: &std::path::Path) -> PathBuf {
    show_path.with_file_name("my_presets.json")
}

/// The same look: same name, same effect, same settings.
fn same_preset(a: &Preset, b: &Preset) -> bool {
    a.name == b.name && serde_json::to_value(&a.effect).ok() == serde_json::to_value(&b.effect).ok()
}

/// Reads My presets. The first time there is no file yet, so it starts with
/// the presets the user made in the current show: every one that is not a
/// built-in preset left as it came.
fn load_my_presets(path: &std::path::Path, show_presets: &[Preset]) -> Vec<Preset> {
    if let Ok(text) = std::fs::read_to_string(path) {
        let mut kept: Vec<Preset> = serde_json::from_str(&text).unwrap_or_default();
        // Kept before looks had ids or time was counted in seconds: brought
        // up to date and written back once.
        let mut changed = false;
        for preset in &mut kept {
            changed |= preset.ensure_id();
            let before = serde_json::to_value(&preset.effect).ok();
            settle_spec(&mut preset.effect);
            changed |= serde_json::to_value(&preset.effect).ok() != before;
        }
        if changed {
            if let Ok(text) = serde_json::to_string_pretty(&kept) {
                let _ = std::fs::write(path, text);
            }
        }
        return kept;
    }
    let built_in = default_presets();
    let mine: Vec<Preset> = show_presets
        .iter()
        .filter(|preset| !built_in.iter().any(|original| same_preset(original, preset)))
        .cloned()
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&mine) {
        let _ = std::fs::write(path, text);
    }
    mine
}

/// Turns "when OBS shows this scene, play that sequence" into cues: a cue that
/// already plays the sequence answers the scene, or a new cue does. True when
/// there was anything to turn.
fn absorb_bindings(cues: &mut Vec<Cue>, bindings: &mut Vec<SceneBinding>) -> bool {
    if bindings.is_empty() {
        return false;
    }
    for binding in bindings.drain(..) {
        let scene = binding.scene.trim();
        if cues.iter().any(|cue| cue.scene.as_deref().is_some_and(|s| s.trim().eq_ignore_ascii_case(scene))) {
            continue;
        }
        let plays = |cue: &Cue| cue.sequence.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&binding.sequence));
        match cues.iter_mut().find(|cue| plays(cue) && cue.scene.is_none()) {
            Some(cue) => cue.scene = Some(scene.to_string()),
            None => {
                let taken: Vec<String> = cues.iter().map(|c| c.name.clone()).collect();
                let dark = lighting_engine::EffectSpec::new("solid", serde_json::json!({ "intensity": 0.0 }));
                let mut cue = Cue::new(unique_name(&taken, scene), dark, Transition::Cut);
                cue.scene = Some(scene.to_string());
                cue.sequence = Some(binding.sequence.clone());
                cues.push(cue);
            }
        }
    }
    true
}

/// Lights one LED of one bar, or the whole bar, to check how the rig is
/// patched and cabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelTest {
    pub bar: usize,
    /// Counted from the bar's base; `None` lights the whole bar.
    pub pixel: Option<usize>,
    pub color: Pixel,
}

/// What an import actually did. Counts rather than a bare "ok" because
/// importing a file that turned out to hold nothing looks exactly like a
/// successful import otherwise.
#[derive(Debug, Default, Clone, Serialize)]
pub struct ImportReport {
    pub cues: usize,
    pub presets: usize,
    pub sequences: usize,
    /// Names that collided and were numbered, as "old -> new".
    pub renamed: Vec<String>,
}

impl EngineState {
    pub fn new() -> Self {
        Self::from_path(show_path())
    }

    /// An engine pointed at a scratch show file, for tests in other modules.
    #[cfg(test)]
    pub fn for_tests(path: PathBuf) -> Self {
        Self::from_path(path)
    }

    fn from_path(path: PathBuf) -> Self {
        let show = match load_show(&path) {
            Ok(loaded) => loaded,
            Err(_) => {
                let patch = default_patch();
                let rig = Rig::uniform(patch.bars, patch.pixels_per_bar);
                let fresh = Show {
                    patch,
                    rig,
                    cues: tournament_cues(),
                    presets: default_presets(),
                    sequences: Vec::new(),
                    bindings: Vec::new(),
                };
                let _ = save_show(&path, "Tournament Arena", &fresh);
                fresh
            }
        };

        let my_presets_path = my_presets_path(&path);
        let my_presets = load_my_presets(&my_presets_path, &show.presets);
        let mut show = show;
        absorb_bindings(&mut show.cues, &mut show.bindings);
        let timeline = Timeline::new(show.cues, show.rig.logical_grid(), SEED);
        let mut engine = Self {
            patch: show.patch,
            rig: show.rig,
            timeline,
            mode: EngineMode::Simulation,
            blackout: false,
            master: 1.0,
            diagnostics: Diagnostics::default(),
            presets: show.presets,
            sequences: show.sequences,
            show_path: path,
            bindings: show.bindings,
            pixel_test: None,
            my_presets,
            my_presets_path,
            output: None,
        };
        engine.sync_library();
        // Writes back what loading brought up to date: ids for looks,
        // seconds for beats, scene bindings as cues.
        engine.persist_show();
        engine
    }

    /// Hands the timeline every look a cue or sequence may link to, and the
    /// sequences cues play. After anything in the library changes.
    fn sync_library(&mut self) {
        self.timeline.set_library(self.looks(), self.sequences.clone());
    }

    /// Every look a link may point at, by id.
    pub fn looks(&self) -> std::collections::HashMap<String, lighting_engine::EffectSpec> {
        self.presets.iter().chain(&self.my_presets).map(|p| (p.id.clone(), p.effect.clone())).collect()
    }

    fn persist_my_presets(&self) {
        if let Ok(text) = serde_json::to_string_pretty(&self.my_presets) {
            let _ = std::fs::write(&self.my_presets_path, text);
        }
    }

    /// Keeps a copy of a preset in My presets. One of the same name there is
    /// replaced, so saving again after an edit updates the kept copy instead
    /// of piling up "Fire (2)", "Fire (3)".
    pub fn keep_preset(&mut self, preset: Preset) {
        let mut preset = preset;
        match self.my_presets.iter_mut().find(|kept| kept.name == preset.name) {
            Some(kept) => {
                if preset.id.is_empty() {
                    preset.id = kept.id.clone();
                }
                *kept = preset
            }
            None => {
                preset.ensure_id();
                self.my_presets.push(preset)
            }
        }
        self.persist_my_presets();
        self.sync_library();
    }

    /// Keeps one of the show's presets in My presets.
    pub fn keep_show_preset(&mut self, index: usize) -> bool {
        let Some(preset) = self.presets.get(index).cloned() else { return false };
        self.keep_preset(preset);
        true
    }

    /// Puts one of My presets into the show, so cues can use it. Returns the
    /// name it has in the show: numbered if the show already has another
    /// preset of that name, unchanged if the show already holds this very look.
    pub fn add_my_preset_to_show(&mut self, index: usize) -> Option<String> {
        let mut preset = self.my_presets.get(index).cloned()?;
        if self.presets.iter().any(|existing| same_preset(existing, &preset)) {
            return Some(preset.name);
        }
        let taken: Vec<String> = self.presets.iter().map(|p| p.name.clone()).collect();
        preset.name = unique_name(&taken, &preset.name);
        let name = preset.name.clone();
        self.add_preset(preset);
        Some(name)
    }

    /// Forgets one of My presets. Shows that already hold a copy keep it.
    pub fn remove_my_preset(&mut self, index: usize) -> bool {
        if index >= self.my_presets.len() {
            return false;
        }
        self.my_presets.remove(index);
        self.persist_my_presets();
        self.sync_library();
        true
    }

    fn persist_show(&self) {
        let show = Show {
            patch: self.patch.clone(),
            rig: self.rig.clone(),
            cues: self.timeline.cues().to_vec(),
            presets: self.presets.clone(),
            sequences: self.sequences.clone(),
            bindings: self.bindings.clone(),
        };
        let _ = save_show(&self.show_path, "Tournament Arena", &show);
    }

    pub fn set_bar_transform(&mut self, index: usize, x: f32, y: f32, z: f32, rotation: f32) -> bool {
        let moved = self.rig.set_bar_transform(index, x, y, z, rotation);
        if moved {
            self.sync_layout();
        }
        moved
    }

    pub fn reset_bar_layout(&mut self) {
        self.rig.reset_layout();
        self.sync_layout();
    }

    pub fn add_bar(&mut self) {
        self.rig.add_bar(self.patch.pixels_per_bar);
        self.sync_patch_to_rig();
    }

    pub fn remove_bar(&mut self, index: usize) -> bool {
        let removed = self.rig.remove_bar(index);
        if removed {
            self.sync_patch_to_rig();
        }
        removed
    }

    /// Gives every bar the same pixel count, new bars included. Only while
    /// nothing is going out: resizing the frame under a live output would
    /// shift every pixel after the first bar onto its neighbour's address.
    pub fn set_pixels_per_bar(&mut self, pixels: usize) -> Result<(), String> {
        if self.mode != EngineMode::Simulation {
            return Err("disarm before changing the patch".to_string());
        }
        if !(1..=MAX_PIXELS_PER_BAR).contains(&pixels) {
            return Err(format!("pixels per bar must be between 1 and {MAX_PIXELS_PER_BAR}"));
        }
        self.patch.pixels_per_bar = pixels;
        for bar in &mut self.rig.bars {
            bar.pixel_count = pixels;
        }
        self.sync_layout();
        Ok(())
    }

    pub fn set_first_universe(&mut self, universe: u32) -> Result<(), String> {
        if self.mode != EngineMode::Simulation {
            return Err("disarm before changing the patch".to_string());
        }
        if universe > MAX_UNIVERSE {
            return Err(format!("the first universe must be between 0 and {MAX_UNIVERSE}"));
        }
        self.patch.first_universe = universe;
        self.persist_show();
        Ok(())
    }

    /// The patch's bar count and the timeline's frame size are both derived
    /// from the rig, so every add/remove has to carry them along or the engine
    /// renders into a buffer that no longer matches the hardware.
    fn sync_patch_to_rig(&mut self) {
        self.patch.bars = self.rig.bars.len() as u32;
        self.sync_layout();
    }

    /// Hands the rig's current shape to the timeline so grid-aware effects
    /// (fire, circle, ...) follow bars being moved, stacked, added or removed,
    /// then saves the show.
    fn sync_layout(&mut self) {
        self.timeline.set_grid(self.rig.logical_grid());
        self.persist_show();
    }

    pub fn add_cue(&mut self, cue: Cue) {
        self.timeline.add_cue(cue);
        self.persist_show();
    }

    pub fn update_cue(&mut self, index: usize, cue: Cue) -> bool {
        let updated = self.timeline.update_cue(index, cue);
        if updated {
            self.persist_show();
        }
        updated
    }

    pub fn remove_cue(&mut self, index: usize) -> bool {
        let removed = self.timeline.remove_cue(index);
        if removed {
            self.persist_show();
        }
        removed
    }

    pub fn move_cue(&mut self, index: usize, direction: i32) -> bool {
        let Some(target) = index.checked_add_signed(direction as isize) else { return false };
        let moved = self.timeline.swap_cues(index, target);
        if moved {
            self.persist_show();
        }
        moved
    }

    /// Packs the chosen cues, presets and sequences into a bundle to hand to
    /// someone else. Indices that do not exist are skipped rather than
    /// refused: a selection made a moment before a delete should still export
    /// what is left of it.
    pub fn bundle_of(&self, name: impl Into<String>, cues: &[usize], presets: &[usize], sequences: &[usize]) -> Bundle {
        let mut bundle = Bundle::new(name);
        bundle.cues = cues.iter().filter_map(|i| self.timeline.cues().get(*i).cloned()).collect();
        bundle.presets = presets.iter().filter_map(|i| self.presets.get(*i).cloned()).collect();
        bundle.sequences = sequences.iter().filter_map(|i| self.sequences.get(*i).cloned()).collect();

        // The looks what is packed links to go with it, or it would play
        // dark in the show it lands in. Looks link to looks, so until none
        // is missing.
        let mut wanted: Vec<String> = Vec::new();
        let note = |cue: &Cue, wanted: &mut Vec<String>| {
            wanted.extend(cue.look.iter().cloned());
            wanted.extend(lighting_engine::linked_ids(&cue.effect));
        };
        bundle.cues.iter().for_each(|cue| note(cue, &mut wanted));
        bundle.sequences.iter().flat_map(|s| &s.steps).for_each(|step| note(&step.cue, &mut wanted));
        // A cue playing a sequence takes the sequence too.
        for cue in &bundle.cues {
            if let Some(name) = &cue.sequence {
                let packed = bundle.sequences.iter().any(|s| s.name.eq_ignore_ascii_case(name));
                if let (false, Some(sequence)) = (packed, self.sequences.iter().find(|s| s.name.eq_ignore_ascii_case(name))) {
                    sequence.steps.iter().for_each(|step| note(&step.cue, &mut wanted));
                    bundle.sequences.push(sequence.clone());
                }
            }
        }
        while let Some(id) = wanted.pop() {
            if bundle.presets.iter().any(|p| p.id == id) {
                continue;
            }
            if let Some(look) = self.presets.iter().chain(&self.my_presets).find(|p| p.id == id) {
                wanted.extend(lighting_engine::linked_ids(&look.effect));
                bundle.presets.push(look.clone());
            }
        }
        bundle
    }

    /// Adds everything in a bundle to this show, never replacing. Anything
    /// whose name is already taken comes in numbered, and the names that had
    /// to change are reported so the operator is told rather than left to
    /// notice.
    pub fn import_bundle(&mut self, bundle: Bundle) -> ImportReport {
        let mut report = ImportReport::default();

        // An imported look whose id is already used by a different look here
        // gets a new one, and the bundle's links follow it.
        // An imported look whose id is already taken here comes in as a copy
        // with an id of its own, and what the bundle links to it follows.
        let mut bundle = bundle;
        let clashes: Vec<usize> =
            (0..bundle.presets.len()).filter(|i| self.presets.iter().chain(&self.my_presets).any(|p| p.id == bundle.presets[*i].id)).collect();
        for index in clashes {
            let old = std::mem::replace(&mut bundle.presets[index].id, new_id());
            let new = bundle.presets[index].id.clone();
            let relink_cue = |cue: &mut Cue| {
                if cue.look.as_deref() == Some(old.as_str()) {
                    cue.look = Some(new.clone());
                }
                lighting_engine::relink_spec(&mut cue.effect, &old, &new);
            };
            bundle.cues.iter_mut().for_each(relink_cue);
            bundle.sequences.iter_mut().flat_map(|s| s.steps.iter_mut()).for_each(|step| relink_cue(&mut step.cue));
            for sequence in &mut bundle.sequences {
                if let Some(graph) = &mut sequence.graph {
                    lighting_engine::relink(graph, &old, &new);
                }
            }
            for preset in &mut bundle.presets {
                lighting_engine::relink_spec(&mut preset.effect, &old, &new);
                if let Some(graph) = &mut preset.graph {
                    lighting_engine::relink(graph, &old, &new);
                }
            }
        }

        for mut cue in bundle.cues {
            let taken: Vec<String> = self.timeline.cues().iter().map(|c| c.name.clone()).collect();
            let name = unique_name(&taken, &cue.name);
            if name != cue.name {
                report.renamed.push(format!("{} -> {}", cue.name, name));
            }
            cue.name = name;
            self.timeline.add_cue(cue);
            report.cues += 1;
        }

        for mut preset in bundle.presets {
            let taken: Vec<String> = self.presets.iter().map(|p| p.name.clone()).collect();
            let name = unique_name(&taken, &preset.name);
            if name != preset.name {
                report.renamed.push(format!("{} -> {}", preset.name, name));
            }
            preset.name = name;
            self.presets.push(preset);
            report.presets += 1;
        }

        for mut sequence in bundle.sequences {
            let taken: Vec<String> = self.sequences.iter().map(|s| s.name.clone()).collect();
            let name = unique_name(&taken, &sequence.name);
            if name != sequence.name {
                report.renamed.push(format!("{} -> {}", sequence.name, name));
            }
            sequence.name = name;
            self.sequences.push(sequence);
            report.sequences += 1;
        }

        self.sync_library();
        self.persist_show();
        report
    }

    /// Writes a bundle file.
    pub fn export_bundle(&self, path: &std::path::Path, bundle: &Bundle) -> Result<(), ShowError> {
        let _ = self;
        write_bundle(path, bundle)
    }

    /// Saves the whole show somewhere else — a copy for a USB stick or a
    /// backup — without changing where this engine saves from now on.
    pub fn export_show_to(&self, path: &std::path::Path, name: &str) -> Result<(), ShowError> {
        let show = Show {
            patch: self.patch.clone(),
            rig: self.rig.clone(),
            cues: self.timeline.cues().to_vec(),
            presets: self.presets.clone(),
            sequences: self.sequences.clone(),
            bindings: self.bindings.clone(),
        };
        save_show(path, name, &show)
    }

    /// Reads a bundle file, leaving it to the caller to decide what to do with
    /// what is in it.
    pub fn read_bundle_file(&self, path: &std::path::Path) -> Result<Bundle, ShowError> {
        let _ = self;
        read_bundle(path)
    }

    /// Opens a show file, replacing everything: patch, bar layout, cues,
    /// presets, sequences and scene bindings.
    ///
    /// The engine keeps saving to its own file afterwards, so this copies the
    /// show in rather than following the file that was opened. A venue's stick
    /// can be pulled out mid-show without the console losing where it saves.
    pub fn open_show(&mut self, path: &std::path::Path) -> Result<(), ShowError> {
        let mut show = load_show(path)?;
        absorb_bindings(&mut show.cues, &mut show.bindings);

        self.timeline = Timeline::new(show.cues, show.rig.logical_grid(), SEED);
        self.patch = show.patch;
        self.rig = show.rig;
        self.presets = show.presets;
        self.sequences = show.sequences;
        self.bindings = show.bindings;
        self.sync_library();
        self.persist_show();
        Ok(())
    }

    pub fn add_preset(&mut self, mut preset: Preset) {
        preset.ensure_id();
        self.presets.push(preset);
        self.sync_library();
        self.persist_show();
    }

    /// Changes a look; cues and sequences linked to it change with it.
    pub fn update_preset(&mut self, index: usize, mut preset: Preset) -> bool {
        let Some(slot) = self.presets.get_mut(index) else { return false };
        // An edit sent without the id keeps the one it had, links and all.
        if preset.id.is_empty() {
            preset.id = slot.id.clone();
        }
        *slot = preset;
        self.sync_library();
        self.persist_show();
        true
    }

    pub fn remove_preset(&mut self, index: usize) -> bool {
        if index >= self.presets.len() {
            return false;
        }
        self.presets.remove(index);
        self.sync_library();
        self.persist_show();
        true
    }

    pub fn add_sequence(&mut self, sequence: Sequence) {
        self.sequences.push(sequence);
        self.sync_library();
        self.persist_show();
    }

    pub fn update_sequence(&mut self, index: usize, sequence: Sequence) -> bool {
        let Some(slot) = self.sequences.get_mut(index) else { return false };
        *slot = sequence;
        self.sync_library();
        self.persist_show();
        true
    }

    pub fn remove_sequence(&mut self, index: usize) -> bool {
        if index >= self.sequences.len() {
            return false;
        }
        // A binding pointing at a sequence that no longer exists would fail
        // silently the next time that scene came up, so it goes with it.
        let removed = self.sequences.remove(index);
        self.bindings.retain(|binding| !binding.sequence.eq_ignore_ascii_case(&removed.name));
        self.sync_library();
        self.persist_show();
        true
    }

    pub fn play_sequence(&mut self, index: usize) -> bool {
        let Some(sequence) = self.sequences.get(index).cloned() else { return false };
        self.timeline.play_sequence(sequence)
    }

    /// Fires what an OBS scene points at.
    ///
    /// A cue that answers the scene wins — its scene, or its name — then a
    /// binding, then a sequence of the same name: no configuration at all
    /// when the names line up.
    pub fn trigger_scene(&mut self, scene: &str) -> bool {
        let cue = self.timeline.cues().iter().position(|cue| cue.scene.is_some() && cue.answers_scene(scene));
        if let Some(index) = cue {
            self.timeline.go_to(index);
            return true;
        }
        let bound = self.bindings.iter().find(|binding| binding.matches(scene)).map(|binding| binding.sequence.clone());
        let target = bound.as_deref().unwrap_or(scene.trim());

        if let Some(index) = self.sequences.iter().position(|s| s.name.eq_ignore_ascii_case(target)) {
            return self.play_sequence(index);
        }
        self.go_to_cue_named(target)
    }

    pub fn play_sequence_named(&mut self, name: &str) -> bool {
        let Some(index) = self.sequences.iter().position(|s| s.name.eq_ignore_ascii_case(name.trim())) else {
            return false;
        };
        self.play_sequence(index)
    }

    pub fn set_bindings(&mut self, bindings: Vec<SceneBinding>) {
        self.bindings = bindings;
        self.persist_show();
    }

    pub fn render_display_frame(&mut self) -> Frame {
        if self.blackout {
            return Frame::black(self.rig.total_pixels());
        }
        if let Some(test) = self.pixel_test {
            let mut frame = self.pixel_test_frame(test);
            apply_master(&mut frame, self.master);
            return frame;
        }
        let mut frame = self.timeline.render_frame();
        apply_master(&mut frame, self.master);
        self.rig.apply_spatial_order(&frame)
    }

    /// Already in patch order: the test names a physical bar and LED, so the
    /// spatial reordering effects go through must not move it.
    fn pixel_test_frame(&self, test: PixelTest) -> Frame {
        let mut frame = Frame::black(self.rig.total_pixels());
        let (Some(offset), Some(bar)) = (self.rig.bar_offset(test.bar), self.rig.bars.get(test.bar)) else {
            return frame;
        };
        let pixels = match test.pixel {
            Some(pixel) => pixel..pixel + 1,
            None => 0..bar.pixel_count,
        };
        for pixel in pixels.filter(|&pixel| pixel < bar.pixel_count) {
            let _ = frame.set(offset + pixel, test.color);
        }
        frame
    }

    pub fn set_pixel_test(&mut self, test: Option<PixelTest>) -> Result<(), String> {
        if let Some(test) = test {
            let Some(bar) = self.rig.bars.get(test.bar) else {
                return Err(format!("there is no bar {}", test.bar + 1));
            };
            if test.pixel.is_some_and(|pixel| pixel >= bar.pixel_count) {
                return Err(format!("bar {} has only {} LEDs", test.bar + 1, bar.pixel_count));
            }
        }
        self.pixel_test = test;
        Ok(())
    }

    /// Allowed while LIVE on purpose: calibrating means watching the real
    /// lights while turning the knobs.
    pub fn set_calibration(&mut self, calibration: Calibration) -> Calibration {
        self.patch.calibration = calibration.sanitized();
        self.persist_show();
        self.patch.calibration
    }

    pub fn set_bar_reversed(&mut self, index: usize, reversed: bool) -> bool {
        let changed = self.rig.set_bar_reversed(index, reversed);
        if changed {
            self.persist_show();
        }
        changed
    }

    pub fn run_preflight(&self) -> Vec<String> {
        preflight(&self.patch)
    }

    pub fn arm(&mut self, ip: Ipv4Addr, protocol: OutputProtocol) -> Result<(), Vec<String>> {
        let problems = self.run_preflight();
        if !problems.is_empty() {
            return Err(problems);
        }
        let opened: io::Result<Box<dyn OutputBackend + Send>> = match protocol {
            OutputProtocol::ArtNet => ArtNetOutput::new(ip).map(|o| Box::new(o) as Box<dyn OutputBackend + Send>),
            OutputProtocol::Sacn => SacnOutput::new(ip).map(|o| Box::new(o) as Box<dyn OutputBackend + Send>),
        };
        match opened {
            Ok(output) => {
                self.output = Some(output);
                self.mode = EngineMode::Armed;
                Ok(())
            }
            Err(err) => Err(vec![format!("failed to open output socket: {err}")]),
        }
    }

    pub fn go_live(&mut self) -> Result<(), String> {
        if self.mode != EngineMode::Armed {
            return Err("engine must be ARMED before going LIVE".to_string());
        }
        self.mode = EngineMode::Live;
        Ok(())
    }

    pub fn disarm(&mut self) {
        self.mode = EngineMode::Simulation;
        self.output = None;
        self.diagnostics = Diagnostics::default();
    }

    pub fn set_master(&mut self, master: f32) {
        self.master = master.clamp(0.0, 1.0);
    }

    /// Jumps to the cue whose name matches (case-insensitive) — the hook OBS
    /// scene-change bridges use: name your cues the same as your OBS scenes
    /// and a `/scene "SceneName"` OSC message finds the right one (docs section 32).
    pub fn go_to_cue_named(&mut self, name: &str) -> bool {
        let index = self.timeline.cue_names().iter().position(|cue_name| cue_name.eq_ignore_ascii_case(name));
        match index {
            Some(index) => {
                self.timeline.go_to(index);
                true
            }
            None => false,
        }
    }
}

fn apply_master(frame: &mut Frame, master: f32) {
    if master >= 1.0 {
        return;
    }
    let scale = |v: u8| (v as f32 * master).round().clamp(0.0, 255.0) as u8;
    for i in 0..frame.len() {
        if let Some(p) = frame.get(i).copied() {
            let _ = frame.set(i, Pixel::new(scale(p.r), scale(p.g), scale(p.b), scale(p.w)));
        }
    }
}

pub type SharedEngine = Arc<Mutex<EngineState>>;

/// The output worker: its own cycle, independent of the UI thread (docs
/// section 3, 29). It only ever sends while LIVE; SIMULATION/ARMED are silent.
/// Also doubles as the watchdog, recording FPS/frame time/errors (section 27).
pub fn spawn_output_worker(state: SharedEngine) {
    thread::spawn(move || {
        let mut last_tick = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(1000 / OUTPUT_HZ));

            let mut engine = state.lock().unwrap();
            if engine.mode != EngineMode::Live {
                last_tick = Instant::now();
                continue;
            }

            let tick_start = Instant::now();
            let fps = 1.0 / last_tick.elapsed().as_secs_f32().max(0.0001);
            last_tick = tick_start;

            let frame = engine.render_display_frame();
            let wired = engine.patch.calibration.apply(&engine.rig.to_wire_order(&frame));
            let universes = frame_to_universes(&wired, &engine.patch);
            let send_result = match engine.output.as_mut() {
                Some(output) => output.send_frame(&universes),
                None => Ok(()),
            };

            engine.diagnostics.output_fps = fps;
            engine.diagnostics.frame_time_ms = tick_start.elapsed().as_secs_f32() * 1000.0;
            if let Err(err) = send_result {
                engine.diagnostics.output_errors += 1;
                engine.diagnostics.last_error = Some(err.to_string());
            }
        }
    });
}

/// Drives running sequences.
///
/// Deliberately its own thread rather than a step inside the render loop: the
/// output worker only runs while LIVE, and the UI only asks for frames while
/// its window is up. A sequence fired by OBS has to keep its timing whatever
/// the engine's mode and whether anyone is looking at the app.
pub fn spawn_show_clock(state: SharedEngine) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(1000 / SHOW_CLOCK_HZ));
        state.lock().unwrap().timeline.tick();
    });
}

/// Listens for OSC control messages, independent of production mode — an
/// external console can pre-stage cues even while SIMULATION (docs section 32).
pub fn spawn_osc_listener(state: SharedEngine) {
    thread::spawn(move || {
        let socket = loop {
            match UdpSocket::bind(("0.0.0.0", OSC_PORT)) {
                Ok(socket) => {
                    let mut engine = state.lock().unwrap();
                    engine.diagnostics.osc_listening = true;
                    engine.diagnostics.osc_error = None;
                    break socket;
                }
                Err(err) => {
                    // Giving up here used to kill external control for the
                    // whole session without a word. The usual cause is the port
                    // still being held by a previous run, which clears in a few
                    // seconds — so it says so, and keeps trying.
                    let mut engine = state.lock().unwrap();
                    engine.diagnostics.osc_listening = false;
                    engine.diagnostics.osc_error = Some(format!("port {OSC_PORT}: {err}"));
                    drop(engine);
                    thread::sleep(Duration::from_secs(3));
                }
            }
        };

        let mut buf = [0u8; 1024];
        loop {
            let Ok((len, _)) = socket.recv_from(&mut buf) else { continue };
            let Some(message) = decode_message(&buf[..len]) else { continue };
            let mut engine = state.lock().unwrap();
            let handled = apply_osc(&mut engine, &message);

            engine.diagnostics.osc_messages += 1;
            engine.diagnostics.osc_last_message =
                Some(format!("{}{}", message.address, if handled { "" } else { " (no match)" }));
        }
    });
}

/// Acts on one OSC message. Split out from the socket loop so it can be tested
/// without a network, and returns whether anything answered the message.
fn apply_osc(engine: &mut EngineState, message: &OscMessage) -> bool {
    match message.address.as_str() {
        "/cue/go" => match message.args.first().and_then(OscArg::as_i32) {
            Some(index) if index >= 0 => {
                engine.timeline.go_to(index as usize);
                true
            }
            _ => false,
        },
        "/cue/next" => {
            engine.timeline.advance();
            true
        }
        "/scene" => match message.args.first() {
            Some(OscArg::Str(name)) => engine.trigger_scene(name),
            _ => false,
        },
        "/sequence" => match message.args.first() {
            Some(OscArg::Str(name)) => engine.play_sequence_named(name),
            _ => false,
        },
        "/sequence/stop" => {
            engine.timeline.stop_sequence();
            true
        }
        "/blackout" => match message.args.first().and_then(OscArg::as_f32) {
            Some(value) => {
                engine.blackout = value != 0.0;
                true
            }
            None => false,
        },
        "/master" => match message.args.first().and_then(OscArg::as_f32) {
            Some(value) => {
                engine.set_master(value);
                true
            }
            None => false,
        },
        other => {
            // OBS plugins like "OSC for OBS" embed the scene name in the
            // address itself rather than sending it as an argument, e.g.
            // `/scene/Wide_Shot` if the plugin's prefix is set to `/scene/`.
            match other.strip_prefix("/scene/") {
                Some(name) => engine.trigger_scene(&name.replace('_', " ")),
                None => false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_engine::{Ending, EffectSpec, Sequence, Step, Transition};
    use lighting_osc::OscMessage;
    use serde_json::{json, Value};

    fn solid(color: (u8, u8, u8)) -> EffectSpec {
        EffectSpec::new("solid", json!({ "color": { "r": color.0, "g": color.1, "b": color.2, "w": 0 } }))
    }

    fn sequence(name: &str) -> Sequence {
        Sequence::new(
            name,
            vec![Step::new(Cue::new("step", solid((255, 0, 0)), Transition::Cut), Some(60.0))],
            Ending::HoldLast,
        )
    }

    /// An engine pointed at a scratch file, so tests never touch the real show.
    fn look(name: &str, color: (u8, u8, u8)) -> Preset {
        Preset::new(name, solid(color))
    }

    #[test]
    fn my_presets_survive_opening_another_show() {
        let (dir, mut state) = engine();
        state.keep_preset(look("Pink", (255, 128, 192)));

        let other = dir.path().join("other.lighting");
        state.export_show_to(&other, "Other").unwrap();
        state.presets.clear();
        state.open_show(&other).unwrap();
        let reloaded = EngineState::from_path(dir.path().join("show.lighting"));

        assert_eq!(state.my_presets.len(), 1);
        assert_eq!(reloaded.my_presets.len(), 1);
        assert_eq!(reloaded.my_presets[0].name, "Pink");
    }

    #[test]
    fn keeping_a_preset_again_updates_the_kept_copy() {
        let (_dir, mut state) = engine();
        state.keep_preset(look("Pink", (255, 128, 192)));
        state.keep_preset(look("Pink", (255, 0, 128)));

        assert_eq!(state.my_presets.len(), 1);
        assert!(same_preset(&state.my_presets[0], &look("Pink", (255, 0, 128))));
    }

    #[test]
    fn adding_my_preset_to_a_show_numbers_a_clashing_name_and_skips_a_copy() {
        let (_dir, mut state) = engine();
        let shown = state.presets.len();
        state.keep_preset(look("Pink", (255, 128, 192)));

        assert_eq!(state.add_my_preset_to_show(0).as_deref(), Some("Pink"));
        assert_eq!(state.add_my_preset_to_show(0).as_deref(), Some("Pink"));
        assert_eq!(state.presets.len(), shown + 1);

        state.keep_preset(look("Pink", (255, 0, 128)));
        assert_eq!(state.add_my_preset_to_show(0).as_deref(), Some("Pink (2)"));
        assert_eq!(state.add_my_preset_to_show(9), None);
    }

    #[test]
    fn my_presets_start_with_the_ones_the_user_made_not_the_built_in_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");
        let mut first = EngineState::from_path(path.clone());
        first.add_preset(look("Pink", (255, 128, 192)));
        std::fs::remove_file(my_presets_path(&path)).unwrap();

        let next = EngineState::from_path(path);
        let names: Vec<&str> = next.my_presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Pink"]);
    }

    #[test]
    fn removing_one_of_my_presets_leaves_the_show_alone() {
        let (_dir, mut state) = engine();
        state.keep_preset(look("Pink", (255, 128, 192)));
        state.add_my_preset_to_show(0);
        let shown = state.presets.len();

        assert!(state.remove_my_preset(0));
        assert!(!state.remove_my_preset(0));
        assert!(state.my_presets.is_empty());
        assert_eq!(state.presets.len(), shown);
    }

    fn engine() -> (tempfile::TempDir, EngineState) {
        let dir = tempfile::tempdir().unwrap();
        let mut state = EngineState::from_path(dir.path().join("show.lighting"));
        state.add_cue(Cue::new("Interlude", solid((0, 0, 60)), Transition::Cut));
        (dir, state)
    }

    fn send(state: &mut EngineState, address: &str, args: Vec<OscArg>) -> bool {
        apply_osc(state, &OscMessage { address: address.to_string(), args })
    }

    #[test]
    fn pixels_per_bar_resizes_every_bar_and_the_frame() {
        let (_dir, mut state) = engine();
        let bars = state.rig.bars.len();

        state.set_pixels_per_bar(10).unwrap();

        assert_eq!(state.patch.pixels_per_bar, 10);
        assert!(state.rig.bars.iter().all(|bar| bar.pixel_count == 10));
        assert_eq!(state.patch.total_pixels(), bars * 10);
        assert_eq!(state.render_display_frame().len(), bars * 10);
    }

    #[test]
    fn the_patch_cannot_change_while_armed() {
        let (_dir, mut state) = engine();
        state.mode = EngineMode::Armed;

        assert!(state.set_pixels_per_bar(10).is_err());
        assert!(state.set_first_universe(0).is_err());
        assert_eq!(state.patch.first_universe, 1);
    }

    #[test]
    fn the_first_universe_is_kept_in_the_saved_show() {
        let (dir, mut state) = engine();
        state.set_first_universe(0).unwrap();

        let reloaded = EngineState::from_path(dir.path().join("show.lighting"));
        assert_eq!(reloaded.patch.first_universe, 0);
    }

    fn lit(frame: &Frame) -> Vec<usize> {
        (0..frame.len()).filter(|&index| frame.get(index).is_some_and(|pixel| *pixel != Pixel::BLACK)).collect()
    }

    #[test]
    fn a_pixel_test_lights_one_led_of_one_bar_and_nothing_else() {
        let (_dir, mut state) = engine();
        state.set_pixels_per_bar(10).unwrap();
        let red = Pixel::new(255, 0, 0, 0);

        state.set_pixel_test(Some(PixelTest { bar: 2, pixel: Some(3), color: red })).unwrap();
        let frame = state.render_display_frame();

        assert_eq!(lit(&frame), vec![23]);
        assert_eq!(frame.get(23), Some(&red));
    }

    #[test]
    fn a_whole_bar_test_lights_that_bar_only() {
        let (_dir, mut state) = engine();
        state.set_pixels_per_bar(10).unwrap();

        state.set_pixel_test(Some(PixelTest { bar: 1, pixel: None, color: Pixel::new(0, 0, 0, 255) })).unwrap();

        assert_eq!(lit(&state.render_display_frame()), (10..20).collect::<Vec<_>>());
    }

    #[test]
    fn a_pixel_test_past_the_end_of_a_bar_is_refused() {
        let (_dir, mut state) = engine();
        state.set_pixels_per_bar(10).unwrap();
        let white = Pixel::new(255, 255, 255, 255);

        assert!(state.set_pixel_test(Some(PixelTest { bar: 0, pixel: Some(10), color: white })).is_err());
        assert!(state.set_pixel_test(Some(PixelTest { bar: 99, pixel: None, color: white })).is_err());
        assert_eq!(state.pixel_test, None);
    }

    #[test]
    fn a_reversed_bar_puts_its_base_led_last_on_the_wire() {
        let (_dir, mut state) = engine();
        state.set_pixels_per_bar(10).unwrap();
        state.set_bar_reversed(0, true);
        state.set_pixel_test(Some(PixelTest { bar: 0, pixel: Some(0), color: Pixel::new(255, 0, 0, 0) })).unwrap();

        let frame = state.render_display_frame();
        assert_eq!(lit(&frame), vec![0], "the views still show the base LED");
        assert_eq!(lit(&state.rig.to_wire_order(&frame)), vec![9], "the wire carries it to the far end");
    }

    #[test]
    fn a_reversed_bar_is_kept_in_the_saved_show() {
        let (dir, mut state) = engine();
        state.set_bar_reversed(1, true);

        let reloaded = EngineState::from_path(dir.path().join("show.lighting"));
        assert!(reloaded.rig.bars[1].reversed);
        assert!(!reloaded.rig.bars[0].reversed);
    }

    #[test]
    fn calibration_is_clamped_and_kept_in_the_saved_show() {
        let (dir, mut state) = engine();
        let stored = state.set_calibration(Calibration { gamma: 9.0, white: 0.6, ..Calibration::default() });
        assert_eq!(stored.gamma, Calibration::MAX_GAMMA);

        let reloaded = EngineState::from_path(dir.path().join("show.lighting"));
        assert_eq!(reloaded.patch.calibration, stored);
    }

    #[test]
    fn a_scene_plays_the_sequence_it_is_bound_to() {
        let (_dir, mut state) = engine();
        state.add_sequence(sequence("Opening"));
        state.set_bindings(vec![SceneBinding::new("Intro Tournoi", "Opening")]);

        assert!(send(&mut state, "/scene", vec![OscArg::Str("Intro Tournoi".into())]));
        assert_eq!(state.timeline.running_sequence_name(), Some("Opening"));
    }

    #[test]
    fn an_unbound_scene_finds_a_sequence_of_the_same_name() {
        let (_dir, mut state) = engine();
        state.add_sequence(sequence("Opening"));

        assert!(send(&mut state, "/scene", vec![OscArg::Str("opening".into())]));
        assert_eq!(state.timeline.running_sequence_name(), Some("Opening"));
    }

    #[test]
    fn a_scene_still_falls_back_to_a_cue_as_it_always_did() {
        let (_dir, mut state) = engine();

        assert!(send(&mut state, "/scene", vec![OscArg::Str("Interlude".into())]));
        assert_eq!(state.timeline.current_cue_name(), "Interlude");
        assert_eq!(state.timeline.running_sequence_name(), None);
    }

    #[test]
    fn a_scene_matching_nothing_changes_nothing_and_says_so() {
        let (_dir, mut state) = engine();
        state.add_sequence(sequence("Opening"));
        let before = state.timeline.current_cue_name().to_string();

        assert!(!send(&mut state, "/scene", vec![OscArg::Str("Camera 3".into())]));
        assert_eq!(state.timeline.running_sequence_name(), None);
        assert_eq!(state.timeline.current_cue_name(), before);
    }

    #[test]
    fn an_obs_plugin_address_with_the_name_in_it_works_too() {
        let (_dir, mut state) = engine();
        state.add_sequence(sequence("Grande Finale"));

        assert!(send(&mut state, "/scene/Grande_Finale", vec![]));
        assert_eq!(state.timeline.running_sequence_name(), Some("Grande Finale"));
    }

    #[test]
    fn a_sequence_can_be_started_and_stopped_by_name() {
        let (_dir, mut state) = engine();
        state.add_sequence(sequence("Opening"));

        assert!(send(&mut state, "/sequence", vec![OscArg::Str("Opening".into())]));
        assert_eq!(state.timeline.running_sequence_name(), Some("Opening"));

        assert!(send(&mut state, "/sequence/stop", vec![]));
        assert_eq!(state.timeline.running_sequence_name(), None);
    }

    #[test]
    fn the_old_control_addresses_still_answer() {
        let (_dir, mut state) = engine();
        assert!(send(&mut state, "/master", vec![OscArg::Float(0.5)]));
        assert_eq!(state.master, 0.5);

        assert!(send(&mut state, "/blackout", vec![OscArg::Int(1)]));
        assert!(state.blackout);

        let interlude = state.timeline.cue_names().iter().position(|name| *name == "Interlude").unwrap();
        assert!(send(&mut state, "/cue/go", vec![OscArg::Int(interlude as i32)]));
        assert_eq!(state.timeline.current_cue_name(), "Interlude");

        assert!(!send(&mut state, "/master", vec![]), "an argument-less /master answers nothing");
    }

    #[test]
    fn deleting_a_sequence_takes_its_scene_binding_with_it() {
        let (_dir, mut state) = engine();
        state.add_sequence(sequence("Opening"));
        state.set_bindings(vec![SceneBinding::new("Intro", "Opening"), SceneBinding::new("Outro", "Closing")]);

        assert!(state.remove_sequence(0));
        assert_eq!(state.bindings, vec![SceneBinding::new("Outro", "Closing")]);
    }

    #[test]
    fn a_scene_binding_comes_back_as_a_cue_answering_the_scene() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");
        {
            let mut state = EngineState::from_path(path.clone());
            state.add_sequence(sequence("Opening"));
            state.set_bindings(vec![SceneBinding::new("Intro", "Opening")]);
        }

        let mut reopened = EngineState::from_path(path.clone());
        assert_eq!(reopened.sequences.len(), 1);
        assert_eq!(reopened.sequences[0].name, "Opening");
        assert!(reopened.bindings.is_empty());
        let cue = reopened.timeline.cues().iter().find(|c| c.scene.as_deref() == Some("Intro")).unwrap().clone();
        assert_eq!(cue.sequence.as_deref(), Some("Opening"));
        assert!(reopened.trigger_scene("intro"));
        assert_eq!(reopened.timeline.running_sequence_name(), Some("Opening"));

        // Saved that way: the next load finds the cue, not a second one.
        let again = EngineState::from_path(path);
        assert_eq!(again.timeline.cues().iter().filter(|c| c.scene.is_some()).count(), 1);
    }

    #[test]
    fn a_sequence_handed_on_takes_the_looks_it_links_to_and_they_relink_on_a_clash() {
        let dir = tempfile::tempdir().unwrap();
        let mut here = EngineState::from_path(dir.path().join("a.lighting"));
        here.add_preset(look("Red", (255, 0, 0)));
        let id = here.presets.last().unwrap().id.clone();
        let mut step = Step::new(Cue::new("s", EffectSpec::new("look", json!({ "id": id })), Transition::Cut), Some(2.0));
        step.cue.name = "Red".into();
        here.add_sequence(Sequence::new("Linked", vec![step], Ending::Loop));
        let bundle = here.bundle_of("x", &[], &[], &[here.sequences.len() - 1]);
        assert_eq!(bundle.presets.len(), 1, "the linked look goes with it");
        assert_eq!(bundle.presets[0].id, id);

        // Elsewhere a different look already has that id: the imported one
        // gets a new id, and the sequence follows it.
        let mut there = EngineState::from_path(dir.path().join("b.lighting"));
        let mut other = look("Blue", (0, 0, 255));
        other.id = id.clone();
        there.presets.push(other);
        there.import_bundle(bundle);
        let red = there.presets.iter().find(|p| p.name.starts_with("Red")).unwrap();
        assert_ne!(red.id, id);
        let imported = there.sequences.iter().find(|s| s.name.starts_with("Linked")).unwrap();
        assert_eq!(imported.steps[0].cue.effect.params["id"], json!(red.id));
    }

    #[test]
    fn a_cue_linked_to_a_look_follows_edits_to_the_look() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = EngineState::from_path(dir.path().join("show.lighting"));
        state.add_preset(look("Red", (255, 0, 0)));
        let id = state.presets.last().unwrap().id.clone();
        assert!(!id.is_empty());
        let mut cue = Cue::new("Linked", solid((0, 0, 0)), Transition::Cut);
        cue.look = Some(id);
        state.add_cue(cue);
        let index = state.timeline.cues().len() - 1;
        state.timeline.go_to(index);
        assert_eq!(state.render_display_frame().get(0).unwrap().r, 255);

        // Edited without its id, as the window sends it: the link holds.
        let last = state.presets.len() - 1;
        let mut blue = look("Red", (0, 0, 255));
        blue.id = String::new();
        state.update_preset(last, blue);
        state.timeline.go_to(0);
        state.timeline.go_to(index);
        let lit = state.render_display_frame();
        assert_eq!((lit.get(0).unwrap().r, lit.get(0).unwrap().b), (0, 255));
    }

    #[test]
    fn a_fresh_engine_starts_with_the_tournament_cues_and_no_sequences() {
        let dir = tempfile::tempdir().unwrap();
        let state = EngineState::from_path(dir.path().join("show.lighting"));
        assert!(!state.timeline.cues().is_empty());
        assert!(state.sequences.is_empty());
        let _ = Value::Null;
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;
    use lighting_engine::{EffectSpec, Ending, Sequence, Step, Transition};
    use serde_json::json;

    /// The whole automated path, threads included: a scene message comes in,
    /// the sequence starts, and the show clock — not the renderer — is what
    /// carries it from one step to the next.
    #[test]
    fn the_show_clock_walks_a_triggered_sequence_through_its_steps() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = EngineState::from_path(dir.path().join("show.lighting"));
        let color = |r: u8, g: u8, b: u8| {
            EffectSpec::new("solid", json!({ "color": { "r": r, "g": g, "b": b, "w": 0 }, "intensity": 1.0 }))
        };
        state.add_sequence(Sequence::new(
            "Opening",
            vec![
                Step::new(Cue::new("red", color(255, 0, 0), Transition::Cut), Some(0.2)),
                Step::new(Cue::new("cyan", color(0, 200, 255), Transition::Cut), Some(0.2)),
            ],
            Ending::Loop,
        ));

        let shared: SharedEngine = Arc::new(Mutex::new(state));
        spawn_show_clock(shared.clone());

        assert!(shared.lock().unwrap().trigger_scene("Opening"));
        assert_eq!(shared.lock().unwrap().timeline.running_step(), Some(0));
        assert_eq!(*shared.lock().unwrap().render_display_frame().get(0).unwrap(), Pixel::new(255, 0, 0, 0));

        thread::sleep(Duration::from_millis(300));
        assert_eq!(shared.lock().unwrap().timeline.running_step(), Some(1), "the clock should have moved it on");
        assert_eq!(*shared.lock().unwrap().render_display_frame().get(0).unwrap(), Pixel::new(0, 200, 255, 0));

        thread::sleep(Duration::from_millis(300));
        assert_eq!(shared.lock().unwrap().timeline.running_step(), Some(0), "and looped back round");
    }
}
