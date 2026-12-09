//! Component libraries for the window and for `--headless`.

use std::path::Path;
use std::sync::Arc;

use idraft_core::engine::Engine;
use idraft_core::library::LibraryApi;
use idraft_library::Library;

/// The core with the library index kept in `data_dir`. Library folders that
/// changed since the last run are re-indexed in the background.
pub fn engine_with_library(data_dir: &Path) -> Engine {
    let library = Library::open(data_dir);
    if !library.list_sources().is_empty() {
        let _ = library.refresh(None);
    }
    Engine::new().with_library(Arc::new(library))
}
