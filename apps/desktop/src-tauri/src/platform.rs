//! Facts about this build and installation.

use tauri::utils::config::BundleType;

/// Package format this binary was installed from, as named in `SHA256SUMS.json`.
pub fn bundle_package() -> Option<&'static str> {
    tauri::utils::platform::bundle_type().and_then(package_name)
}

pub fn package_name(b: BundleType) -> Option<&'static str> {
    match b {
        BundleType::Nsis => Some("nsis"),
        BundleType::Msi => Some("msi"),
        BundleType::Deb => Some("deb"),
        BundleType::Rpm => Some("rpm"),
        BundleType::AppImage => Some("appimage"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_type_mapping() {
        assert_eq!(package_name(BundleType::Nsis), Some("nsis"));
        assert_eq!(package_name(BundleType::Msi), Some("msi"));
        assert_eq!(package_name(BundleType::Deb), Some("deb"));
        assert_eq!(package_name(BundleType::Rpm), Some("rpm"));
        assert_eq!(package_name(BundleType::AppImage), Some("appimage"));
        assert_eq!(package_name(BundleType::Dmg), None);
    }

    #[test]
    fn unbundled_test_binary_has_no_package() {
        assert_eq!(bundle_package(), None);
    }
}
