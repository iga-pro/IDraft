use idraft_kicad::sexpr::{Sexpr, parse};

#[test]
fn parses_nested_lists_atoms_and_strings() {
    let s =
        parse("(kicad_symbol_lib (version 20251024) (symbol \"R\" (pin passive line)))").unwrap();
    assert_eq!(s.head(), Some("kicad_symbol_lib"));
    assert_eq!(s.find("version").unwrap().f64_at(1), Some(20251024.0));
    let sym = s.find("symbol").unwrap();
    assert_eq!(sym.str_at(1), Some("R"));
    let pin = sym.find("pin").unwrap();
    assert_eq!(pin.str_at(1), Some("passive"));
    assert_eq!(pin.str_at(2), Some("line"));
    assert!(matches!(pin.items()[1], Sexpr::Atom(..)));
    assert!(matches!(sym.items()[1], Sexpr::Str(..)));
}

#[test]
fn find_all_returns_every_match() {
    let s = parse("(a (b 1) (c 2) (b 3))").unwrap();
    let bs: Vec<f64> = s.find_all("b").map(|b| b.f64_at(1).unwrap()).collect();
    assert_eq!(bs, vec![1.0, 3.0]);
}

#[test]
fn string_escapes() {
    let s = parse(r#"(p "a \"b\" \\ c\nd")"#).unwrap();
    assert_eq!(s.str_at(1), Some("a \"b\" \\ c\nd"));
}

#[test]
fn non_ascii_strings() {
    let s = parse("(property \"Description\" \"电阻 Резистор\")").unwrap();
    assert_eq!(s.str_at(2), Some("电阻 Резистор"));
}

#[test]
fn numbers_read_as_f64() {
    let s = parse("(at -1.27 1e-3 0)").unwrap();
    assert_eq!(s.f64_at(1), Some(-1.27));
    assert_eq!(s.f64_at(2), Some(0.001));
    assert_eq!(s.f64_at(3), Some(0.0));
    assert_eq!(s.f64_at(0), None);
}

#[test]
fn error_reports_line_and_column() {
    let err = parse("(a\n  (b 1)\n  (c 2").unwrap_err();
    assert_eq!(err.pos.line, 3, "{err}");
    assert!(err.to_string().starts_with("line 3, column"), "{err}");
}

#[test]
fn unterminated_string_is_an_error() {
    let err = parse("(a \"bc)").unwrap_err();
    assert_eq!(err.pos.line, 1);
}

#[test]
fn rejects_trailing_garbage() {
    assert!(parse("(a) (b)").is_err());
    assert!(parse("(a) x").is_err());
    assert!(parse("(a)\n\n").is_ok());
}

#[test]
fn empty_input_is_an_error() {
    assert!(parse("").is_err());
    assert!(parse("   \n").is_err());
    assert!(parse("atom").is_err());
}

#[test]
fn refuses_lists_nested_deeper_than_any_kicad_file() {
    // A crafted file a million lists deep must be an error, not a crash: the
    // parsed tree would overflow the stack when dropped or walked.
    let n = 1_000_000;
    let text = format!("{}{}", "(a ".repeat(n), ")".repeat(n));
    let err = parse(&text).unwrap_err();
    assert!(err.message.contains("nested"), "{}", err.message);
    assert_eq!(err.pos.line, 1);

    let ok = 200;
    let text = format!("{}{}", "(a ".repeat(ok), ")".repeat(ok));
    assert!(parse(&text).is_ok());
}
