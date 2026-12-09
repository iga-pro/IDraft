//! IPC commands called by the web UI.

use idraft_core::CoreError;
use idraft_core::engine::{CommandInfo, EngineState};
use idraft_core::history::Origin;
use serde::Serialize;
use serde_json::Value;
use tauri::{State, WebviewWindow};

use crate::AppState;
use crate::connect::{self, Client, ConnectError, InstallReport};
use crate::mcp::McpStatus;

/// Runs a registry command on behalf of the person using the window. The
/// UI hears about the result through the `state-changed` event.
#[tauri::command]
pub fn execute_command(
    state: State<'_, AppState>,
    id: String,
    params: Value,
) -> Result<Value, CoreError> {
    Ok(state.engine.execute(&id, params, Origin::Human)?.result)
}

#[tauri::command]
pub fn list_commands(state: State<'_, AppState>) -> Vec<CommandInfo> {
    state.engine.commands()
}

#[tauri::command]
pub fn get_state(state: State<'_, AppState>) -> EngineState {
    state.engine.state()
}

/// The "Abort" button on the "agent is in the middle of a step" banner.
#[tauri::command]
pub fn abort_transaction(state: State<'_, AppState>) -> Result<(), CoreError> {
    state.engine.abort_transaction()
}

#[tauri::command]
pub async fn mcp_status(state: State<'_, AppState>) -> Result<McpStatus, ()> {
    Ok(state.mcp.lock().await.status())
}

/// Turns the MCP server on or off and/or moves it to another port.
#[tauri::command]
pub async fn mcp_set(
    state: State<'_, AppState>,
    enabled: bool,
    port: u16,
) -> Result<McpStatus, ()> {
    Ok(state.mcp.lock().await.set(enabled, port).await)
}

/// Makes a new token; agents configured with the old one must reconnect.
#[tauri::command]
pub async fn mcp_new_token(state: State<'_, AppState>) -> Result<McpStatus, ()> {
    Ok(state.mcp.lock().await.new_token().await)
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

/// One client in the "Connect AI" dialog.
#[derive(Serialize)]
pub struct ClientSettings {
    client: Client,
    kind: &'static str,
    text: String,
    /// Where the client keeps these settings, if it has a file.
    target_file: Option<std::path::PathBuf>,
    /// IDraft can write the settings itself (after the person agrees).
    installable: bool,
}

/// Ready-to-copy settings for every supported client, with the current
/// port and token.
#[tauri::command]
pub async fn connect_snippets(state: State<'_, AppState>) -> Result<Vec<ClientSettings>, ()> {
    let status = state.mcp.lock().await.status();
    let launcher = connect::Launcher::current();
    Ok(Client::ALL
        .into_iter()
        .map(|client| {
            let s = connect::snippet(client, status.port, &status.token, &launcher);
            ClientSettings {
                client,
                kind: s.kind,
                text: s.text,
                target_file: connect::config_file(client),
                installable: client.installable(),
            }
        })
        .collect())
}

/// Writes IDraft into the client's config file. The UI asks first.
#[tauri::command]
pub async fn connect_install(
    state: State<'_, AppState>,
    client: Client,
) -> Result<InstallReport, ConnectError> {
    if !client.installable() {
        return Err(ConnectError::Unsupported);
    }
    let file = connect::config_file(client)
        .ok_or_else(|| ConnectError::Io("cannot find the home folder".into()))?;
    let status = state.mcp.lock().await.status();
    connect::install(
        client,
        &file,
        status.port,
        &status.token,
        &connect::Launcher::current(),
    )
}
