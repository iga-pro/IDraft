//! Values with units (`10k`, `0,1мкФ`, `3V3`), part categories in three
//! languages and package names (`0603`, `SOT-23-5`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Ohm,
    Farad,
    Henry,
    Volt,
    Ampere,
    Watt,
    Hertz,
}

impl Unit {
    pub fn as_str(self) -> &'static str {
        match self {
            Unit::Ohm => "ohm",
            Unit::Farad => "farad",
            Unit::Henry => "henry",
            Unit::Volt => "volt",
            Unit::Ampere => "ampere",
            Unit::Watt => "watt",
            Unit::Hertz => "hertz",
        }
    }

    pub fn parse(s: &str) -> Option<Unit> {
        Some(match s {
            "ohm" => Unit::Ohm,
            "farad" => Unit::Farad,
            "henry" => Unit::Henry,
            "volt" => Unit::Volt,
            "ampere" => Unit::Ampere,
            "watt" => Unit::Watt,
            "hertz" => Unit::Hertz,
            _ => return None,
        })
    }

    fn symbol(self) -> &'static str {
        match self {
            // KiCad values of passives carry no unit: `10k`, `100n`.
            Unit::Ohm | Unit::Farad | Unit::Henry => "",
            Unit::Volt => "V",
            Unit::Ampere => "A",
            Unit::Watt => "W",
            Unit::Hertz => "Hz",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    pub value: f64,
    pub unit: Option<Unit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Resistor,
    Capacitor,
    Inductor,
    Led,
    Diode,
    Button,
    Connector,
    Regulator,
    Crystal,
    Fuse,
    Transistor,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Resistor => "resistor",
            Category::Capacitor => "capacitor",
            Category::Inductor => "inductor",
            Category::Led => "led",
            Category::Diode => "diode",
            Category::Button => "button",
            Category::Connector => "connector",
            Category::Regulator => "regulator",
            Category::Crystal => "crystal",
            Category::Fuse => "fuse",
            Category::Transistor => "transistor",
        }
    }
}

const PREFIXES: [(&str, f64); 16] = [
    ("мк", 1e-6),
    ("µ", 1e-6),
    ("μ", 1e-6),
    ("u", 1e-6),
    ("n", 1e-9),
    ("н", 1e-9),
    ("p", 1e-12),
    ("п", 1e-12),
    ("m", 1e-3),
    ("м", 1e-3),
    ("k", 1e3),
    ("K", 1e3),
    ("к", 1e3),
    ("M", 1e6),
    ("М", 1e6),
    ("G", 1e9),
];

const UNITS: [(&str, Unit); 31] = [
    ("Ω", Unit::Ohm),
    ("ohm", Unit::Ohm),
    ("ohms", Unit::Ohm),
    ("Ом", Unit::Ohm),
    ("ом", Unit::Ohm),
    ("R", Unit::Ohm),
    ("r", Unit::Ohm),
    ("F", Unit::Farad),
    ("f", Unit::Farad),
    ("Ф", Unit::Farad),
    ("ф", Unit::Farad),
    ("H", Unit::Henry),
    ("h", Unit::Henry),
    ("Гн", Unit::Henry),
    ("гн", Unit::Henry),
    ("V", Unit::Volt),
    ("v", Unit::Volt),
    ("В", Unit::Volt),
    ("в", Unit::Volt),
    ("A", Unit::Ampere),
    ("a", Unit::Ampere),
    ("А", Unit::Ampere),
    ("а", Unit::Ampere),
    ("W", Unit::Watt),
    ("w", Unit::Watt),
    ("Вт", Unit::Watt),
    ("вт", Unit::Watt),
    ("Hz", Unit::Hertz),
    ("hz", Unit::Hertz),
    ("Гц", Unit::Hertz),
    ("гц", Unit::Hertz),
];

fn unit_of(s: &str) -> Option<Unit> {
    UNITS.iter().find(|(u, _)| *u == s).map(|(_, unit)| *unit)
}

