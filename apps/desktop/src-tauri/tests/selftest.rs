use idraft_desktop::{cli, selftest};

#[test]
fn selftest_all_checks_pass() {
    let results = selftest::run();
    let names: Vec<_> = results.iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        [
            "registry",
            "translations",
            "roundtrip",
            "libraries",
            "self_hash"
        ]
    );
    for r in &results {
        assert!(r.ok, "{} failed: {}", r.name, r.detail);
    }
}

#[test]
fn translation_check_reports_missing_keys() {
    let ids = ["project_new", "definitely_missing_command"];
    let missing = selftest::missing_translations(&ids);
    assert_eq!(
        missing,
        [
            "en: commands.definitely_missing_command",
            "ru: commands.definitely_missing_command",
            "zh-CN: commands.definitely_missing_command",
        ]
    );
}

#[test]
fn cli_version_prints_version() {
    let args = ["idraft".to_string(), "--version".to_string()];
    assert_eq!(cli::run_cli(&args), Some(0));
    assert_eq!(
        cli::version_line(),
        format!("IDraft {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn cli_selftest_exit_code_zero() {
    let args = ["idraft".to_string(), "--selftest".to_string()];
    assert_eq!(cli::run_cli(&args), Some(0));
}

#[test]
fn cli_no_flags_starts_gui() {
    assert_eq!(cli::run_cli(&["idraft".to_string()]), None);
    // A file path (future "open with") is not a CLI flag either.
    assert_eq!(
        cli::run_cli(&["idraft".to_string(), "board.idraft".to_string()]),
        None
    );
}

#[test]
fn cli_unknown_flag_is_error() {
    let args = ["idraft".to_string(), "--bogus".to_string()];
    assert_eq!(cli::run_cli(&args), Some(2));
}

#[test]
fn error_translation_check_reports_missing_codes() {
    let missing = selftest::missing_error_translations(&["io", "definitely_missing_code"]);
    assert_eq!(
        missing,
        [
            "en: errors.definitely_missing_code",
            "ru: errors.definitely_missing_code",
            "zh-CN: errors.definitely_missing_code",
        ]
    );
}
