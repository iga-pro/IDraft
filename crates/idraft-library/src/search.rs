//! Search: text through FTS5, plus parts (symbol + footprint + value) for
//! passive components asked for by category, value and package.

use std::collections::{HashMap, HashSet};

use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{
    DEFAULT_SEARCH_LIMIT, ItemKind, MAX_SEARCH_LIMIT, ParsedQueryInfo, SearchHit, SearchRequest,
    SearchResponse,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::Library;
use crate::db::sql_error;
use crate::params::{Category, Quantity, Unit, category_word, format_value, package_of};
use crate::query::{ParsedQuery, parse_query};

/// Most FTS matches considered per query; keeps broad queries fast.
const FTS_CAP: usize = 2000;
/// Symbols of a category that get parts built for them.
const PART_SYMBOLS: usize = 12;
/// Text pieces and piece length that reach FTS; the rest is ignored.
const MAX_PIECES: usize = 16;
const MAX_PIECE_CHARS: usize = 64;

/// Generic symbols offered first for a category, as in KiCad's `Device` library.
const PREFERRED: [(Category, &str); 8] = [
    (Category::Resistor, "Device:R"),
    (Category::Capacitor, "Device:C"),
    (Category::Inductor, "Device:L"),
    (Category::Led, "Device:LED"),
    (Category::Diode, "Device:D"),
    (Category::Button, "Switch:SW_Push"),
    (Category::Crystal, "Device:Crystal"),
    (Category::Fuse, "Device:Fuse"),
];

/// Widely used parts, ranked first among otherwise equal matches. KiCad has
/// no popularity data; catalogs with stock levels replace this list later.
pub const COMMON_PARTS: [&str; 25] = [
    "Regulator_Linear:AMS1117-3.3",
    "Regulator_Linear:AMS1117-5.0",
    "Regulator_Linear:AP2112K-3.3",
    "Regulator_Linear:MCP1700x-330xxTT",
    "Regulator_Linear:LM7805_TO220",
    "RF_Module:ESP32-C3-WROOM-02",
    "RF_Module:ESP32-S3-WROOM-1",
    "RF_Module:ESP32-WROOM-32E",
    "RF_Module:ESP-12F",
    "MCU_Espressif:ESP32-C3",
    "MCU_ST_STM32F1:STM32F103C8Tx",
    "MCU_RaspberryPi:RP2040",
    "Connector:USB_C_Receptacle_USB2.0_16P",
    "Connector:USB_C_Receptacle",
    "Interface_USB:CH340C",
    "Transistor_FET:AO3400A",
    "Transistor_FET:2N7002",
    "Transistor_BJT:MMBT3904",
    "Transistor_BJT:BC547",
    "Timer:NE555P",
    "Amplifier_Operational:LM358",
    "Sensor:BME280",
    "Diode:1N4148",
    "Diode:1N4007",
    "Diode:SS14",
];

/// Words KiCad uses in keywords and descriptions for each category.
fn category_terms(c: Category) -> &'static [&'static str] {
    match c {
        Category::Resistor => &["resistor"],
        Category::Capacitor => &["capacitor"],
        Category::Inductor => &["inductor", "choke"],
        Category::Led => &["led"],
        Category::Diode => &["diode"],
        Category::Button => &["pushbutton", "button", "push"],
        Category::Connector => &["connector"],
        Category::Regulator => &["regulator", "ldo"],
        Category::Crystal => &["crystal", "xtal", "quartz"],
        Category::Fuse => &["fuse", "polyfuse"],
        Category::Transistor => &["transistor", "mosfet", "bjt"],
    }
}