/// Reads one token like `10k`, `4k7`, `3V3`, `100nF`, `0,1мкФ`, `600mA`.
/// A bare number (`10`, `0603`) is not a quantity: it needs a prefix or unit.
pub fn parse_quantity(token: &str) -> Option<Quantity> {
    let token = token.trim();
    let num_end = token
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.' || *c == ','))
        .map(|(i, _)| i)
        .unwrap_or(token.len());
    let (num, rest) = token.split_at(num_end);
    if rest.is_empty() || !num.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let num = num.replace(',', ".");
    if num.matches('.').count() > 1 || num.ends_with('.') {
        return None;
    }
    // Letter in place of the decimal point: 4k7, 3V3, 4R7, 2u2.
    let mut chars = rest.chars();
    let letter = chars.next()?;
    let tail = chars.as_str();
    if !num.contains('.') && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
        let value: f64 = format!("{num}.{tail}").parse().ok()?;
        let l = letter.to_string();
        if let Some((_, mult)) = PREFIXES.iter().find(|(p, _)| *p == l) {
            return Some(Quantity {
                value: value * mult,
                unit: None,
            });
        }
        if let Some(unit) = unit_of(&l) {
            return Some(Quantity {
                value,
                unit: Some(unit),
            });
        }
        return None;
    }
    let value: f64 = num.parse().ok()?;
    if let Some(unit) = unit_of(rest) {
        return Some(Quantity {
            value,
            unit: Some(unit),
        });
    }
    for (p, mult) in PREFIXES {
        if let Some(after) = rest.strip_prefix(p) {
            if after.is_empty() {
                return Some(Quantity {
                    value: value * mult,
                    unit: None,
                });
            }
            if let Some(unit) = unit_of(after) {
                return Some(Quantity {
                    value: value * mult,
                    unit: Some(unit),
                });
            }
        }
    }
    None
}

/// KiCad-style value: `10k`, `100n`, `4.7u`, `3.3V`, `600mA`.
pub fn format_value(q: &Quantity) -> String {
    const STEPS: [(i32, &str); 8] = [
        (-12, "p"),
        (-9, "n"),
        (-6, "u"),
        (-3, "m"),
        (0, ""),
        (3, "k"),
        (6, "M"),
        (9, "G"),
    ];
    let v = q.value.abs();
    let (exp, prefix) = STEPS
        .iter()
        .rev()
        .find(|(e, _)| v >= 10f64.powi(*e) * (1.0 - 1e-9))
        .copied()
        .unwrap_or((-12, "p"));
    let mantissa = q.value / 10f64.powi(exp);
    // Three significant digits, no trailing zeros.
    let digits = 2 - (mantissa.abs().log10().floor() as i32).clamp(0, 2);
    let mut text = format!("{mantissa:.*}", digits as usize);
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    format!("{text}{prefix}{}", q.unit.map(Unit::symbol).unwrap_or(""))
}

/// A category with its English words, Russian stems and Chinese words.
type Words = (
    Category,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);

/// A word naming a kind of part, in English, Russian or Chinese.
pub fn category_word(token: &str) -> Option<Category> {
    let w = token.trim().to_lowercase();
    let english = |words: &[&str]| words.contains(&w.as_str());
    let russian = |stems: &[&str]| stems.iter().any(|s| w.starts_with(s));
    use Category::*;
    // Order matters: "светодиод" before "диод".
    let table: [Words; 11] = [
        (
            Led,
            &["led", "leds"],
            &["светодиод"],
            &["发光二极管", "led灯"],
        ),
        (
            Resistor,
            &["resistor", "resistors", "res"],
            &["резистор"],
            &["电阻"],
        ),
        (
            Capacitor,
            &["capacitor", "capacitors", "cap", "caps"],
            &["конденсатор"],
            &["电容"],
        ),
        (
            Inductor,
            &["inductor", "inductors", "choke", "chokes"],
            &["дроссел", "индуктивност", "катушк"],
            &["电感"],
        ),
        (Diode, &["diode", "diodes"], &["диод"], &["二极管"]),
        (
            Button,
            &["button", "buttons", "pushbutton", "switch", "switches"],
            &["кнопк", "переключател"],
            &["按钮", "按键"],
        ),
        (
            Connector,
            &["connector", "connectors"],
            &["разъём", "разъем"],
            &["连接器"],
        ),
        (
            Regulator,
            &["regulator", "regulators", "ldo", "vreg"],
            &["стабилизатор"],
            &["稳压器"],
        ),
        (
            Crystal,
            &["crystal", "crystals", "xtal"],
            &["кварц"],
            &["晶振"],
        ),
        (
            Fuse,
            &["fuse", "fuses", "polyfuse"],
            &["предохранител"],
            &["保险丝"],
        ),
        (
            Transistor,
            &["transistor", "transistors", "mosfet", "mosfets", "bjt"],
            &["транзистор", "мосфет"],
            &["晶体管"],
        ),
    ];
    table
        .iter()
        .find(|(_, en, ru, zh)| english(en) || russian(ru) || zh.contains(&w.as_str()))
        .map(|(c, ..)| *c)
}

