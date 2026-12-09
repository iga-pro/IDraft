//! Search query parsing: `резистор 10к 0603` → category, value, package, text.

use crate::params::{Category, Quantity, Unit, category_word, package_of, parse_quantity};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParsedQuery {
    /// Remaining words, lower-case.
    pub text: Vec<String>,
    pub category: Option<Category>,
    pub value: Option<Quantity>,
    pub package: Option<String>,
}

pub fn parse_query(q: &str) -> ParsedQuery {
    let mut p = ParsedQuery::default();
    for raw in q.split_whitespace() {
        let token = raw.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')'));
        if token.is_empty() {
            continue;
        }
        if p.package.is_none()
            && let Some(pkg) = package_of(token)
        {
            p.package = Some(pkg);
            continue;
        }
        if p.value.is_none()
            && let Some(v) = parse_quantity(token)
        {
            p.value = Some(v);
            continue;
        }
        if p.category.is_none()
            && let Some(c) = category_word(token)
        {
            p.category = Some(c);
            continue;
        }
        p.text.push(token.to_lowercase());
    }
    if p.category.is_none()
        && let Some(v) = p.value
    {
        p.category = category_of_value(&v);
    }
    p
}

/// What a value alone says about the part: a unit decides; without one,
/// `k`/`M` mean a resistor and `p`/`n`/`u` a capacitor.
fn category_of_value(v: &Quantity) -> Option<Category> {
    match v.unit {
        Some(Unit::Ohm) => Some(Category::Resistor),
        Some(Unit::Farad) => Some(Category::Capacitor),
        Some(Unit::Henry) => Some(Category::Inductor),
        Some(_) => None,
        None if v.value >= 1e3 => Some(Category::Resistor),
        None if v.value > 0.0 && v.value < 1e-3 => Some(Category::Capacitor),
        None => None,
    }
}
