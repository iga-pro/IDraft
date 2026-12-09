//! `idraft-mcp`: lets stdio-only MCP clients use IDraft. It reads the same
//! `mcp.json` as the app, starts `idraft --headless` if IDraft is not
//! running, and forwards every request to it.

mod bridge;
mod launch;

use std::process::ExitCode;

use idraft_mcp_server::{McpConfig, app_data_dir};

fn main() -> ExitCode {
    let Some(dir) = app_data_dir() else {
        eprintln!("idraft-mcp: cannot find the app data folder; set IDRAFT_DATA_DIR");
        return ExitCode::FAILURE;
    };
    let cfg = match McpConfig::load_or_create(&dir) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!(
                "idraft-mcp: cannot read {}: {e}",
                dir.join(idraft_mcp_server::CONFIG_FILE).display()
            );
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("idraft-mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(bridge::run(cfg)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("idraft-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}
