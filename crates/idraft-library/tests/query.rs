use idraft_library::params::{
    Category, Quantity, Unit, category_word, chip_metric, format_value, package_of,
    params_from_text, parse_quantity,
};
use idraft_library::query::parse_query;

fn q(token: &str) -> Option<(f64, Option<Unit>)> {
    parse_quantity(token).map(|q| (q.value, q.unit))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= b.abs() * 1e-9
}

#[test]
fn quantities() {
    let cases: &[(&str, f64, Option<Unit>)] = &[
        ("10k", 10_000.0, None),
        ("10к", 10_000.0, None),
        ("4k7", 4_700.0, None),
        ("4R7", 4.7, Some(Unit::Ohm)),
        ("10R", 10.0, Some(Unit::Ohm)),
        ("1M", 1e6, None),
        ("100n", 1e-7, None),
        ("100nF", 1e-7, Some(Unit::Farad)),
        ("100nf", 1e-7, Some(Unit::Farad)),
        ("0,1мкФ", 1e-7, Some(Unit::Farad)),
        ("0.1u", 1e-7, None),
        ("22pF", 22e-12, Some(Unit::Farad)),
        ("3V3", 3.3, Some(Unit::Volt)),
        ("3.3V", 3.3, Some(Unit::Volt)),
        ("5В", 5.0, Some(Unit::Volt)),
        ("600mA", 0.6, Some(Unit::Ampere)),
        ("1A", 1.0, Some(Unit::Ampere)),
        ("2.2uH", 2.2e-6, Some(Unit::Henry)),
        ("10мкГн", 1e-5, Some(Unit::Henry)),
        ("10kΩ", 10_000.0, Some(Unit::Ohm)),
        ("100Ом", 100.0, Some(Unit::Ohm)),
        ("16MHz", 16e6, Some(Unit::Hertz)),
        ("0.25W", 0.25, Some(Unit::Watt)),
    ];
    for (token, value, unit) in cases {
        let got = q(token).unwrap_or_else(|| panic!("{token} not parsed"));
        assert!(close(got.0, *value), "{token}: {got:?}");
        assert_eq!(got.1, *unit, "{token}");
    }
    for bad in ["abc", "", "10", "0603", "k10", "ESP32", "3.3.3V", "1e5"] {
        assert_eq!(q(bad), None, "{bad}");
    }
}

#[test]
fn format_value_kicad_style() {
    let f = |v: f64, u: Option<Unit>| format_value(&Quantity { value: v, unit: u });
    assert_eq!(f(10_000.0, None), "10k");
    assert_eq!(f(4_700.0, Some(Unit::Ohm)), "4.7k");
    assert_eq!(f(1e-7, Some(Unit::Farad)), "100n");
    assert_eq!(f(4.7e-6, None), "4.7u");
    assert_eq!(f(2.2e-6, Some(Unit::Henry)), "2.2u");
    assert_eq!(f(1e6, None), "1M");
    assert_eq!(f(220.0, Some(Unit::Ohm)), "220");
    assert_eq!(f(3.3, Some(Unit::Volt)), "3.3V");
    assert_eq!(f(0.6, Some(Unit::Ampere)), "600mA");
}

#[test]
fn category_words_three_languages() {
    let cases = [
        ("resistor", Category::Resistor),
        ("Резистор", Category::Resistor),
        ("резисторы", Category::Resistor),
        ("резистора", Category::Resistor),
        ("电阻", Category::Resistor),
        ("cap", Category::Capacitor),
        ("конденсатор", Category::Capacitor),
        ("电容", Category::Capacitor),
        ("дроссель", Category::Inductor),
        ("индуктивность", Category::Inductor),
        ("inductor", Category::Inductor),
        ("LED", Category::Led),
        ("светодиод", Category::Led),
        ("светодиоды", Category::Led),
        ("发光二极管", Category::Led),
        ("diode", Category::Diode),
        ("диод", Category::Diode),
        ("кнопка", Category::Button),
        ("button", Category::Button),
        ("按钮", Category::Button),
        ("разъём", Category::Connector),
        ("разъем", Category::Connector),
        ("connector", Category::Connector),
        ("LDO", Category::Regulator),
        ("стабилизатор", Category::Regulator),
        ("кварц", Category::Crystal),
        ("crystal", Category::Crystal),
        ("предохранитель", Category::Fuse),
        ("mosfet", Category::Transistor),
        ("транзистор", Category::Transistor),
    ];
    for (word, cat) in cases {
        assert_eq!(category_word(word), Some(cat), "{word}");
    }
    assert_eq!(category_word("esp32"), None);
    assert_eq!(category_word("module"), None);
}

