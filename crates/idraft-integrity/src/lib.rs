//! Self-integrity check for official IDraft builds.
//!
//! Official builds compare the SHA-256 of their own executable (or AppImage)
//! with `SHA256SUMS.json` published in the GitHub release of the same
//! version. This catches corrupted and repackaged builds; it cannot stop
//! someone who removes the check from the program itself.

mod check;
mod manifest;

pub use check::{
    SelfTarget, Verdict, check_self, current_platform, fetch_manifest, is_official_build,
    self_target, self_target_from, sha256_bytes, sha256_file, sidecar_target, verify, verify_all,
    verify_update,
};
pub use manifest::{FileKind, MANIFEST_BASE, Manifest, ManifestFile, manifest_url};
