//! Background self check against the official release manifest.

use std::sync::Mutex;
use std::time::Duration;

use idraft_integrity::{MANIFEST_BASE, Verdict, check_self, is_official_build, self_target};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::platform::bundle_package;

pub struct IntegrityState(pub Mutex<Verdict>);

impl Default for IntegrityState {
    fn default() -> Self {
        Self(Mutex::new(Verdict::Unchecked {
            reason: "pending".into(),
        }))
    }
}

/// Runs the self check off the UI thread; stores the verdict and emits
/// `integrity-checked`. Never blocks start-up (10 s network timeout).
pub fn start_check(app: AppHandle) {
    std::thread::spawn(move || {
        let verdict = run_check();
        *app.state::<IntegrityState>()
            .0
            .lock()
            .expect("integrity lock poisoned") = verdict.clone();
        let _ = app.emit("integrity-checked", verdict);
    });
}

fn run_check() -> Verdict {
    if !is_official_build() {
        return Verdict::Unofficial;
    }
    match self_target(bundle_package()) {
        Ok(target) => check_self(
            MANIFEST_BASE,
            env!("CARGO_PKG_VERSION"),
            true,
            &target,
            Duration::from_secs(10),
        ),
        Err(e) => Verdict::Unchecked {
            reason: format!("cannot locate own file: {e}"),
        },
    }
}

#[tauri::command]
pub fn integrity_status(state: State<'_, IntegrityState>) -> Verdict {
    state.0.lock().expect("integrity lock poisoned").clone()
}
