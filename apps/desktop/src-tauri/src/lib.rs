//! IDraft desktop shell: a thin Tauri layer over `idraft-core`.

pub mod cli;
mod integrity;
mod ipc;
pub mod platform;
pub mod selftest;
pub mod update;

use std::sync::Mutex;

use idraft_core::engine::Engine;
use tauri::{Emitter, Manager, WindowEvent};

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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(integrity::IntegrityState::default())
        .manage(update::PendingUpdate::default())
        .setup(|app| {
            integrity::start_check(app.handle().clone());
            Ok(())
        })
        .manage(AppState {
            engine: Mutex::new(Engine::new()),
        })
        .on_window_event(|window, event| {
            // A window with unsaved changes asks the UI first; the UI calls
            // `confirm_close` once the person decided.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let dirty = window
                    .state::<AppState>()
                    .engine
                    .lock()
                    .map(|e| e.state().project.is_some_and(|p| p.dirty))
                    .unwrap_or(false);
                if dirty {
                    api.prevent_close();
                    let _ = window.emit("close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            ipc::confirm_close,
            integrity::integrity_status,
            update::update_check,
            update::update_install,
            ipc::execute_command,
            ipc::list_commands,
            ipc::get_state,
            ipc::app_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running IDraft");
}
