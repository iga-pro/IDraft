//! Command-line flags handled before the GUI starts.

use crate::selftest;

pub fn version_line() -> String {
    format!("IDraft {}", env!("CARGO_PKG_VERSION"))
}

pub const HELP: &str = "\
Usage: idraft [OPTIONS]

Options:
  --version            Print the version and exit
  --selftest           Check this installation and exit (0 = ok, 1 = problems)
  --headless           Run only the MCP server for AI agents, without a window
                       (exit codes: 3 = port in use, 4 = MCP turned off in settings)
  --idle-exit <secs>   With --headless: exit after <secs> without requests
  --mcp-stdio          Serve MCP on stdin/stdout for AI clients that start a
                       command (starts IDraft in the background if needed)
  --help               Print this help and exit";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Gui,
    Version,
    Selftest,
    Help,
    Headless { idle_exit: Option<u64> },
    McpStdio,
    Invalid(String),
}

/// Parses the arguments (the first is the program name). Arguments that do
/// not start with `--` are left to the GUI.
pub fn parse(args: &[String]) -> Mode {
    let mut flags = Vec::new();
    let mut idle_exit = None;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--idle-exit" => match it.next().map(|v| v.parse::<u64>()) {
                Some(Ok(secs)) if secs > 0 => idle_exit = Some(secs),
                _ => return Mode::Invalid("--idle-exit needs a number of seconds above 0".into()),
            },
            f if f.starts_with("--") => flags.push(f),
            _ => {}
        }
    }
    match (flags.as_slice(), idle_exit) {
        ([], None) => Mode::Gui,
        (["--headless"], idle_exit) => Mode::Headless { idle_exit },
        (_, Some(_)) if !flags.contains(&"--headless") => {
            Mode::Invalid("--idle-exit only works with --headless".into())
        }
        (["--version"], None) => Mode::Version,
        (["--selftest"], None) => Mode::Selftest,
        (["--help"], None) => Mode::Help,
        (["--mcp-stdio"], None) => Mode::McpStdio,
        ([one], None) => Mode::Invalid(format!("unknown option: {one}")),
        _ => Mode::Invalid(format!("options cannot be combined: {}", flags.join(" "))),
    }
}

/// Handles CLI flags. Returns `Some(exit_code)` when the process should exit,
/// `None` to start the GUI.
pub fn run_cli(args: &[String]) -> Option<i32> {
    let mode = parse(args);
    // stdin/stdout of --mcp-stdio are the client's pipes: keep them.
    if mode != Mode::Gui && mode != Mode::McpStdio {
        attach_console();
    }
    match mode {
        Mode::Gui => None,
        Mode::Version => {
            println!("{}", version_line());
            Some(0)
        }
        Mode::Selftest => {
            println!("{}", version_line());
            let results = selftest::run();
            for r in &results {
                if r.ok {
                    println!("[ok] {}", r.name);
                } else {
                    println!("[fail] {}: {}", r.name, r.detail);
                }
            }
            Some(if results.iter().all(|r| r.ok) { 0 } else { 1 })
        }
        Mode::Help => {
            println!("{HELP}");
            Some(0)
        }
        Mode::Headless { idle_exit } => Some(crate::headless::run(
            idle_exit.map(std::time::Duration::from_secs),
        )),
        Mode::McpStdio => Some(idraft_mcp::run()),
        Mode::Invalid(why) => {
            eprintln!("{why}\n\n{HELP}");
            Some(2)
        }
    }
}

/// Release builds on Windows are GUI-subsystem programs: attach to the parent
/// console so output from `--version` / `--selftest` is visible.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: plain Win32 call without pointers; failure just means no console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}