/// Passive parts get the asked value written on them, KiCad style (`10k`).
fn part_value(c: Category, q: &Quantity) -> Option<String> {
    match c {
        Category::Resistor | Category::Capacitor | Category::Inductor => {
            Some(format_value(&Quantity {
                value: q.value,
                unit: None,
            }))
        }
        Category::Crystal | Category::Fuse => Some(format_value(q)),
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct Item {
    kind: ItemKind,
    id: String,
    library: String,
    name: String,
    description: String,
    package: Option<String>,
    fp_filters: String,
    /// Distinct pin numbers of a symbol, distinct pad numbers of a footprint.
    pins: i64,
}

/// A hit with its sort key: lower is better.
struct Ranked {
    tier: u8,
    /// Preference inside a tier: value match, literal word, common part.
    sub: u32,
    rank: f64,
    hit: SearchHit,
}

impl Library {
    /// Finds parts, symbols and footprints. See the module docs for the order.
    pub fn search(&self, req: &SearchRequest) -> Result<SearchResponse, CoreError> {
        let limit = req
            .limit
            .unwrap_or(DEFAULT_SEARCH_LIMIT)
            .clamp(1, MAX_SEARCH_LIMIT) as usize;
        let offset = req.offset.unwrap_or(0) as usize;
        let conn = self.conn();
        let sources: i64 = conn
            .query_row("SELECT count(*) FROM sources", [], |r| r.get(0))
            .map_err(sql_error)?;
        if sources == 0 {
            return Err(CoreError::new(
                ErrorCode::NoLibraries,
                "no libraries yet: call library_install_official or library_add_folder",
            ));
        }
        let pq = parse_query(&req.query);
        let filter_package = req
            .package
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| package_of(p).unwrap_or_else(|| p.to_string()));
        let package = filter_package.clone().or_else(|| pq.package.clone());
        let text = text_expr(&pq.text);
        let value_ids = value_matches(&conn, &pq)?;
        // Lower is better: a matching value counts most, then the literal
        // category word ("mosfet" among transistors), then a common part.
        let mut word_ids: HashSet<String> = HashSet::new();
        let boost = |id: &str, word_ids: &HashSet<String>| {
            u32::from(!value_ids.contains(id)) * 4
                + u32::from(!word_ids.is_empty() && !word_ids.contains(id)) * 2
                + u32::from(!COMMON_PARTS.contains(&id))
        };

        let mut ranked: Vec<Ranked> = Vec::new();
        let norm_query = normalize(&pq.text.join(" "));

        if let Some(category) = pq.category {
            let cat = format!(
                "{{name description keywords}} : ({})",
                category_terms(category)
                    .iter()
                    .map(|w| format!("\"{w}\""))
                    .collect::<Vec<_>>()
                    .join(" OR ")
            );
            let expr = match &text {
                Some(t) => format!("({cat}) AND ({t})"),
                None => cat,
            };
            let mut found = fts_items(&conn, &expr)?;
            if let Some(word) = literal_category_word(&req.query, category) {
                word_ids = fts_items(
                    &conn,
                    &format!("({{name description keywords}} : \"{word}\") AND ({expr})"),
                )?
                .into_iter()
                .map(|(i, _)| i.id)
                .collect();
            }
            // Preferred generic symbols take part even if FTS ranks them low.
            let preferred: Vec<&str> = PREFERRED
                .iter()
                .filter(|(c, _)| *c == category)
                .map(|(_, id)| *id)
                .collect();
            for id in &preferred {
                if !found
                    .iter()
                    .any(|(i, _)| i.kind == ItemKind::Symbol && i.id == *id)
                    && text.is_none()
                    && let Some(item) = load_symbol(&conn, id)?
                {
                    found.push((item, 0.0));
                }
            }
            let order = |item: &Item| preferred.iter().position(|p| *p == item.id);
            // Symbols of the category, best first, for parts and symbol hits.
            let mut symbols: Vec<(&Item, f64)> = found
                .iter()
                .filter(|(i, _)| i.kind == ItemKind::Symbol)
                .map(|(i, r)| (i, *r))
                .collect();
            symbols.sort_by(|(a, ra), (b, rb)| {
                (order(a).unwrap_or(usize::MAX), boost(&a.id, &word_ids))
                    .cmp(&(order(b).unwrap_or(usize::MAX), boost(&b.id, &word_ids)))
                    .then(ra.total_cmp(rb))
            });
            if let Some(pkg) = &package {
                let footprints = footprints_with_package(&conn, pkg)?;
                let value = pq.value.as_ref().and_then(|q| part_value(category, q));
                for (si, (sym, _)) in symbols.iter().take(PART_SYMBOLS).enumerate() {
                    if sym.fp_filters.trim().is_empty() {
                        continue;
                    }
                    // A part needs a pad for every pin: SOT-23 for a three-pin
                    // transistor, not SOT-23-5.
                    for fp in footprints
                        .iter()
                        .filter(|fp| sym.pins == 0 || fp.pins == 0 || sym.pins == fp.pins)
                        .filter(|fp| filters_match(&sym.fp_filters, fp))
                    {
                        ranked.push(Ranked {
                            tier: 0,
                            sub: si as u32,
                            rank: 0.0,
                            hit: part_hit(sym, fp, value.clone()),
                        });
                    }
                }
            }
            for (sym, rank) in &symbols {
                let tier = if order(sym).is_some() { 1 } else { 3 };
                ranked.push(Ranked {
                    tier,
                    sub: boost(&sym.id, &word_ids),
                    rank: *rank,
                    hit: item_hit(sym),
                });
            }
            for (fp, rank) in found.iter().filter(|(i, _)| i.kind == ItemKind::Footprint) {
                if package
                    .as_deref()
                    .is_none_or(|p| package_matches(fp.package.as_deref(), p))
                {
                    ranked.push(Ranked {
                        tier: 4,
                        sub: 0,
                        rank: *rank,
                        hit: item_hit(fp),
                    });
                }
            }
        } else if let Some(t) = &text {
            for (item, rank) in fts_items(&conn, t)? {
                if item.kind == ItemKind::Footprint
                    && let Some(p) = &package
                    && !package_matches(item.package.as_deref(), p)
                {
                    continue;
                }
                let name = normalize(&item.name);
                let tier = if name == norm_query {
                    1
                } else if name.starts_with(&norm_query) {
                    2
                } else {
                    3
                };
                ranked.push(Ranked {
                    tier,
                    sub: boost(&item.id, &word_ids),
                    rank,
                    hit: item_hit(&item),
                });
            }
        } else if let Some(pkg) = &package {
            for fp in footprints_with_package(&conn, pkg)? {
                ranked.push(Ranked {
                    tier: 3,
                    sub: 0,
                    rank: 0.0,
                    hit: item_hit(&fp),
                });
            }
        }

        ranked.sort_by(|a, b| {
            (a.tier, a.sub)
                .cmp(&(b.tier, b.sub))
                .then(a.rank.total_cmp(&b.rank))
                .then_with(|| hit_key(&a.hit).cmp(&hit_key(&b.hit)))
        });
        let mut seen = HashSet::new();
        let mut hits: Vec<SearchHit> = ranked
            .into_iter()
            .map(|r| r.hit)
            .filter(|h| seen.insert(hit_key(h)))
            .filter(|h| req.kind.is_none_or(|k| h.kind == k))
            .filter(|h| req.library.as_deref().is_none_or(|l| hit_in_library(h, l)))
            .filter(|h| {
                filter_package
                    .as_deref()
                    .is_none_or(|p| package_matches(h.package.as_deref(), p))
            })
            .collect();
        let total = hits.len() as u64;
        let mut page: Vec<SearchHit> = hits.drain(..).skip(offset).take(limit).collect();
        add_params(&conn, &mut page)?;
        Ok(SearchResponse {
            hits: page,
            total,
            query: ParsedQueryInfo {
                category: pq.category.map(|c| c.as_str().to_string()),
                value: pq.value.as_ref().map(format_value),
                package: pq.package.clone(),
                text: pq.text.clone(),
            },
        })
    }
}

/// FTS5 expression built only from quoted alphanumeric pieces: user text
/// never reaches the FTS syntax as is.
fn text_expr(words: &[String]) -> Option<String> {
    let pieces: Vec<String> = words
        .iter()
        .flat_map(|w| w.split(|c: char| !c.is_alphanumeric()))
        .filter(|p| !p.is_empty())
        .take(MAX_PIECES)
        .map(|p| {
            let p: String = p.chars().take(MAX_PIECE_CHARS).collect();
            format!("\"{p}\"*")
        })
        .collect();
    (!pieces.is_empty()).then(|| pieces.join(" AND "))
}

/// The query's own word for the category, when it is a plain ASCII word
/// KiCad's English keywords can contain (`mosfet`, `ldo`; not `кнопка`).
fn literal_category_word(query: &str, category: Category) -> Option<String> {
    query
        .split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .find(|t| category_word(t) == Some(category))
        .filter(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Lower case with separators turned into spaces, for name comparisons.
fn normalize(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Items whose extracted parameters match the query's value within 1 %.
fn value_matches(conn: &Connection, pq: &ParsedQuery) -> Result<HashSet<String>, CoreError> {
    let Some(Quantity {
        value,
        unit: Some(unit),
    }) = pq.value
    else {
        return Ok(HashSet::new());
    };
    let tolerance = value.abs() * 0.01;
    let mut stmt = conn
        .prepare_cached(
            "SELECT DISTINCT item_id FROM params WHERE unit = ?1 AND value BETWEEN ?2 AND ?3",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map(
            params![unit.as_str(), value - tolerance, value + tolerance],
            |r| r.get(0),
        )
        .map_err(sql_error)?;
    rows.collect::<Result<_, _>>().map_err(sql_error)
}

/// Matching items with their bm25 rank (lower is better).
fn fts_items(conn: &Connection, expr: &str) -> Result<Vec<(Item, f64)>, CoreError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT id, kind, bm25(items_fts, 0, 0, 10.0, 2.0, 1.0, 3.0) AS r
             FROM items_fts WHERE items_fts MATCH ?1 ORDER BY r LIMIT ?2",
        )
        .map_err(sql_error)?;
    let rows: Vec<(String, String, f64)> = stmt
        .query_map(params![expr, FTS_CAP as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(sql_error)?
        .collect::<Result<_, _>>()
        .map_err(sql_error)?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, kind, rank) in rows {
        let item = if kind == "symbol" {
            load_symbol(conn, &id)?
        } else {
            load_footprint(conn, &id)?
        };
        if let Some(item) = item {
            out.push((item, rank));
        }
    }
    Ok(out)
}

fn load_symbol(conn: &Connection, id: &str) -> Result<Option<Item>, CoreError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT library, name, description, package, fp_filters, pins FROM symbols WHERE id = ?1",
        )
        .map_err(sql_error)?;
    stmt.query_row([id], |r| {
        Ok(Item {
            kind: ItemKind::Symbol,
            id: id.to_string(),
            library: r.get(0)?,
            name: r.get(1)?,
            description: r.get(2)?,
            package: r.get(3)?,
            fp_filters: r.get(4)?,
            pins: r.get(5)?,
        })
    })
    .optional()
    .map_err(sql_error)
}

fn load_footprint(conn: &Connection, id: &str) -> Result<Option<Item>, CoreError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT library, name, description, package, pads FROM footprints WHERE id = ?1",
        )
        .map_err(sql_error)?;
    stmt.query_row([id], |r| footprint_item(id.to_string(), r))
        .optional()
        .map_err(sql_error)
}

