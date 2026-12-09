//! Command-line flags handled before the GUI starts.

use crate::selftest;

pub fn version_line() -> String {
    format!("IDraft {}", env!("CARGO_PKG_VERSION"))
}

const HELP: &str = "\
Usage: idraft [OPTIONS]

Options:
  --version    Print the version and exit
  --selftest   Check this installation and exit (0 = ok, 1 = problems)
  --help       Print this help and exit";

/// Handles CLI flags. Returns `Some(exit_code)` when the process should exit,
/// `None` to start the GUI.
pub fn run_cli(args: &[String]) -> Option<i32> {
    let flag = args.iter().skip(1).find(|a| a.starts_with("--"))?;
    attach_console();
    match flag.as_str() {
        "--version" => {
            println!("{}", version_line());
            Some(0)
        }
        "--selftest" => {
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
        "--help" => {
            println!("{HELP}");
            Some(0)
        }
        other => {
            eprintln!("unknown option: {other}\n\n{HELP}");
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
