use idraft_mcp_server::{DEFAULT_PORT, McpConfig};

#[test]
fn creates_file_with_token_and_restricted_mode() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = McpConfig::load_or_create(dir.path()).unwrap();
    assert!(cfg.enabled);
    assert_eq!(cfg.port, DEFAULT_PORT);
    assert_eq!(DEFAULT_PORT, 7777);
    assert_eq!(cfg.token.len(), 43, "32 bytes in unpadded base64url");
    assert!(
        cfg.token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    );
    let path = dir.path().join("mcp.json");
    let on_disk: McpConfig =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(on_disk, cfg);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn reuses_existing_token() {
    let dir = tempfile::tempdir().unwrap();
    let a = McpConfig::load_or_create(dir.path()).unwrap();
    let b = McpConfig::load_or_create(dir.path()).unwrap();
    assert_eq!(a, b);
}

#[test]
fn tokens_are_random() {
    assert_ne!(McpConfig::new_token(), McpConfig::new_token());
}

#[test]
fn save_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = McpConfig::load_or_create(dir.path()).unwrap();
    cfg.port = 8123;
    cfg.enabled = false;
    cfg.save(dir.path()).unwrap();
    assert_eq!(McpConfig::load_or_create(dir.path()).unwrap(), cfg);
}

#[test]
fn broken_file_is_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mcp.json"), "{not json").unwrap();
    let cfg = McpConfig::load_or_create(dir.path()).unwrap();
    assert_eq!(cfg.port, DEFAULT_PORT);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("mcp.json.broken")).unwrap(),
        "{not json"
    );
}

#[test]
fn missing_dir_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("a/b");
    McpConfig::load_or_create(&nested).unwrap();
    assert!(nested.join("mcp.json").exists());
}

#[test]
fn data_dir_honours_override() {
    let dir = tempfile::tempdir().unwrap();
    // SAFETY: this test binary does not read the variable concurrently
    // elsewhere; it is set before any thread that reads it.
    unsafe { std::env::set_var("IDRAFT_DATA_DIR", dir.path()) };
    assert_eq!(idraft_mcp_server::app_data_dir().unwrap(), dir.path());
    unsafe { std::env::remove_var("IDRAFT_DATA_DIR") };
    let default = idraft_mcp_server::app_data_dir().unwrap();
    assert!(default.ends_with("ru.iga-pro.idraft"), "{default:?}");
}

#[test]
fn appimage_only_when_running_inside_its_mount() {
    use idraft_mcp_server::appimage_of;
    use std::ffi::OsStr;
    use std::path::Path;
    let image = Some(OsStr::new("/home/u/Apps/IDraft.AppImage"));
    let mount = Some(OsStr::new("/tmp/.mount_IDraftXyz"));
    // Inside our own AppImage: launch the image, not the temporary mount.
    assert_eq!(
        appimage_of(
            Path::new("/tmp/.mount_IDraftXyz/usr/bin/idraft"),
            mount,
            image
        ),
        Some(Path::new("/home/u/Apps/IDraft.AppImage").to_path_buf())
    );
    // Started by another AppImage (e.g. an editor) that leaked its variables.
    assert_eq!(
        appimage_of(Path::new("/usr/bin/idraft-mcp"), mount, image),
        None
    );
    assert_eq!(
        appimage_of(
            Path::new("/tmp/.mount_IDraftXyz/usr/bin/idraft"),
            None,
            image
        ),
        None
    );
    assert_eq!(
        appimage_of(
            Path::new("/tmp/.mount_IDraftXyz/usr/bin/idraft"),
            mount,
            None
        ),
        None
    );
    assert_eq!(
        appimage_of(
            Path::new("/tmp/.mount_IDraftXyz/usr/bin/idraft"),
            mount,
            Some(OsStr::new(""))
        ),
        None
    );
}
