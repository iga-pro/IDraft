//! IDraft desktop shell: a thin Tauri layer over `idraft-core`.

pub mod cli;
pub mod connect;
mod headless;
mod integrity;
mod ipc;
pub mod libraries;
pub mod mcp;
pub mod platform;
pub mod selftest;
pub mod update;
mod viewer;

use idraft_core::Target;
use idraft_core::engine::EngineState;
use idraft_core::history::Origin;
use idraft_mcp_server::{APP_IDENTIFIER, SharedEngine, app_data_dir};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::mcp::McpRuntime;

/// State shared by all IPC handlers.
pub struct AppState {
    /// The one engine of this process: the window and MCP agents share it.
    pub engine: SharedEngine,
    pub mcp: tokio::sync::Mutex<McpRuntime>,
}

/// Sent to the UI after every command, whoever ran it.
#[derive(Clone, Serialize)]
struct StateChanged {
    state: EngineState,
    changed: Vec<Target>,
    origin: Origin,
    command: String,
    ok: bool,
}

/// Forwards engine events to the UI: `state-changed` for all, plus
/// `agent-activity` for agent calls.
fn forward_events(app: AppHandle, engine: &SharedEngine) {
    engine.subscribe(move |e| {
        let _ = app.emit(
            "state-changed",
            StateChanged {
                state: e.state.clone(),
                changed: e.changed.clone(),
                origin: e.origin.clone(),
                command: e.command.clone(),
                ok: e.ok,
            },
        );
        if let Some(entry) = &e.activity {
            let _ = app.emit("agent-activity", entry);
        }
    });
}

/// Brings the existing window forward when IDraft is launched again.
fn focus_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Starts the GUI.
pub fn run() {
    let data_dir = app_data_dir().unwrap_or_else(|| std::env::temp_dir().join(APP_IDENTIFIER));
    let viewer = std::sync::Arc::new(viewer::WindowViewer::default());
    let engine =
        SharedEngine::new(libraries::engine_with_library(&data_dir).with_viewer(viewer.clone()));
    let mcp = McpRuntime::load(engine.clone(), data_dir);
    tauri::Builder::default()
        // Must be the first plugin: a second launch only focuses this window,
        // so two copies never fight over the MCP port.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            focus_main_window(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(integrity::IntegrityState::default())
        .manage(update::PendingUpdate::default())
        .setup(move |app| {
            viewer.attach(app.handle().clone());
            integrity::start_check(app.handle().clone());
            let handle = app.handle().clone();
            forward_events(handle.clone(), &handle.state::<AppState>().engine);
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                state.engine.spawn_watchdog();
                state.mcp.lock().await.start().await;
            });
            Ok(())
        })
        .manage(AppState {
            engine,
            mcp: tokio::sync::Mutex::new(mcp),
        })
        .on_window_event(|window, event| {
            // A window with unsaved changes asks the UI first; the UI calls
            // `confirm_close` once the person decided.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let dirty = window
                    .state::<AppState>()
                    .engine
                    .state()
                    .project
                    .is_some_and(|p| p.dirty);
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
            ipc::abort_transaction,
            ipc::mcp_status,
            ipc::mcp_set,
            ipc::mcp_new_token,
            ipc::connect_snippets,
            ipc::connect_install,
        ])
        .run(tauri::generate_context!())
        .expect("error while running IDraft");
}
