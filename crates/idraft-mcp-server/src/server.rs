//! The MCP request handler.

use idraft_core::history::Origin;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, Implementation, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    Resource, ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::Value;

use crate::shared::SharedEngine;
use crate::tools::{result_err, result_ok, state_json, tool_for};

pub const STATE_URI: &str = "idraft://project/state";
pub const GUIDE_URI: &str = "idraft://docs/getting-started-for-agents";
const GUIDE: &str = include_str!("../../../docs/agents/getting-started.md");

/// What the server tells agents on connect (also used by `idraft-mcp`).
pub fn instructions() -> String {
    format!(
        "IDraft designs printed circuit boards. Every tool is an IDraft command; \
         each call is one undo step the person can see and undo. Read {GUIDE_URI} first."
    )
}

/// Agent name used when a client does not say who it is.
pub const UNNAMED_AGENT: &str = "agent";

/// Serves the shared engine to one MCP connection.
#[derive(Clone)]
pub struct IdraftServer {
    engine: SharedEngine,
}

impl IdraftServer {
    pub fn new(engine: SharedEngine) -> Self {
        Self { engine }
    }
}

fn agent_name(context: &RequestContext<RoleServer>) -> String {
    context
        .client_info()
        .map(|i| i.name.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| UNNAMED_AGENT.to_string())
}

impl ServerHandler for IdraftServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("idraft", env!("CARGO_PKG_VERSION")))
        .with_instructions(instructions())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let tools = self.engine.commands().iter().map(tool_for).collect();
        Ok(ListToolsResult::with_all_items(tools))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let name = request.name.to_string();
        if !self.engine.commands().iter().any(|c| c.id == name) {
            return Err(McpError::invalid_params(
                format!("unknown tool `{name}`"),
                None,
            ));
        }
        let params = request.arguments.map(Value::Object).unwrap_or(Value::Null);
        let origin = Origin::Agent {
            session: agent_name(&context),
        };
        let result = match self.engine.execute(&name, params, origin) {
            Ok(out) => result_ok(&out, &self.engine.state()),
            Err(e) => result_err(&e),
        };
        Ok(result.into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult::with_all_items(vec![
            Resource::new(STATE_URI, "project-state")
                .with_title("Open project state")
                .with_description("The open project, dirty flag, undo/redo and transaction owner.")
                .with_mime_type("application/json"),
            Resource::new(GUIDE_URI, "getting-started-for-agents")
                .with_title("Getting started for agents")
                .with_description(
                    "How to work with IDraft: tools, undo steps, transactions, errors.",
                )
                .with_mime_type("text/markdown"),
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let contents = match request.uri.as_str() {
            STATE_URI => {
                ResourceContents::text(state_json(&self.engine.state()).to_string(), STATE_URI)
                    .with_mime_type("application/json")
            }
            GUIDE_URI => ResourceContents::text(GUIDE, GUIDE_URI).with_mime_type("text/markdown"),
            other => {
                return Err(McpError::resource_not_found(
                    format!("no resource `{other}`"),
                    None,
                ));
            }
        };
        Ok(ReadResourceResult::new(vec![contents]).into())
    }
}
