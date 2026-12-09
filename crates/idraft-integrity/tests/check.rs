use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use idraft_integrity::*;

const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn entry(platform: &str, package: &str, kind: FileKind, sha: &str) -> ManifestFile {
    ManifestFile {
        platform: platform.into(),
        package: package.into(),
        kind,
        name: "idraft".into(),
        sha256: sha.into(),
    }
}

fn manifest() -> Manifest {
    Manifest {
        version: "0.0.1".into(),
        files: vec![
            entry("linux-x86_64", "deb", FileKind::Binary, "aa"),
            entry("linux-x86_64", "rpm", FileKind::Binary, "bb"),
            entry("linux-x86_64", "appimage", FileKind::Package, "cc"),
            entry("windows-x86_64", "nsis", FileKind::Binary, "dd"),
            entry("windows-x86_64", "nsis", FileKind::Package, "ee"),
        ],
    }
}

fn binary(package: Option<&str>) -> SelfTarget {
    SelfTarget {
        package: package.map(Into::into),
        kind: FileKind::Binary,
        path: PathBuf::from("idraft"),
    }
}

/// Serves `responses` one connection at a time; returns the base URL.
fn serve(responses: Vec<Option<String>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for resp in responses {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            match resp {
                Some(r) => {
                    let _ = s.write_all(r.as_bytes());
                }
                None => std::thread::sleep(Duration::from_secs(5)),
            }
        }
    });
    format!("http://{addr}")
}

fn http(status: &str, body: &str) -> Option<String> {
    Some(format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ))
}

#[test]
fn sha256_of_known_bytes() {
    assert_eq!(sha256_bytes(b"abc"), ABC);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    std::fs::write(&p, b"abc").unwrap();
    assert_eq!(sha256_file(&p).unwrap(), ABC);
}

#[test]
fn manifest_url_format() {
    assert_eq!(
        manifest_url(MANIFEST_BASE, "0.0.1"),
        "https://github.com/iga-pro/IDraft/releases/download/v0.0.1/SHA256SUMS.json"
    );
}

#[test]
fn manifest_json_shape() {
    let m: Manifest = serde_json::from_str(
        r#"{"version":"0.0.1","files":[{"platform":"linux-x86_64","package":"deb","kind":"binary","name":"idraft","sha256":"aa"}]}"#,
    )
    .unwrap();
    assert_eq!(m.files[0].kind, FileKind::Binary);
}

#[test]
fn verify_match() {
    let v = verify(
        &manifest(),
        "0.0.1",
        "linux-x86_64",
        &binary(Some("deb")),
        "aa",
    );
    assert_eq!(v, Verdict::Verified);
}

#[test]
fn verify_is_case_insensitive_for_hex() {
    let v = verify(
        &manifest(),
        "0.0.1",
        "linux-x86_64",
        &binary(Some("deb")),
        "AA",
    );
    assert_eq!(v, Verdict::Verified);
}

#[test]
fn verify_mismatch() {
    let v = verify(
        &manifest(),
        "0.0.1",
        "linux-x86_64",
        &binary(Some("deb")),
        "zz",
    );
    assert_eq!(
        v,
        Verdict::Mismatch {
            actual: "zz".into()
        }
    );
}

#[test]
fn verify_respects_package() {
    // rpm's hash must not validate a deb install
    let v = verify(
        &manifest(),
        "0.0.1",
        "linux-x86_64",
        &binary(Some("deb")),
        "bb",
    );
    assert!(matches!(v, Verdict::Mismatch { .. }));
    // nor another platform's hash
    let v = verify(
        &manifest(),
        "0.0.1",
        "linux-x86_64",
        &binary(Some("deb")),
        "dd",
    );
    assert!(matches!(v, Verdict::Mismatch { .. }));
}

#[test]
fn verify_unknown_bundle_matches_any_binary() {
    let v = verify(&manifest(), "0.0.1", "linux-x86_64", &binary(None), "bb");
    assert_eq!(v, Verdict::Verified);
    // but never a package hash
    let v = verify(&manifest(), "0.0.1", "linux-x86_64", &binary(None), "cc");
    assert!(matches!(v, Verdict::Mismatch { .. }));
}

