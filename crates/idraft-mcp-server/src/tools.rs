//! Registry commands as MCP tools.

use std::sync::Arc;

use idraft_core::CoreError;
use idraft_core::engine::{CommandInfo, CommandKind, EngineState, ExecOutput};
use rmcp::model::{CallToolResult, Tool, ToolAnnotations};
use serde_json::{Value, json};

/// Commands that replace the open project; everything else can be undone.
const REPLACES_PROJECT: [&str; 2] = ["project_new", "project_open"];

/// Commands that download from the internet (gitlab.com).
const REACHES_INTERNET: [&str; 2] = ["library_install_official", "library_fetch_model"];

/// The MCP tool for a registry command: same name, description and
/// parameter schema.
pub fn tool_for(info: &CommandInfo) -> Tool {
    let schema = info.params_schema.as_object().cloned().unwrap_or_default();
    let annotations = if REPLACES_PROJECT.contains(&info.id) {
        ToolAnnotations::new().destructive(true)
    } else if matches!(info.kind, CommandKind::Query | CommandKind::LibraryQuery) {
        ToolAnnotations::new().read_only(true)
    } else if info.id == "library_remove" {
        ToolAnnotations::new()
            .read_only(false)
            .destructive(false)
            .idempotent(true)
    } else {
        ToolAnnotations::new().read_only(false).destructive(false)
    };
    Tool::new(info.id, info.description, Arc::new(schema))
        .with_annotations(annotations.open_world(REACHES_INTERNET.contains(&info.id)))
}

/// A successful call: the command's result plus what changed and the new
/// state, so the agent never has to ask again.
///
/// A result holding a top-level `image` (`{mime, data}`, as screenshots do)
/// becomes an image block; the rest stays structured content.
pub fn result_ok(out: &ExecOutput, state: &EngineState) -> CallToolResult {
    let mut result = out.result.clone();
    let image = take_image(&mut result);
    let mut r = CallToolResult::structured(json!({
        "result": result,
        "changed": out.changed,
        "state": state,
    }));
    if let Some((data, mime)) = image {
        r.content
            .insert(0, rmcp::model::ContentBlock::image(data, mime));
    }
    r
}

/// Removes `image: {mime, data}` from an object result.
fn take_image(result: &mut Value) -> Option<(String, String)> {
    let obj = result.as_object_mut()?;
    let img = obj.get("image")?;
    let data = img.get("data")?.as_str()?.to_string();
    let mime = img.get("mime")?.as_str()?.to_string();
    obj.remove("image");
    Some((data, mime))
}

/// A failed call the agent can read and fix: `{code, message}`.
pub fn result_err(e: &CoreError) -> CallToolResult {
    let mut r = CallToolResult::structured_error(json!({
        "code": e.code.as_str(),
        "message": e.message,
    }));
    r.content = vec![rmcp::model::ContentBlock::text(format!(
        "{}: {}",
        e.code.as_str(),
        e.message
    ))];
    r
}

/// The structured part of a state resource.
pub fn state_json(state: &EngineState) -> Value {
    serde_json::to_value(state).expect("engine state always serializes")
}
