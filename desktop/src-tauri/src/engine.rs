use std::io;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lighting_core::{ColorOrder, Frame, Patch, Pixel, PixelDirection, PixelFormat, Rig};
use lighting_engine::{load_show, save_show, tournament_cues, Cue, Preset, Timeline};
use lighting_osc::{decode_message, OscArg};
use lighting_output::{frame_to_universes, preflight, ArtNetOutput, OutputBackend, SacnOutput};
use serde::Serialize;

const SEED: u64 = 42;
const OUTPUT_HZ: u64 = 40;

/// Fixed listening port for external control (docs section 32: Stream Deck,
/// TouchOSC, third-party consoles). Supported addresses:
///   /cue/go   i   -> jump to cue index
///   /cue/next     -> advance to the next cue
///   /scene    s   -> jump to the cue named `s` (case-insensitive)
///   /scene/<name> -> same, for OBS plugins that embed the name in the address
///                    itself (e.g. "OSC for OBS": set its prefix to "/scene/"
///                    and its target port to OSC_PORT); underscores -> spaces
///   /blackout i|f -> toggle blackout (0 = off, anything else = on)
///   /master   f|i -> set master intensity, in [0.0, 1.0]
pub const OSC_PORT: u16 = 9000;

// Outside src-tauri/ and desktop/ on purpose: both are watched by `tauri dev`
// and `vite`, so saving inside them would trigger a full app rebuild on every
// cue change or bar drag.
fn show_path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../show.lighting"))
}

pub fn default_patch() -> Patch {
    Patch {
        bars: 10,
        pixels_per_bar: 60,
        pixel_format: PixelFormat::Rgbw,
        color_order: ColorOrder::Rgbw,
        pixel_direction: PixelDirection::Forward,
    }
}

pub fn effect_names() -> Vec<&'static str> {
    vec![
        "solid", "fade", "pulse", "gradient", "strobe", "flash", "wave", "chase", "sparkle", "fire", "rainbow", "wipe",
        "random", "breath", "mirror", "center_out", "outside_in", "alternate", "plasma", "comet", "water", "lava",
        "aurora", "lightning", "embers", "rain", "ripple", "wind", "leaves", "circle",
    ]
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
    output: Option<Box<dyn OutputBackend + Send>>,
}

impl EngineState {
    pub fn new() -> Self {
        let (patch, rig, cues, presets) = match load_show(show_path()) {
            Ok(loaded) => loaded,
            Err(_) => {
                let patch = default_patch();
                let rig = Rig::uniform(patch.bars, patch.pixels_per_bar);
                let cues = tournament_cues();
                let presets = Vec::new();
                let _ = save_show(show_path(), "Tournament Arena", patch.clone(), rig.clone(), &cues, &presets);
                (patch, rig, cues, presets)
            }
        };

        let timeline = Timeline::new(cues, patch.pixels_per_bar, rig.total_pixels(), SEED);
        Self {
            patch,
            rig,
            timeline,
            mode: EngineMode::Simulation,
            blackout: false,
            master: 1.0,
            diagnostics: Diagnostics::default(),
            presets,
            output: None,
        }
    }

    fn persist_show(&self) {
        let _ = save_show(
            show_path(),
            "Tournament Arena",
            self.patch.clone(),
            self.rig.clone(),
            self.timeline.cues(),
            &self.presets,
        );
    }

    pub fn set_bar_transform(&mut self, index: usize, x: f32, z: f32, rotation: f32) -> bool {
        let moved = self.rig.set_bar_transform(index, x, z, rotation);
        if moved {
            self.persist_show();
        }
        moved
    }

    pub fn reset_bar_layout(&mut self) {
        self.rig.reset_layout();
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

    pub fn add_preset(&mut self, preset: Preset) {
        self.presets.push(preset);
        self.persist_show();
    }

    pub fn update_preset(&mut self, index: usize, preset: Preset) -> bool {
        let Some(slot) = self.presets.get_mut(index) else { return false };
        *slot = preset;
        self.persist_show();
        true
    }

    pub fn remove_preset(&mut self, index: usize) -> bool {
        if index >= self.presets.len() {
            return false;
        }
        self.presets.remove(index);
        self.persist_show();
        true
    }

    pub fn render_display_frame(&mut self) -> Frame {
        if self.blackout {
            return Frame::black(self.rig.total_pixels());
        }
        let mut frame = self.timeline.render_frame();
        apply_master(&mut frame, self.master);
        frame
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
            let universes = frame_to_universes(&frame, &engine.patch);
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

/// Listens for OSC control messages, independent of production mode — an
/// external console can pre-stage cues even while SIMULATION (docs section 32).
pub fn spawn_osc_listener(state: SharedEngine) {
    thread::spawn(move || {
        let Ok(socket) = UdpSocket::bind(("0.0.0.0", OSC_PORT)) else {
            return;
        };

        let mut buf = [0u8; 1024];
        loop {
            let Ok((len, _)) = socket.recv_from(&mut buf) else { continue };
            let Some(message) = decode_message(&buf[..len]) else { continue };
            let mut engine = state.lock().unwrap();

            match message.address.as_str() {
                "/cue/go" => {
                    if let Some(index) = message.args.first().and_then(OscArg::as_i32) {
                        if index >= 0 {
                            engine.timeline.go_to(index as usize);
                        }
                    }
                }
                "/cue/next" => engine.timeline.advance(),
                "/scene" => {
                    if let Some(OscArg::Str(name)) = message.args.first() {
                        engine.go_to_cue_named(name);
                    }
                }
                "/blackout" => {
                    if let Some(value) = message.args.first().and_then(OscArg::as_f32) {
                        engine.blackout = value != 0.0;
                    }
                }
                "/master" => {
                    if let Some(value) = message.args.first().and_then(OscArg::as_f32) {
                        engine.set_master(value);
                    }
                }
                other => {
                    // OBS plugins like "OSC for OBS" embed the scene name in the
                    // address itself rather than sending it as an argument, e.g.
                    // `/scene/Wide_Shot` if the plugin's prefix is set to `/scene/`.
                    if let Some(name) = other.strip_prefix("/scene/") {
                        engine.go_to_cue_named(&name.replace('_', " "));
                    }
                }
            }
        }
    });
}