#[test]
fn verify_wrong_manifest_version_is_mismatch() {
    let v = verify(
        &manifest(),
        "0.0.2",
        "linux-x86_64",
        &binary(Some("deb")),
        "aa",
    );
    assert!(matches!(v, Verdict::Mismatch { .. }));
}

#[test]
fn fetch_ok_parses_manifest() {
    let body = serde_json::to_string(&manifest()).unwrap();
    let base = serve(vec![http("200 OK", &body)]);
    let m = fetch_manifest(&format!("{base}/m.json"), Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert_eq!(m, manifest());
}

#[test]
fn fetch_404_is_unknown_version() {
    let base = serve(vec![http("404 Not Found", "nope")]);
    assert_eq!(
        fetch_manifest(&format!("{base}/m.json"), Duration::from_secs(5)),
        Ok(None)
    );
}

#[test]
fn fetch_500_is_error() {
    let base = serve(vec![http("500 Internal Server Error", "")]);
    assert!(fetch_manifest(&format!("{base}/m.json"), Duration::from_secs(5)).is_err());
}

#[test]
fn fetch_timeout_is_error_quickly() {
    let base = serve(vec![None]);
    let start = Instant::now();
    let r = fetch_manifest(&format!("{base}/m.json"), Duration::from_millis(300));
    assert!(r.is_err());
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn fetch_garbage_is_error() {
    let base = serve(vec![http("200 OK", "<html>not json</html>")]);
    assert!(fetch_manifest(&format!("{base}/m.json"), Duration::from_secs(5)).is_err());
}

#[test]
fn check_self_outcomes() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("idraft");
    std::fs::write(&exe, b"abc").unwrap();
    let sidecar = format!("idraft-mcp{}", std::env::consts::EXE_SUFFIX);
    std::fs::write(dir.path().join(&sidecar), b"abc").unwrap();
    let target = SelfTarget {
        package: Some("deb".into()),
        kind: FileKind::Binary,
        path: exe,
    };

    // unofficial: no network at all (base is unroutable on purpose)
    let v = check_self(
        "http://127.0.0.1:1",
        "0.0.1",
        false,
        &target,
        Duration::from_secs(1),
    );
    assert_eq!(v, Verdict::Unofficial);

    // check_self compares against the platform it runs on (Windows in CI too).
    let mut m = manifest();
    m.files[0].platform = current_platform().into();
    m.files[0].sha256 = ABC.into();
    m.files
        .push(named(current_platform(), "deb", &sidecar, ABC));
    let body = serde_json::to_string(&m).unwrap();
    let base = serve(vec![http("200 OK", &body), http("404 Not Found", ""), None]);
    assert_eq!(
        check_self(&base, "0.0.1", true, &target, Duration::from_secs(5)),
        Verdict::Verified
    );
    assert_eq!(
        check_self(&base, "0.0.1", true, &target, Duration::from_secs(5)),
        Verdict::UnknownVersion
    );
    assert!(matches!(
        check_self(&base, "0.0.1", true, &target, Duration::from_millis(300)),
        Verdict::Unchecked { .. }
    ));
}

#[test]
fn check_self_unreadable_file_is_unchecked() {
    let target = binary(Some("deb"));
    let base = serve(vec![]);
    let v = check_self(&base, "0.0.1", true, &target, Duration::from_secs(1));
    assert!(matches!(v, Verdict::Unchecked { .. }));
}

#[test]
fn verify_update_accepts_only_matching_package() {
    let mut m = manifest();
    m.files[4].sha256 = ABC.into(); // windows nsis package
    assert!(verify_update(&m, "windows-x86_64", "nsis", b"abc"));
    assert!(!verify_update(&m, "windows-x86_64", "nsis", b"abd"));
    assert!(!verify_update(&m, "windows-x86_64", "msi", b"abc"));
    assert!(!verify_update(&m, "linux-x86_64", "nsis", b"abc"));
}

#[test]
fn appimage_env_selects_appimage_target() {
    let t = self_target_from(
        Some("/opt/IDraft.AppImage".into()),
        PathBuf::from("/tmp/x/idraft"),
        None,
    );
    assert_eq!(t.package.as_deref(), Some("appimage"));
    assert_eq!(t.kind, FileKind::Package);
    assert_eq!(t.path, PathBuf::from("/opt/IDraft.AppImage"));

    let t = self_target_from(None, PathBuf::from("/usr/bin/idraft"), Some("deb"));
    assert_eq!(t.package.as_deref(), Some("deb"));
    assert_eq!(t.kind, FileKind::Binary);
    assert_eq!(t.path, PathBuf::from("/usr/bin/idraft"));

    // empty APPIMAGE is ignored
    let t = self_target_from(Some("".into()), PathBuf::from("/usr/bin/idraft"), None);
    assert_eq!(t.kind, FileKind::Binary);
}

#[test]
fn platform_string() {
    let p = current_platform();
    assert!(p.contains('-'), "{p}");
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    assert_eq!(p, "linux-x86_64");
}

#[test]
fn not_official_in_tests() {
    assert!(!is_official_build());
}

fn named(platform: &str, package: &str, name: &str, sha: &str) -> ManifestFile {
    ManifestFile {
        name: name.into(),
        ..entry(platform, package, FileKind::Binary, sha)
    }
}

fn with_sidecar() -> Manifest {
    let mut m = manifest();
    // sidecar_target names the bridge for the OS running the test.
    let bridge = format!("idraft-mcp{}", std::env::consts::EXE_SUFFIX);
    m.files.push(named("linux-x86_64", "deb", &bridge, "ff"));
    m
}

fn installed() -> (SelfTarget, SelfTarget) {
    let main = SelfTarget {
        package: Some("deb".into()),
        kind: FileKind::Binary,
        path: PathBuf::from("/usr/bin/idraft"),
    };
    let sidecar = sidecar_target(&main).expect("a binary install has a sidecar");
    (main, sidecar)
}

#[test]
fn sidecar_sits_next_to_the_binary() {
    let (_, sidecar) = installed();
    assert_eq!(
        sidecar.path,
        PathBuf::from(format!(
            "/usr/bin/idraft-mcp{}",
            std::env::consts::EXE_SUFFIX
        ))
    );
    assert_eq!(sidecar.package.as_deref(), Some("deb"));
    // An AppImage is checked as one file: the sidecar is inside it.
    let appimage = self_target_from(Some("/a/IDraft.AppImage".into()), PathBuf::from("x"), None);
    assert_eq!(sidecar_target(&appimage), None);
}

#[test]
fn sidecar_ok_is_verified() {
    let (main, sidecar) = installed();
    let v = verify_all(
        &with_sidecar(),
        "0.0.1",
        "linux-x86_64",
        &[(main, Some("aa".into())), (sidecar, Some("ff".into()))],
    );
    assert_eq!(v, Verdict::Verified);
}

#[test]
fn sidecar_mismatch_is_mismatch() {
    let (main, sidecar) = installed();
    let v = verify_all(
        &with_sidecar(),
        "0.0.1",
        "linux-x86_64",
        &[(main, Some("aa".into())), (sidecar, Some("00".into()))],
    );
    assert_eq!(
        v,
        Verdict::Mismatch {
            actual: "00".into()
        }
    );
}

#[test]
fn sidecar_missing_is_mismatch() {
    let (main, sidecar) = installed();
    let v = verify_all(
        &with_sidecar(),
        "0.0.1",
        "linux-x86_64",
        &[(main, Some("aa".into())), (sidecar, None)],
    );
    assert!(matches!(v, Verdict::Mismatch { .. }), "{v:?}");
}

#[test]
fn sidecar_hash_does_not_verify_the_main_binary() {
    // Replacing idraft with a copy of the official idraft-mcp must not pass.
    let (main, _) = installed();
    let v = verify(&with_sidecar(), "0.0.1", "linux-x86_64", &main, "ff");
    assert!(matches!(v, Verdict::Mismatch { .. }), "{v:?}");
}
