//! Lets core commands such as `view_highlight` reach the window.

use std::sync::OnceLock;

use idraft_core::engine::Viewer;
use idraft_core::model::EntityId;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// The window as seen by the core. It is created before Tauri starts, so the
/// app handle is filled in from `setup`.
#[derive(Default)]
pub struct WindowViewer {
    app: OnceLock<AppHandle>,
}

#[derive(Serialize, Clone)]
struct Highlight<'a> {
    ids: &'a [EntityId],
    seconds: u32,
}

impl WindowViewer {
    pub fn attach(&self, app: AppHandle) {
        let _ = self.app.set(app);
    }
}

impl Viewer for WindowViewer {
    fn highlight(&self, ids: &[EntityId], seconds: u32) -> bool {
        let Some(app) = self.app.get() else {
            return false;
        };
        if app.get_webview_window("main").is_none() {
            return false;
        }
        app.emit("highlight", Highlight { ids, seconds }).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_window_yet_means_not_shown() {
        let v = WindowViewer::default();
        assert!(!v.highlight(&[], 5));
    }
}