const CHIPS: [(&str, &str); 10] = [
    ("0201", "0603"),
    ("0402", "1005"),
    ("0603", "1608"),
    ("0805", "2012"),
    ("1008", "2520"),
    ("1206", "3216"),
    ("1210", "3225"),
    ("1812", "4532"),
    ("2010", "5025"),
    ("2512", "6332"),
];

/// Metric code of an imperial chip size: `0603` → `1608`.
pub fn chip_metric(imperial: &str) -> Option<&'static str> {
    CHIPS.iter().find(|(i, _)| *i == imperial).map(|(_, m)| *m)
}

fn chip(code: &str) -> Option<&'static str> {
    if let Some((i, _)) = CHIPS.iter().find(|(i, _)| *i == code) {
        return Some(i);
    }
    // A bare metric code; `0603` is always read as imperial.
    CHIPS.iter().find(|(_, m)| *m == code).map(|(i, _)| *i)
}

/// Longest names first so `TSSOP` wins over `SSOP` and `SOP`.
const FAMILIES: [&str; 28] = [
    "HTSSOP", "TSSOP", "VSSOP", "MSOP", "QSOP", "SSOP", "SOIC", "SOP", "TSOT", "SOT", "SOD",
    "VQFN", "WQFN", "UQFN", "QFN", "VDFN", "WDFN", "DFN", "LQFP", "TQFP", "QFP", "BGA", "PDIP",
    "DIP", "SIP", "TO", "SC", "SMA",
];

/// Package of a footprint name or a query word: `R_0603_1608Metric` → `0603`,
/// `SOT-23-5_HandSoldering` → `SOT-23-5`, `TO-220-3_Vertical` → `TO-220`.
pub fn package_of(name: &str) -> Option<String> {
    let segments: Vec<&str> = name.split(['_', ' ']).filter(|s| !s.is_empty()).collect();
    for seg in &segments {
        if seg.len() == 4
            && seg.chars().all(|c| c.is_ascii_digit())
            && let Some(c) = chip(seg)
        {
            return Some(c.to_string());
        }
    }
    segments.iter().find_map(|seg| family(seg))
}

fn family(segment: &str) -> Option<String> {
    let upper = segment.to_ascii_uppercase();
    let fam = FAMILIES.iter().find(|f| upper.starts_with(**f))?;
    let mut rest = &upper[fam.len()..];
    rest = rest.strip_prefix('-').unwrap_or(rest);
    let groups: Vec<&str> = rest
        .split('-')
        .take_while(|g| !g.is_empty() && g.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if groups.is_empty() {
        return None;
    }
    let keep = if *fam == "TO" { 1 } else { 2 };
    Some(format!(
        "{fam}-{}",
        groups[..groups.len().min(keep)].join("-")
    ))
}

/// Voltages, currents and other values with units found in a part's name
/// and description (`… 3.3V fixed output, 600mA …`).
pub fn params_from_text(name: &str, description: &str) -> Vec<(Unit, f64)> {
    let mut out: Vec<(Unit, f64)> = Vec::new();
    for token in name
        .split(['_', ' '])
        .chain(description.split([' ', ',', ';', '(', ')', '/', '-', '\t', '\n']))
    {
        if let Some(Quantity {
            value,
            unit: Some(unit),
        }) = parse_quantity(token.trim_end_matches('.'))
            && !out
                .iter()
                .any(|(u, v)| *u == unit && (v - value).abs() <= value.abs() * 1e-9)
        {
            out.push((unit, value));
        }
    }
    out
}
