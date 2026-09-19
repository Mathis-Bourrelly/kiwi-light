mod commands;
mod engine;

use std::sync::{Arc, Mutex};

use engine::EngineState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared = Arc::new(Mutex::new(EngineState::new()));
    engine::spawn_output_worker(shared.clone());
    engine::spawn_osc_listener(shared.clone());

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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
            commands::get_diagnostics,
            commands::get_bar_layout,
            commands::set_bar_position,
            commands::reset_bar_layout,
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
            commands::get_master,
            commands::set_master,
            commands::get_osc_port,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
