//! Auto-update: an update is installed only if the updater plugin verified its
//! signature AND its sha256 is listed in the new release's SHA256SUMS.json.

use std::sync::Mutex;
use std::time::Duration;

use idraft_integrity::{MANIFEST_BASE, Manifest, fetch_manifest, manifest_url, verify_update};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::platform::bundle_package;

/// Why a downloaded update was not installed. `code()` is translated in the UI
/// as `update.errors.<code>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateRefusal {
    ManifestUnavailable,
    UnsupportedPackage,
    HashMismatch,
}

impl UpdateRefusal {
    pub fn code(self) -> &'static str {
        match self {
            UpdateRefusal::ManifestUnavailable => "manifest_unavailable",
            UpdateRefusal::UnsupportedPackage => "unsupported_package",
            UpdateRefusal::HashMismatch => "hash_mismatch",
        }
    }
}

/// Package formats that can replace themselves. `.deb`/`.rpm` are updated by
/// the person through their package manager (we show the release page).
pub fn can_auto_install(package: Option<&str>) -> bool {
    matches!(package, Some("nsis" | "msi" | "appimage"))
}

/// The sha256 half of the update check (the signature half is done by the
/// updater plugin while downloading).
pub fn decide_install(
    manifest: Option<&Manifest>,
    platform: &str,
    package: Option<&str>,
    bytes: &[u8],
) -> Result<(), UpdateRefusal> {
    let package = match package {
        Some(p) if can_auto_install(Some(p)) => p,
        _ => return Err(UpdateRefusal::UnsupportedPackage),
    };
    let manifest = manifest.ok_or(UpdateRefusal::ManifestUnavailable)?;
    if verify_update(manifest, platform, package, bytes) {
        Ok(())
    } else {
        Err(UpdateRefusal::HashMismatch)
    }
}

/// The update found by the last `update_check`, kept for `update_install`.
#[derive(Default)]
pub struct PendingUpdate(pub Mutex<Option<Update>>);

#[derive(Serialize)]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
    can_auto_install: bool,
    release_url: String,
}

fn release_url(version: &str) -> String {
    format!("https://github.com/iga-pro/IDraft/releases/tag/v{version}")
}

/// Looks for a newer official release. Unofficial builds never update.
#[tauri::command]
pub async fn update_check(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<Option<UpdateInfo>, String> {
    if !idraft_integrity::is_official_build() {
        return Ok(None);
    }
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
        can_auto_install: can_auto_install(bundle_package()),
        release_url: release_url(&u.version),
    });
    *pending.0.lock().expect("update lock poisoned") = update;
    Ok(info)
}

/// Downloads (signature checked by the plugin), checks sha256 against the new
/// release's manifest, installs and restarts. Errors are `update.errors.<code>`.
#[tauri::command]
pub async fn update_install(
    app: AppHandle,
    pending: State<'_, PendingUpdate>,
) -> Result<(), String> {
    let update = pending
        .0
        .lock()
        .expect("update lock poisoned")
        .clone()
        .ok_or("no_update")?;
    let package = bundle_package();
    if !can_auto_install(package) {
        return Err(UpdateRefusal::UnsupportedPackage.code().into());
    }
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|e| match e {
            tauri_plugin_updater::Error::Minisign(_)
            | tauri_plugin_updater::Error::SignatureUtf8(_) => "signature".to_string(),
            _ => "download_failed".to_string(),
        })?;
    let url = manifest_url(MANIFEST_BASE, &update.version);
    let manifest =
        tauri::async_runtime::spawn_blocking(move || fetch_manifest(&url, Duration::from_secs(15)))
            .await
            .map_err(|e| e.to_string())?
            .ok()
            .flatten();
    decide_install(
        manifest.as_ref(),
        idraft_integrity::current_platform(),
        package,
        &bytes,
    )
    .map_err(|r| r.code().to_string())?;
    update
        .install(bytes)
        .map_err(|_| "install_failed".to_string())?;
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;
    use idraft_integrity::{FileKind, Manifest, ManifestFile, sha256_bytes};

    fn manifest(sha: &str) -> Manifest {
        Manifest {
            version: "0.0.2".into(),
            files: vec![ManifestFile {
                platform: "windows-x86_64".into(),
                package: "nsis".into(),
                kind: FileKind::Package,
                name: "IDraft-Setup-0.0.2.exe".into(),
                sha256: sha.into(),
            }],
        }
    }

    #[test]
    fn install_allowed_when_hash_listed() {
        let bytes = b"installer bytes";
        let m = manifest(&sha256_bytes(bytes));
        assert_eq!(
            decide_install(Some(&m), "windows-x86_64", Some("nsis"), bytes),
            Ok(())
        );
    }

    #[test]
    fn install_refused_when_hash_mismatch() {
        let m = manifest(&sha256_bytes(b"official"));
        assert_eq!(
            decide_install(Some(&m), "windows-x86_64", Some("nsis"), b"tampered"),
            Err(UpdateRefusal::HashMismatch)
        );
    }

    #[test]
    fn install_refused_for_other_package_or_platform() {
        let bytes = b"installer bytes";
        let m = manifest(&sha256_bytes(bytes));
        assert_eq!(
            decide_install(Some(&m), "windows-x86_64", Some("msi"), bytes),
            Err(UpdateRefusal::HashMismatch)
        );
        assert_eq!(
            decide_install(Some(&m), "linux-x86_64", Some("nsis"), bytes),
            Err(UpdateRefusal::HashMismatch)
        );
    }

    #[test]
    fn install_refused_without_manifest() {
        assert_eq!(
            decide_install(None, "windows-x86_64", Some("nsis"), b"x"),
            Err(UpdateRefusal::ManifestUnavailable)
        );
    }

    #[test]
    fn install_refused_for_packages_that_cannot_self_update() {
        let m = manifest("00");
        for p in [None, Some("deb"), Some("rpm")] {
            assert_eq!(
                decide_install(Some(&m), "linux-x86_64", p, b"x"),
                Err(UpdateRefusal::UnsupportedPackage)
            );
        }
    }

    #[test]
    fn auto_install_packages() {
        assert!(can_auto_install(Some("nsis")));
        assert!(can_auto_install(Some("msi")));
        assert!(can_auto_install(Some("appimage")));
        assert!(!can_auto_install(Some("deb")));
        assert!(!can_auto_install(Some("rpm")));
        assert!(!can_auto_install(None));
    }

    #[test]
    fn refusal_codes_are_stable() {
        assert_eq!(UpdateRefusal::HashMismatch.code(), "hash_mismatch");
        assert_eq!(
            UpdateRefusal::ManifestUnavailable.code(),
            "manifest_unavailable"
        );
        assert_eq!(
            UpdateRefusal::UnsupportedPackage.code(),
            "unsupported_package"
        );
    }
}