fn footprint_item(id: String, r: &rusqlite::Row) -> rusqlite::Result<Item> {
    Ok(Item {
        kind: ItemKind::Footprint,
        id,
        library: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        package: r.get(3)?,
        fp_filters: String::new(),
        pins: r.get(4)?,
    })
}

/// Footprints of a package (`SOT-223` also finds `SOT-223-3`), by id.
fn footprints_with_package(conn: &Connection, pkg: &str) -> Result<Vec<Item>, CoreError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT library, name, description, package, pads, id FROM footprints
             WHERE package = ?1 OR substr(package, 1, length(?1) + 1) = ?1 || '-'
             ORDER BY id",
        )
        .map_err(sql_error)?;
    let rows = stmt
        .query_map([pkg], |r| footprint_item(r.get(5)?, r))
        .map_err(sql_error)?;
    rows.collect::<Result<_, _>>().map_err(sql_error)
}

fn package_matches(have: Option<&str>, want: &str) -> bool {
    have.is_some_and(|h| {
        h.eq_ignore_ascii_case(want)
            || (h.len() > want.len()
                && h[..want.len()].eq_ignore_ascii_case(want)
                && h.as_bytes()[want.len()] == b'-')
    })
}

/// KiCad footprint filters: space-separated globs, `Lib:*` matches a whole library.
fn filters_match(filters: &str, fp: &Item) -> bool {
    let full = format!("{}:{}", fp.library, fp.name);
    filters.split_whitespace().any(|f| {
        let target = if f.contains(':') { &full } else { &fp.name };
        glob(&f.to_lowercase(), &target.to_lowercase())
    })
}

