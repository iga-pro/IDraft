//! IDraft desktop shell: a thin Tauri layer over `idraft-core`.

pub mod cli;
mod ipc;
pub mod platform;
pub mod selftest;

use std::sync::Mutex;

use idraft_core::engine::Engine;

/// State shared by all IPC handlers.
pub struct AppState {
    pub engine: Mutex<Engine>,
}

/// Starts the GUI.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(AppState {
            engine: Mutex::new(Engine::new()),
        })
        .invoke_handler(tauri::generate_handler![
            ipc::execute_command,
            ipc::list_commands,
            ipc::get_state,
            ipc::app_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running IDraft");
}
