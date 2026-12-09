use serde::{Deserialize, Serialize};

/// Where official releases live.
pub const MANIFEST_BASE: &str = "https://github.com/iga-pro/IDraft/releases/download";

/// Contents of `SHA256SUMS.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub files: Vec<ManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    /// `windows-x86_64`, `linux-x86_64`, ...
    pub platform: String,
    /// `nsis`, `msi`, `deb`, `rpm` or `appimage`.
    pub package: String,
    pub kind: FileKind,
    pub name: String,
    /// Lowercase hex.
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// The installed executable.
    Binary,
    /// The downloadable package / installer itself.
    Package,
}

pub fn manifest_url(base: &str, version: &str) -> String {
    format!("{base}/v{version}/SHA256SUMS.json")
}
