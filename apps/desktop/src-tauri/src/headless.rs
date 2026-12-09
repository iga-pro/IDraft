//! `idraft --headless`: the core and the MCP server, without Tauri.

use std::time::Duration;

use idraft_mcp_server::{McpConfig, ServeError, SharedEngine, app_data_dir, serve_handing_over};

/// How often the idle timer is checked.
const IDLE_POLL: Duration = Duration::from_millis(500);

/// Serves MCP until Ctrl+C / SIGTERM, or until `idle_exit` passes without
/// requests. Returns the process exit code.
pub fn run(idle_exit: Option<Duration>) -> i32 {
    let Some(dir) = app_data_dir() else {
        eprintln!("cannot find the app data folder; set IDRAFT_DATA_DIR");
        return 1;
    };
    let cfg = match McpConfig::load_or_create(&dir) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("cannot read the MCP settings in {}: {e}", dir.display());
            return 1;
        }
    };
    if !cfg.enabled {
        eprintln!("MCP is turned off in IDraft settings (AI agents); turn it on to use --headless");
        return 4;
    }
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("cannot start: {e}");
            return 1;
        }
    };
    runtime.block_on(serve_until_stopped(cfg, &dir, idle_exit))
}

async fn serve_until_stopped(
    cfg: McpConfig,
    data_dir: &std::path::Path,
    idle_exit: Option<Duration>,
) -> i32 {
    let engine = SharedEngine::new(crate::libraries::engine_with_library(data_dir));
    let handle = match serve_handing_over(engine.clone(), &cfg).await {
        Ok(handle) => handle,
        Err(e @ ServeError::PortInUse(_)) => {
            eprintln!("{e}");
            return 3;
        }
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let watchdog = engine.spawn_watchdog();
    eprintln!(
        "IDraft MCP listening on http://127.0.0.1:{}/mcp",
        handle.port
    );

    // Stops when idle (if asked) or once the IDraft window took the project.
    let idle = async {
        loop {
            tokio::time::sleep(IDLE_POLL).await;
            if handle.handed_over() {
                eprintln!("IDraft window took over the project; exiting");
                break;
            }
            if idle_exit.is_some_and(|limit| handle.idle_for() >= limit) {
                break;
            }
        }
    };
    tokio::select! {
        _ = idle => {}
        _ = stop_signal() => {}
    }
    watchdog.abort();
    handle.shutdown().await;
    0
}

#[cfg(unix)]
async fn stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

#[cfg(not(unix))]
async fn stop_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