/// `*` and `?` wildcards, iterative with backtracking to the last `*`.
fn glob(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

fn item_hit(item: &Item) -> SearchHit {
    let (symbol_id, footprint_id) = match item.kind {
        ItemKind::Footprint => (None, Some(item.id.clone())),
        _ => (Some(item.id.clone()), None),
    };
    SearchHit {
        kind: item.kind,
        symbol_id,
        footprint_id,
        value: None,
        title: item.name.clone(),
        description: item.description.clone(),
        library: item.library.clone(),
        package: item.package.clone(),
        params: Vec::new(),
    }
}

fn part_hit(sym: &Item, fp: &Item, value: Option<String>) -> SearchHit {
    SearchHit {
        kind: ItemKind::Part,
        symbol_id: Some(sym.id.clone()),
        footprint_id: Some(fp.id.clone()),
        value,
        title: format!("{} / {}", sym.name, fp.name),
        description: sym.description.clone(),
        library: sym.library.clone(),
        package: fp.package.clone(),
        params: Vec::new(),
    }
}

fn hit_key(h: &SearchHit) -> (u8, String, String) {
    let kind = match h.kind {
        ItemKind::Part => 0,
        ItemKind::Symbol => 1,
        ItemKind::Footprint => 2,
    };
    (
        kind,
        h.symbol_id.clone().unwrap_or_default(),
        h.footprint_id.clone().unwrap_or_default(),
    )
}

fn hit_in_library(h: &SearchHit, library: &str) -> bool {
    let lib_of = |id: &Option<String>| {
        id.as_deref()
            .and_then(|i| i.rsplit_once(':'))
            .is_some_and(|(l, _)| l == library)
    };
    lib_of(&h.symbol_id) || lib_of(&h.footprint_id)
}

/// Values found in each symbol's name and description, as `3.3V`, `600mA`.
fn add_params(conn: &Connection, hits: &mut [SearchHit]) -> Result<(), CoreError> {
    let mut stmt = conn
        .prepare_cached("SELECT unit, value FROM params WHERE item_id = ?1 ORDER BY rowid")
        .map_err(sql_error)?;
    let mut cache: HashMap<String, Vec<String>> = HashMap::new();
    for hit in hits {
        let Some(id) = hit.symbol_id.clone() else {
            continue;
        };
        if let Some(p) = cache.get(&id) {
            hit.params = p.clone();
            continue;
        }
        let rows: Vec<(String, f64)> = stmt
            .query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(sql_error)?
            .collect::<Result<_, _>>()
            .map_err(sql_error)?;
        let params: Vec<String> = rows
            .into_iter()
            .filter_map(|(u, v)| {
                Unit::parse(&u).map(|unit| {
                    format_value(&Quantity {
                        value: v,
                        unit: Some(unit),
                    })
                })
            })
            .collect();
        cache.insert(id, params.clone());
        hit.params = params;
    }
    Ok(())
}
