//! Acceptance on KiCad's own demo projects (not stored in the repository).
//!
//! `IDRAFT_KICAD_DEMOS`: the `demos/` folder of the KiCad 10.0.8 sources.
//! `IDRAFT_KICAD_NETLISTS`: reference netlists made by
//! `kicad-cli sch export netlist --format kicadxml` (see
//! `scripts/kicad-demos.sh`), one `<project>.xml` per demo, named by
//! [`netlist_name`]. Without it only the import itself is checked.
//!
//! Run: `cargo test --release -p idraft-core --test kicad_demos -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::{Value, json};

type Pins = BTreeSet<String>;

/// Root schematics: `<name>.kicad_sch` next to each `<name>.kicad_pro`.
fn projects(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            projects(&p, out);
        } else if p.extension().is_some_and(|e| e == "kicad_pro") {
            let sch = p.with_extension("kicad_sch");
            if sch.exists() {
                out.push(sch);
            }
        }
    }
}

/// `cm5_minima/CM5_MINIMA_3.kicad_sch` → `cm5_minima__CM5_MINIMA_3.xml`.
fn netlist_name(demos: &Path, sch: &Path) -> String {
    let rel = sch.strip_prefix(demos).unwrap().with_extension("");
    format!("{}.xml", rel.to_string_lossy().replace(['/', '\\'], "__"))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// A net name as KiCad's netlist export writes it: escapes undone.
fn shown(name: &str) -> String {
    name.replace("{slash}", "/")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let key = format!(" {name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(unescape(&tag[start..end]))
}

/// Nets of a KiCad XML netlist: pins (`REF.pin`) → name. Power symbols
/// (`#…`) are left out, as IDraft's netlist does.
fn kicad_nets(xml: &str) -> BTreeMap<Pins, String> {
    let mut out = BTreeMap::new();
    let Some(start) = xml.find("<nets>") else {
        return out;
    };
    let body = &xml[start..];
    for chunk in body.split("<net ").skip(1) {
        let head_end = chunk.find('>').unwrap_or(chunk.len());
        let head = format!(" {}", &chunk[..head_end]);
        let name = attr(&head, "name").unwrap_or_default();
        let end = chunk.find("</net>").unwrap_or(chunk.len());
        let pins: Pins = chunk[..end]
            .split("<node ")
            .skip(1)
            .filter_map(|n| {
                let n = format!(" {n}");
                let r = attr(&n, "ref")?;
                let p = attr(&n, "pin")?;
                (!r.starts_with('#')).then(|| format!("{r}.{p}"))
            })
            .collect();
        if !pins.is_empty() {
            out.insert(pins, name);
        }
    }
    out
}

/// IDraft's nets: pins → every name the net carries.
fn idraft_nets(netlist: &Value) -> BTreeMap<Pins, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    for net in netlist["nets"].as_array().unwrap() {
        let pins: Pins = net["pins"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| !p["reference"].as_str().unwrap().starts_with('#'))
            .map(|p| {
                format!(
                    "{}.{}",
                    p["reference"].as_str().unwrap(),
                    p["pin"].as_str().unwrap()
                )
            })
            .collect();
        if pins.is_empty() {
            continue;
        }
        let mut names: BTreeSet<String> = net["aliases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| shown(a.as_str().unwrap()))
            .collect();
        names.insert(shown(net["name"].as_str().unwrap()));
        out.insert(pins, names);
    }
    out
}

fn compare(want: &BTreeMap<Pins, String>, got: &BTreeMap<Pins, BTreeSet<String>>) -> Vec<String> {
    let mut problems = Vec::new();
    for (pins, name) in want {
        match got.get(pins) {
            None => problems.push(format!("missing net {name}: {pins:?}")),
            Some(names) if !names.contains(name) => {
                problems.push(format!("net {pins:?}: KiCad `{name}`, IDraft {names:?}"))
            }
            Some(_) => {}
        }
    }
    for (pins, names) in got {
        if !want.contains_key(pins) {
            problems.push(format!("extra net {names:?}: {pins:?}"));
        }
    }
    problems
}

#[test]
#[ignore = "needs the KiCad demo projects; see the module docs"]
fn demos_import_with_kicads_nets() {
    let demos = PathBuf::from(std::env::var("IDRAFT_KICAD_DEMOS").expect("IDRAFT_KICAD_DEMOS"));
    let netlists = std::env::var("IDRAFT_KICAD_NETLISTS")
        .ok()
        .map(PathBuf::from);
    let mut roots = Vec::new();
    projects(&demos, &mut roots);
    assert!(
        roots.len() >= 30,
        "only {} demo projects found",
        roots.len()
    );
    let mut failures = Vec::new();
    let mut compared = 0;
    for sch in &roots {
        let rel = sch.strip_prefix(&demos).unwrap().display().to_string();
        let mut e = Engine::new();
        let started = std::time::Instant::now();
        let r = match e.execute(
            "import_kicad_schematic",
            json!({"path": sch.to_string_lossy()}),
            Origin::Human,
        ) {
            Ok(out) => out.result,
            Err(err) => {
                failures.push(format!("{rel}: import failed: {err}"));
                continue;
            }
        };
        let report = &r["report"];
        println!(
            "{rel}: {} sheets, {} parts, {} wires in {:?}; skipped {}; warnings {}",
            report["sheets"],
            report["symbols"],
            report["wires"],
            started.elapsed(),
            report["skipped"],
            report["warnings"]
        );
        let Some(dir) = &netlists else { continue };
        let file = dir.join(netlist_name(&demos, sch));
        let xml = std::fs::read_to_string(&file)
            .unwrap_or_else(|e| panic!("reference netlist {}: {e}", file.display()));
        let netlist = e
            .execute("sch_get_netlist", json!({}), Origin::Human)
            .unwrap()
            .result;
        let problems = compare(&kicad_nets(&xml), &idraft_nets(&netlist));
        compared += 1;
        if !problems.is_empty() {
            failures.push(format!(
                "{rel}: {} differences:\n  {}",
                problems.len(),
                problems.join("\n  ")
            ));
        }
    }
    println!(
        "{} projects imported, {compared} compared with KiCad",
        roots.len()
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn reads_kicad_xml_netlists() {
    let xml = r##"<export><components/><nets>
      <net code="1" name="/A&amp;B" class="Default">
        <node ref="R1" pin="1" pintype="passive"/>
        <node ref="#PWR01" pin="1" pintype="power_in"/>
        <node ref="U1" pin="3" pinfunction="IN" pintype="input"/>
      </net>
      <net code="2" name="GND"><node ref="#PWR02" pin="1"/></net>
    </nets></export>"##;
    let nets = kicad_nets(xml);
    assert_eq!(nets.len(), 1);
    let (pins, name) = nets.iter().next().unwrap();
    assert_eq!(name, "/A&B");
    assert_eq!(
        pins,
        &["R1.1", "U1.3"]
            .iter()
            .map(|s| s.to_string())
            .collect::<Pins>()
    );
}
