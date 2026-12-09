//! KiCad installations on this computer, offered as ready-made libraries.

use std::path::PathBuf;

/// `share/kicad` folders of installed KiCad versions.
pub fn kicad_installs() -> Vec<PathBuf> {
    kicad_installs_in(&candidates())
}

/// The folders among `roots` that hold KiCad `symbols` or `footprints`.
pub fn kicad_installs_in(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| r.join("symbols").is_dir() || r.join("footprints").is_dir())
        .cloned()
        .collect()
}

fn candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432"] {
            let Some(pf) = std::env::var_os(var) else {
                continue;
            };
            let kicad = PathBuf::from(pf).join("KiCad");
            let Ok(versions) = std::fs::read_dir(&kicad) else {
                continue;
            };
            let mut found: Vec<PathBuf> = versions
                .filter_map(|e| e.ok().map(|e| e.path().join("share").join("kicad")))
                .collect();
            found.sort();
            // Newest version first.
            found.reverse();
            out.extend(found);
        }
    } else if cfg!(target_os = "macos") {
        out.push("/Applications/KiCad/KiCad.app/Contents/SharedSupport".into());
    } else {
        out.extend(
            [
                "/usr/share/kicad",
                "/usr/local/share/kicad",
                "/var/lib/flatpak/app/org.kicad.KiCad/current/active/files/share/kicad",
            ]
            .map(PathBuf::from),
        );
    }
    out.dedup();
    out
}
