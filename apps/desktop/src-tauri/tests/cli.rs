use idraft_desktop::cli::{self, Mode};

fn args(a: &[&str]) -> Vec<String> {
    std::iter::once("idraft")
        .chain(a.iter().copied())
        .map(String::from)
        .collect()
}

#[test]
fn cli_parses_headless_and_idle_exit() {
    assert_eq!(cli::parse(&args(&[])), Mode::Gui);
    assert_eq!(
        cli::parse(&args(&["--headless"])),
        Mode::Headless { idle_exit: None }
    );
    assert_eq!(
        cli::parse(&args(&["--headless", "--idle-exit", "30"])),
        Mode::Headless {
            idle_exit: Some(30)
        }
    );
    assert_eq!(
        cli::parse(&args(&["--idle-exit", "30", "--headless"])),
        Mode::Headless {
            idle_exit: Some(30)
        }
    );
}

#[test]
fn cli_rejects_bad_headless_options() {
    for bad in [
        &["--idle-exit", "30"][..],
        &["--headless", "--idle-exit"],
        &["--headless", "--idle-exit", "soon"],
        &["--headless", "--idle-exit", "0"],
        &["--headless", "--version"],
    ] {
        assert!(
            matches!(cli::parse(&args(bad)), Mode::Invalid(_)),
            "{bad:?} must be rejected"
        );
    }
}

#[test]
fn help_lists_headless_options() {
    assert!(cli::HELP.contains("--headless"));
    assert!(cli::HELP.contains("--idle-exit"));
}

#[test]
fn cli_parses_mcp_stdio() {
    assert_eq!(cli::parse(&args(&["--mcp-stdio"])), Mode::McpStdio);
    assert!(matches!(
        cli::parse(&args(&["--mcp-stdio", "--headless"])),
        Mode::Invalid(_)
    ));
    assert!(cli::HELP.contains("--mcp-stdio"));
}
