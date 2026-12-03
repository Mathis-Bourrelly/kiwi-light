mod commands;
mod engine;
mod version;

use std::sync::{Arc, Mutex};

use engine::EngineState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = Arc::new(Mutex::new(EngineState::new()));
    engine::spawn_output_worker(shared.clone());
    engine::spawn_show_clock(shared.clone());
    engine::spawn_osc_listener(shared.clone());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            commands::get_patch_info,
            commands::list_effects,
            commands::preview_effect,
            commands::list_cues,
            commands::get_current_cue,
            commands::go_to_cue,
            commands::next_cue,
            commands::get_frame,
            commands::get_mode,
            commands::run_preflight,
            commands::arm,
            commands::go_live,
            commands::disarm,
            commands::set_blackout,
            commands::get_blackout,
            commands::get_diagnostics,
            commands::get_bar_layout,
            commands::set_bar_position,
            commands::reset_bar_layout,
            commands::add_bar,
            commands::remove_bar,
            commands::set_pixels_per_bar,
            commands::set_first_universe,
            commands::set_bar_reversed,
            commands::get_calibration,
            commands::set_calibration,
            commands::set_pixel_test,
            commands::clear_pixel_test,
            commands::get_cues_detailed,
            commands::add_cue,
            commands::update_cue,
            commands::remove_cue,
            commands::duplicate_cue,
            commands::move_cue,
            commands::get_presets_detailed,
            commands::add_preset,
            commands::update_preset,
            commands::remove_preset,
            commands::duplicate_preset,
            commands::get_my_presets,
            commands::keep_show_preset,
            commands::add_my_preset_to_show,
            commands::remove_my_preset,
            commands::get_master,
            commands::set_master,
            commands::get_osc_port,
            commands::render_effect_thumbnails,
            commands::get_sequences,
            commands::add_sequence,
            commands::update_sequence,
            commands::remove_sequence,
            commands::duplicate_sequence,
            commands::play_sequence,
            commands::stop_sequence,
            commands::get_sequence_status,
            commands::get_scene_bindings,
            commands::set_scene_bindings,
            commands::inspect_bundle_file,
            commands::export_bundle_file,
            commands::import_bundle_file,
            commands::export_show_file,
            commands::open_show_file,
            commands::get_version_info,
            commands::get_tempo,
            commands::set_bpm,
            commands::tap_tempo,
            commands::resync_beat,
            commands::open_node_editor,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
