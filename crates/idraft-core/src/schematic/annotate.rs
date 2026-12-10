//! Reference designators: `R1`, `U3`, `#PWR01`.
//!
//! A reference is a prefix and a number; `R?` has none yet. New numbers
//! continue after the highest in use (gaps stay until everything is
//! renumbered), counted per prefix, or per prefix and sheet with
//! `per_sheet_hundreds` (page 2 numbers from 201). One more unit of a
//! multi-unit part joins the first part with the same symbol and value
//! that lacks that unit.

use std::collections::{BTreeMap, BTreeSet};

use super::geom::{lib_of, unit_count};
use super::model::{AnnotationOrder, AnnotationSettings, SymbolInstance};
use super::units::Pt;
use crate::model::{Document, Entity, EntityId};

/// `R12` → (`R`, 12); `R?` and `R` → (`R`, none); `#PWR01` → (`#PWR`, 1).
pub fn split_ref(r: &str) -> (&str, Option<u32>) {
    let r = r.trim_end_matches('?');
    let digits = r.len() - r.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (prefix, num) = r.split_at(r.len() - digits);
    (prefix, num.parse().ok())
}

/// The reference for `prefix` and `n`; `#` prefixes (power, flags) pad to
/// two digits, as KiCad.
pub fn format_ref(prefix: &str, n: u32) -> String {
    if prefix.starts_with('#') {
        format!("{prefix}{n:02}")
    } else {
        format!("{prefix}{n}")
    }
}

/// The number after the highest one used with `prefix` anywhere.
pub fn next_free(doc: &Document, prefix: &str) -> u32 {
    doc.entities
        .values()
        .filter_map(|e| match e {
            Entity::Symbol(s) => match split_ref(s.reference()) {
                (p, Some(n)) if p == prefix => Some(n),
                _ => None,
            },
            _ => None,
        })
        .max()
        .map_or(1, |n| n + 1)
}

/// A placed part as annotation sees it.
#[derive(Debug, Clone)]
struct Item {
    id: Option<EntityId>,
    reference: String,
    page: u32,
    at: Pt,
    lib: EntityId,
    units: u32,
    unit: u32,
    value: String,
}

fn item(doc: &Document, id: Option<EntityId>, s: &SymbolInstance) -> Item {
    let page = match doc.entities.get(&s.sheet) {
        Some(Entity::Sheet(sh)) => sh.page,
        _ => 1,
    };
    Item {
        id,
        reference: s.reference().to_string(),
        page,
        at: s.transform.at,
        lib: s.lib.clone(),
        units: lib_of(doc, s).map_or(1, |l| unit_count(&l.symbol)),
        unit: s.unit,
        value: s.field("Value").unwrap_or_default().to_string(),
    }
}

/// Numbers already given out: reference → (symbol, value, units taken).
#[derive(Default)]
struct Taken {
    parts: BTreeMap<String, (EntityId, String, BTreeSet<u32>)>,
}

impl Taken {
    fn add(&mut self, reference: &str, it: &Item) {
        let e = self
            .parts
            .entry(reference.to_string())
            .or_insert_with(|| (it.lib.clone(), it.value.clone(), BTreeSet::new()));
        e.2.insert(it.unit);
    }

    /// An existing part this unit can complete.
    fn joinable(&self, prefix: &str, it: &Item) -> Option<String> {
        if it.units < 2 {
            return None;
        }
        self.parts
            .iter()
            .filter(|(r, (lib, value, units))| {
                split_ref(r).0 == prefix
                    && split_ref(r).1.is_some()
                    && *lib == it.lib
                    && *value == it.value
                    && !units.contains(&it.unit)
            })
            .min_by_key(|(r, _)| split_ref(r).1)
            .map(|(r, _)| r.clone())
    }

    fn next(&self, prefix: &str, page: Option<u32>) -> u32 {
        let in_range = |n: u32| page.is_none_or(|p| n / 100 == p);
        self.parts
            .keys()
            .filter_map(|r| match split_ref(r) {
                (p, Some(n)) if p == prefix && in_range(n) => Some(n),
                _ => None,
            })
            .max()
            .map_or(page.map_or(1, |p| p * 100 + 1), |n| n + 1)
    }
}

/// Numbers `groups` (each one part, possibly several units) in order;
/// returns the reference of each.
fn number(taken: &mut Taken, groups: &[Vec<Item>], hundreds: bool) -> Vec<String> {
    let mut out = Vec::new();
    for g in groups {
        let first = &g[0];
        let prefix = split_ref(&first.reference).0.to_string();
        let join = if g.len() == 1 && split_ref(&first.reference).1.is_none() {
            taken.joinable(&prefix, first)
        } else {
            None
        };
        let r = join.unwrap_or_else(|| {
            let n = taken.next(&prefix, hundreds.then_some(first.page));
            format_ref(&prefix, n)
        });
        for it in g {
            taken.add(&r, it);
        }
        out.push(r);
    }
    out
}

/// The reference a part placed now gets, or `None` when it already has a
/// number.
pub fn reference_on_place(
    doc: &Document,
    settings: &AnnotationSettings,
    inst: &SymbolInstance,
) -> Option<String> {
    let new = item(doc, None, inst);
    if split_ref(&new.reference).1.is_some() {
        return None;
    }
    let mut taken = Taken::default();
    for e in doc.entities.values() {
        if let Entity::Symbol(s) = e {
            let it = item(doc, None, s);
            if split_ref(&it.reference).1.is_some() {
                taken.add(&it.reference.clone(), &it);
            }
        }
    }
    number(&mut taken, &[vec![new]], settings.per_sheet_hundreds).pop()
}

/// One renamed part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renamed {
    pub id: EntityId,
    pub from: String,
    pub to: String,
}

/// New references for the parts: only those without a number, or (`all`)
/// every part from 1. Parts are taken page by page in `order`.
pub fn annotate(doc: &Document, all: bool, settings: &AnnotationSettings) -> Vec<Renamed> {
    let items: Vec<Item> = doc
        .entities
        .iter()
        .filter_map(|(id, e)| match e {
            Entity::Symbol(s) => Some(item(doc, Some(id.clone()), s)),
            _ => None,
        })
        .collect();
    let mut taken = Taken::default();
    let mut groups: Vec<Vec<Item>> = Vec::new();
    let mut by_ref: BTreeMap<(String, EntityId), usize> = BTreeMap::new();
    for it in items {
        let numbered = split_ref(&it.reference).1.is_some();
        if numbered && !all {
            taken.add(&it.reference.clone(), &it);
        } else if numbered {
            let key = (it.reference.clone(), it.lib.clone());
            match by_ref.get(&key) {
                Some(&g) => groups[g].push(it),
                None => {
                    by_ref.insert(key, groups.len());
                    groups.push(vec![it]);
                }
            }
        } else {
            groups.push(vec![it]);
        }
    }
    let key = |it: &Item| match settings.order {
        AnnotationOrder::XThenY => (it.page, it.at.x, it.at.y),
        AnnotationOrder::YThenX => (it.page, it.at.y, it.at.x),
    };
    for g in &mut groups {
        g.sort_by_key(key);
    }
    groups.sort_by_key(|g| key(&g[0]));
    let refs = number(&mut taken, &groups, settings.per_sheet_hundreds);
    let mut out = Vec::new();
    for (g, r) in groups.iter().zip(refs) {
        for it in g {
            if it.reference != r {
                out.push(Renamed {
                    id: it.id.clone().expect("placed part"),
                    from: it.reference.clone(),
                    to: r.clone(),
                });
            }
        }
    }
    out
}
