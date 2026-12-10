//! The window mirrors the scene themes in `apps/desktop/src/features/schematic/theme.ts`;
//! both are checked against `tests/golden/themes.json`.
//! `IDRAFT_BLESS=1` rewrites the golden.

use idraft_render::scene::Theme;

#[test]
fn theme_json_snapshot() {
    let json = serde_json::to_string_pretty(&serde_json::json!({
        "light": Theme::light(),
        "dark": Theme::dark(),
    }))
    .unwrap()
        + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/themes.json");
    if std::env::var_os("IDRAFT_BLESS").is_some() {
        std::fs::write(&path, &json).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("golden themes.json (IDRAFT_BLESS=1)");
    // Compared as values: key order depends on serde_json features the
    // workspace build happens to enable.
    let parse = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    assert_eq!(
        parse(&json),
        parse(&want),
        "themes changed: update theme.ts, then bless"
    );
}
