// Scratch: not committed.
use idraft_core::engine::Engine;
use idraft_core::history::Origin;
use serde_json::json;

#[test]
#[ignore]
fn dump() {
    let path = std::env::var("SCH").unwrap();
    let refs: Vec<String> = std::env::var("REFS")
        .unwrap_or_default()
        .split(',')
        .map(String::from)
        .collect();
    let mut e = Engine::new();
    e.execute(
        "import_kicad_schematic",
        json!({"path": path}),
        Origin::Human,
    )
    .unwrap();
    let n = e
        .execute("sch_get_netlist", json!({}), Origin::Human)
        .unwrap()
        .result;
    for net in n["nets"].as_array().unwrap() {
        let pins: Vec<String> = net["pins"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                format!(
                    "{}.{}",
                    p["reference"].as_str().unwrap(),
                    p["pin"].as_str().unwrap()
                )
            })
            .collect();
        if refs
            .iter()
            .any(|r| pins.iter().any(|p| p.split('.').next() == Some(r)))
        {
            println!("{} {:?}", net["name"], pins);
        }
    }
}

#[test]
#[ignore]
fn scene() {
    let path = std::env::var("SCH").unwrap();
    let mut e = Engine::new();
    e.execute(
        "import_kicad_schematic",
        json!({"path": path}),
        Origin::Human,
    )
    .unwrap();
    let sheets = e
        .execute("sch_list_sheets", json!({}), Origin::Human)
        .unwrap()
        .result;
    let root = sheets["sheets"][0]["id"].as_str().unwrap().to_string();
    let s = e
        .execute("sch_scene", json!({"sheet": root}), Origin::Human)
        .unwrap()
        .result;
    std::fs::write(
        std::env::var("OUT").unwrap(),
        serde_json::to_string(&s).unwrap(),
    )
    .unwrap();
}
