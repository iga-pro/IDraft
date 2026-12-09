// Release builds on Windows have no console window; CLI flags attach to the
// parent console instead (see `cli::run_cli`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = idraft_desktop::cli::run_cli(&args) {
        std::process::exit(code);
    }
    idraft_desktop::run();
}
