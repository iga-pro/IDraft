//! The `idraft-mcp` bridge lets stdio-only MCP clients use IDraft. It reads
//! the same `mcp.json` as the app, starts `idraft --headless` if IDraft is
//! not running, and forwards every request to it. Also run by
//! `idraft --mcp-stdio`, which is what an AppImage install points clients at.

mod bridge;
mod launch;

use idraft_mcp_server::{McpConfig, app_data_dir};

/// Serves MCP on stdin/stdout until the client hangs up. Returns the
/// process exit code: 0 when the client hung up, 1 on errors (printed).
pub fn run() -> i32 {
    let Some(dir) = app_data_dir() else {
        eprintln!("idraft-mcp: cannot find the app data folder; set IDRAFT_DATA_DIR");
        return 1;
    };
    let cfg = match McpConfig::load_or_create(&dir) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!(
                "idraft-mcp: cannot read {}: {e}",
                dir.join(idraft_mcp_server::CONFIG_FILE).display()
            );
            return 1;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("idraft-mcp: {e}");
            return 1;
        }
    };
    match runtime.block_on(bridge::run(dir, cfg)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("idraft-mcp: {e}");
            1
        }
    }
}
