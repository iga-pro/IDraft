//! IPC commands called by the web UI.

use idraft_core::engine::{CommandInfo, EngineState};
use idraft_core::history::Origin;
use idraft_core::{CoreError, Target};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

use crate::AppState;

#[derive(Clone, Serialize)]
struct StateChanged {
    state: EngineState,
    changed: Vec<Target>,
}

/// Runs a registry command on behalf of the person using the window.
#[tauri::command]
pub fn execute_command(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    params: Value,
) -> Result<Value, CoreError> {
    let mut engine = state.engine.lock().expect("engine lock poisoned");
    let out = engine.execute(&id, params, Origin::Human)?;
    let payload = StateChanged {
        state: engine.state(),
        changed: out.changed,
    };
    drop(engine);
    let _ = app.emit("state-changed", payload);
    Ok(out.result)
}

#[tauri::command]
pub fn list_commands(state: State<'_, AppState>) -> Vec<CommandInfo> {
    state
        .engine
        .lock()
        .expect("engine lock poisoned")
        .commands()
}

#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> EngineState {
    state.engine.lock().expect("engine lock poisoned").state()
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    official: bool,
    package: Option<&'static str>,
    platform: &'static str,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        official: idraft_integrity::is_official_build(),
        package: crate::platform::bundle_package(),
        platform: idraft_integrity::current_platform(),
    }
}

/// Closes the window without asking again (the UI already confirmed).
#[tauri::command]
pub fn confirm_close(window: WebviewWindow) -> Result<(), String> {
    window.destroy().map_err(|e| e.to_string())
}
