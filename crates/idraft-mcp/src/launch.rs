//! Finds IDraft and starts `idraft --headless` when nothing serves the port.

use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use idraft_mcp_server::McpConfig;

/// How long the started IDraft waits without requests before it exits.
const DEFAULT_IDLE_EXIT_SECS: u64 = 600;
/// How long to wait for a started IDraft to open its port.
const START_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error(
        "IDraft is not installed next to idraft-mcp (looked for {0}); reinstall IDraft or set IDRAFT_BIN"
    )]
    NotInstalled(PathBuf),
    #[error("port {0} is used by another program; change the port in IDraft (Settings, AI agents)")]
    PortInUse(u16),
    #[error("MCP is turned off in IDraft (Settings, AI agents); turn it on to connect agents")]
    TurnedOff,
    #[error("IDraft could not start: {0}")]
    Failed(String),
}

/// `IDRAFT_BIN` if set (even empty), else the AppImage this program runs
/// from, else `idraft` next to this program.
pub fn idraft_path() -> PathBuf {
    if let Some(bin) = std::env::var_os("IDRAFT_BIN") {
        return bin.into();
    }
    if let Some(image) = idraft_mcp_server::current_appimage() {
        return image;
    }
    let name = format!("idraft{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(&name)))
        .unwrap_or_else(|| name.into())
}

fn idle_exit_secs() -> u64 {
    std::env::var("IDRAFT_MCP_IDLE_EXIT")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&s| s > 0)
        .unwrap_or(DEFAULT_IDLE_EXIT_SECS)
}

pub fn listening(port: u16) -> bool {
    TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)).is_ok()
}

/// Returns once something listens on `cfg.port`, starting
/// `idraft --headless --idle-exit <secs>` if nothing did.
pub fn ensure_running(cfg: &McpConfig) -> Result<(), LaunchError> {
    if listening(cfg.port) {
        return Ok(());
    }
    let exe = idraft_path();
    if !exe.is_file() {
        return Err(LaunchError::NotInstalled(exe));
    }
    let mut cmd = Command::new(&exe);
    cmd.args(["--headless", "--idle-exit", &idle_exit_secs().to_string()])
        // The agent's stdio pipes must not stay open in the child.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| LaunchError::Failed(format!("{}: {e}", exe.display())))?;
    eprintln!(
        "idraft-mcp: started IDraft in the background ({} --headless)",
        exe.display()
    );

    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if listening(cfg.port) {
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            // Another bridge may have started IDraft first.
            if listening(cfg.port) {
                return Ok(());
            }
            return Err(match status.code() {
                Some(3) => LaunchError::PortInUse(cfg.port),
                Some(4) => LaunchError::TurnedOff,
                _ => LaunchError::Failed(format!("idraft --headless exited with {status}")),
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    Err(LaunchError::Failed(format!(
        "port {} did not open within {} s",
        cfg.port,
        START_TIMEOUT.as_secs()
    )))
}
