use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::manifest::{FileKind, Manifest, manifest_url};

/// Outcome of the self check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Verdict {
    /// Hash matches the official release.
    Verified,
    /// Hash differs from every official file for this platform/package.
    Mismatch { actual: String },
    /// The official release for this version does not exist.
    UnknownVersion,
    /// Could not check (offline, timeout, unreadable file...). Try again later.
    Unchecked { reason: String },
    /// Built outside the official release pipeline: not checked.
    Unofficial,
}

/// The file whose hash identifies this installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfTarget {
    pub package: Option<String>,
    pub kind: FileKind,
    pub path: PathBuf,
}

pub fn sha256_bytes(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn current_platform() -> &'static str {
    concat!(env!("IDRAFT_TARGET_OS"), "-", env!("IDRAFT_TARGET_ARCH"))
}

/// True only for builds made by the release workflow.
pub fn is_official_build() -> bool {
    option_env!("IDRAFT_OFFICIAL_BUILD") == Some("1")
}

/// Determines which file identifies this installation.
pub fn self_target(bundle: Option<&str>) -> std::io::Result<SelfTarget> {
    Ok(self_target_from(
        std::env::var_os("APPIMAGE"),
        std::env::current_exe()?,
        bundle,
    ))
}

/// Pure version of [`self_target`] for testing.
pub fn self_target_from(
    appimage: Option<OsString>,
    exe: PathBuf,
    bundle: Option<&str>,
) -> SelfTarget {
    match appimage {
        Some(p) if !p.is_empty() => SelfTarget {
            package: Some("appimage".into()),
            kind: FileKind::Package,
            path: p.into(),
        },
        _ => SelfTarget {
            package: bundle.map(str::to_string),
            kind: FileKind::Binary,
            path: exe,
        },
    }
}

/// Compares `actual` with the manifest entries that may describe `target`.
pub fn verify(
    m: &Manifest,
    version: &str,
    platform: &str,
    target: &SelfTarget,
    actual: &str,
) -> Verdict {
    let actual = actual.to_ascii_lowercase();
    // An installed binary must match the entry of the same file name, so one
    // official binary cannot stand in for another.
    let name = target.path.file_name().map(|n| n.to_string_lossy());
    let matches = m.version == version
        && m.files.iter().any(|f| {
            f.platform == platform
                && f.kind == target.kind
                && target.package.as_ref().is_none_or(|p| *p == f.package)
                && (f.kind == FileKind::Package || name.as_deref() == Some(f.name.as_str()))
                && f.sha256.eq_ignore_ascii_case(&actual)
        });
    if matches {
        Verdict::Verified
    } else {
        Verdict::Mismatch { actual }
    }
}

/// The `idraft-mcp` bridge installed next to the main binary. `None` for an
/// AppImage: it is checked as one file, the bridge inside it included.
pub fn sidecar_target(main: &SelfTarget) -> Option<SelfTarget> {
    if main.kind != FileKind::Binary {
        return None;
    }
    let name = format!("idraft-mcp{}", std::env::consts::EXE_SUFFIX);
    Some(SelfTarget {
        package: main.package.clone(),
        kind: FileKind::Binary,
        path: main.path.with_file_name(name),
    })
}

/// Verifies several installed files; `None` means the file is missing.
/// The first file that is not verified decides the verdict.
pub fn verify_all(
    m: &Manifest,
    version: &str,
    platform: &str,
    files: &[(SelfTarget, Option<String>)],
) -> Verdict {
    for (target, actual) in files {
        let verdict = match actual {
            Some(actual) => verify(m, version, platform, target, actual),
            None => Verdict::Mismatch {
                actual: format!("{} is missing", target.path.display()),
            },
        };
        if verdict != Verdict::Verified {
            return verdict;
        }
    }
    Verdict::Verified
}

/// Downloads a manifest. `Ok(None)` means the release does not exist (HTTP 404).
pub fn fetch_manifest(url: &str, timeout: Duration) -> Result<Option<Manifest>, String> {
    // The OS trust store, not a bundled one: antivirus HTTPS scanning and
    // corporate proxies install their own root certificates there.
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .user_agent(concat!("IDraft/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    match agent.get(url).call() {
        Ok(mut resp) => {
            let body = resp
                .body_mut()
                .with_config()
                .limit(1 << 20)
                .read_to_string()
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&body)
                .map(Some)
                .map_err(|e| format!("bad manifest: {e}"))
        }
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Full self check: hash own file, fetch the manifest, compare.
pub fn check_self(
    base: &str,
    version: &str,
    official: bool,
    target: &SelfTarget,
    timeout: Duration,
) -> Verdict {
    if !official {
        return Verdict::Unofficial;
    }
    let actual = match sha256_file(&target.path) {
        Ok(h) => h,
        Err(e) => {
            return Verdict::Unchecked {
                reason: format!("cannot read own file: {e}"),
            };
        }
    };
    let mut files = vec![(target.clone(), Some(actual))];
    if let Some(sidecar) = sidecar_target(target) {
        let hash = match sha256_file(&sidecar.path) {
            Ok(h) => Some(h),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Verdict::Unchecked {
                    reason: format!("cannot read {}: {e}", sidecar.path.display()),
                };
            }
        };
        files.push((sidecar, hash));
    }
    match fetch_manifest(&manifest_url(base, version), timeout) {
        Ok(Some(m)) => verify_all(&m, version, current_platform(), &files),
        Ok(None) => Verdict::UnknownVersion,
        Err(reason) => Verdict::Unchecked { reason },
    }
}

/// Checks downloaded update bytes against the new release's manifest.
pub fn verify_update(m: &Manifest, platform: &str, package: &str, bytes: &[u8]) -> bool {
    let actual = sha256_bytes(bytes);
    m.files.iter().any(|f| {
        f.platform == platform
            && f.package == package
            && f.kind == FileKind::Package
            && f.sha256.eq_ignore_ascii_case(&actual)
    })
}