#[test]
fn packages() {
    let cases = [
        ("R_0603_1608Metric", "0603"),
        ("LED_0603_1608Metric", "0603"),
        ("C_0402_1005Metric_Pad0.74x0.62mm_HandSolder", "0402"),
        ("SOT-23-5", "SOT-23-5"),
        ("SOT-23-5_HandSoldering", "SOT-23-5"),
        ("SOIC-8_3.9x4.9mm_P1.27mm", "SOIC-8"),
        ("TO-220-3_Vertical", "TO-220"),
        ("QFN-32-1EP_5x5mm_P0.5mm", "QFN-32"),
        ("SOT-223-3_TabPin2", "SOT-223-3"),
        ("0603", "0603"),
        ("1608", "0603"),
        ("sot23", "SOT-23"),
        ("soic8", "SOIC-8"),
    ];
    for (name, want) in cases {
        assert_eq!(package_of(name).as_deref(), Some(want), "{name}");
    }
    assert_eq!(package_of("ESP32-C3-WROOM-02"), None);
    assert_eq!(package_of("USB_C_Receptacle"), None);
    assert_eq!(chip_metric("0603"), Some("1608"));
    assert_eq!(chip_metric("1206"), Some("3216"));
}

#[test]
fn query_resistor_10k_0603() {
    let p = parse_query("резистор 10к 0603");
    assert_eq!(p.category, Some(Category::Resistor));
    assert!(close(p.value.unwrap().value, 10_000.0));
    assert_eq!(p.package.as_deref(), Some("0603"));
    assert!(p.text.is_empty(), "{:?}", p.text);
}

#[test]
fn query_bare_values_pick_category() {
    assert_eq!(parse_query("10k 0603").category, Some(Category::Resistor));
    assert_eq!(parse_query("100n").category, Some(Category::Capacitor));
    assert_eq!(parse_query("4.7uH").category, Some(Category::Inductor));
    assert_eq!(parse_query("22pF").category, Some(Category::Capacitor));
    assert_eq!(parse_query("100Ом").category, Some(Category::Resistor));
    assert_eq!(parse_query("LDO 3.3V").category, Some(Category::Regulator));
    assert_eq!(parse_query("3.3V").category, None);
    assert_eq!(parse_query("кнопка 10k").category, Some(Category::Button));
}

#[test]
fn query_keeps_free_text() {
    let p = parse_query("ESP32-C3 module");
    assert_eq!(p.text, vec!["esp32-c3", "module"]);
    assert_eq!(p.category, None);
    assert!(parse_query("   ").text.is_empty());
}

#[test]
fn params_from_description() {
    let p = params_from_text(
        "AP2112K-3.3",
        "600mA low dropout linear regulator, with enable pin, 3.8V-6V input voltage range, 3.3V fixed positive output, SOT-23-5",
    );
    for want in [
        (Unit::Ampere, 0.6),
        (Unit::Volt, 3.8),
        (Unit::Volt, 6.0),
        (Unit::Volt, 3.3),
    ] {
        assert!(
            p.iter().any(|(u, v)| *u == want.0 && close(*v, want.1)),
            "{want:?} in {p:?}"
        );
    }
    assert!(params_from_text("R", "Resistor").is_empty());
}
