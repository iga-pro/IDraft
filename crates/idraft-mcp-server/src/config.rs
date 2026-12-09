//! `mcp.json`: whether the MCP server runs, its port and its token.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

pub const DEFAULT_PORT: u16 = 7777;
/// Same as the desktop app's Tauri identifier, so `idraft-mcp`, headless
/// mode and the window share one `mcp.json`.
pub const APP_IDENTIFIER: &str = "ru.iga-pro.idraft";

/// The app data dir (Tauri's `app_data_dir`): `IDRAFT_DATA_DIR` if set,
/// else `<OS data dir>/ru.iga-pro.idraft`.
pub fn app_data_dir() -> Option<std::path::PathBuf> {
    match std::env::var_os("IDRAFT_DATA_DIR") {
        Some(dir) if !dir.is_empty() => Some(dir.into()),
        _ => dirs::data_dir().map(|d| d.join(APP_IDENTIFIER)),
    }
}
pub const CONFIG_FILE: &str = "mcp.json";

/// Stored in the app data dir next to `settings.json`; read by the window,
/// `idraft --headless` and `idraft-mcp`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpConfig {
    pub enabled: bool,
    pub port: u16,
    pub token: String,
}

impl McpConfig {
    /// 32 random bytes, unpadded base64url (43 characters).
    pub fn new_token() -> String {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("the OS random source is available");
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    }

    fn defaults() -> Self {
        Self {
            enabled: true,
            port: DEFAULT_PORT,
            token: Self::new_token(),
        }
    }

    /// Reads `dir/mcp.json`, creating it with a fresh token if it is missing.
    /// A file that does not parse is renamed to `mcp.json.broken` and replaced.
    pub fn load_or_create(dir: &Path) -> io::Result<Self> {
        let path = dir.join(CONFIG_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(cfg) => return Ok(cfg),
                Err(_) => fs::rename(&path, dir.join(format!("{CONFIG_FILE}.broken")))?,
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let cfg = Self::defaults();
        cfg.save(dir)?;
        Ok(cfg)
    }

    /// Writes atomically; on Unix only the owner can read the file.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{CONFIG_FILE}.tmp"));
        let text = serde_json::to_string_pretty(self).expect("config always serializes");
        {
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, dir.join(CONFIG_FILE))
    }
}

/// The AppImage file this program runs from, given its own path and the
/// `APPDIR` / `APPIMAGE` variables. The image is mounted at a new temporary
/// path on every launch, so anything that starts IDraft later must run the
/// image itself. A program merely started by some other AppImage inherits
/// that image's variables, so they count only when `exe` lies inside `APPDIR`.
pub fn appimage_of(
    exe: &std::path::Path,
    appdir: Option<&std::ffi::OsStr>,
    appimage: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    let appdir = appdir.filter(|d| !d.is_empty())?;
    let appimage = appimage.filter(|i| !i.is_empty())?;
    exe.starts_with(appdir).then(|| PathBuf::from(appimage))
}

/// [`appimage_of`] for this process.
pub fn current_appimage() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    appimage_of(
        &exe,
        std::env::var_os("APPDIR").as_deref(),
        std::env::var_os("APPIMAGE").as_deref(),
    )
}
