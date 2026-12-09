//! 3D models: official ones download into a cache, folder ones are local.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{FIXTURES, Server, leftovers};
use idraft_core::error::ErrorCode;
use idraft_core::library::{JobState, LibraryApi, ModelState};
use idraft_library::Library;

const WAIT: Duration = Duration::from_secs(60);
/// `base` joined part by part, so Windows gets one separator throughout.
fn under(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, c| p.join(c))
}

const RAW: &str = "/kicad/libraries/kicad-packages3D/-/raw/10.0.8";

fn official(server: &Server) -> (tempfile::TempDir, Library) {
    server.serve_official("10.0.8");
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open_with_host(tmp.path(), &server.url);
    let job = lib.install_official(None).unwrap();
    assert_eq!(lib.wait(job, WAIT).state, JobState::Done);
    (tmp, lib)
}

#[test]
fn model_cached_after_fetch() {
    let server = Server::start();
    server.route(
        &format!("{RAW}/Resistor_SMD.3dshapes/R_0603_1608Metric.step"),
        200,
        b"ISO-10303-21; test".to_vec(),
    );
    let (tmp, lib) = official(&server);
    let id = "Resistor_SMD:R_0603_1608Metric";
    let fp = lib.footprint(id).unwrap();
    assert_eq!(fp.model, ModelState::Downloadable);
    assert!(!fp.view.items.is_empty());

    let fetch = lib.fetch_model(id).unwrap();
    assert_eq!(fetch.path, None);
    let st = lib.wait(fetch.job_id.unwrap(), WAIT);
    assert_eq!(st.state, JobState::Done, "{:?}", st.error);

    let want = under(
        tmp.path(),
        "models/10.0.8/Resistor_SMD.3dshapes/R_0603_1608Metric.step",
    );
    assert_eq!(
        lib.footprint(id).unwrap().model,
        ModelState::Available {
            path: want.to_string_lossy().into_owned()
        }
    );
    assert_eq!(fs::read(&want).unwrap(), b"ISO-10303-21; test");
    let again = lib.fetch_model(id).unwrap();
    assert_eq!(again.path.as_deref(), want.to_str());
    assert_eq!(again.job_id, None);
}

#[test]
fn model_prefers_step() {
    let server = Server::start();
    let step = format!("{RAW}/LED_SMD.3dshapes/LED_0603_1608Metric.step");
    server.route(&step, 200, b"step".to_vec());
    let (tmp, lib) = official(&server);
    let fetch = lib.fetch_model("LED_SMD:LED_0603_1608Metric").unwrap();
    assert_eq!(lib.wait(fetch.job_id.unwrap(), WAIT).state, JobState::Done);
    assert!(server.hits().contains(&step));
    assert!(!server.hits().iter().any(|h| h.ends_with(".wrl")));
    assert!(
        under(
            tmp.path(),
            "models/10.0.8/LED_SMD.3dshapes/LED_0603_1608Metric.step"
        )
        .exists()
    );
}

#[test]
fn failed_model_download_reports_network() {
    let server = Server::start();
    let (tmp, lib) = official(&server);
    let fetch = lib.fetch_model("Capacitor_SMD:C_0603_1608Metric").unwrap();
    let st = lib.wait(fetch.job_id.unwrap(), WAIT);
    assert_eq!(st.state, JobState::Failed);
    assert!(
        st.error.as_deref().unwrap().contains("404"),
        "{:?}",
        st.error
    );
    assert!(leftovers(&tmp.path().join("models")).is_empty());
    assert_eq!(
        lib.footprint("Capacitor_SMD:C_0603_1608Metric")
            .unwrap()
            .model,
        ModelState::Downloadable
    );
}

#[test]
fn folder_model_is_available_locally() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("libs");
    let fx = Path::new(FIXTURES);
    for (lib_dir, file) in [
        ("Resistor_SMD.pretty", "R_0603_1608Metric.kicad_mod"),
        ("Capacitor_SMD.pretty", "C_0603_1608Metric.kicad_mod"),
        ("LED_SMD.pretty", "LED_0603_1608Metric.kicad_mod"),
        ("Package_TO_SOT_SMD.pretty", "SOT-23.kicad_mod"),
    ] {
        fs::create_dir_all(root.join(lib_dir)).unwrap();
        fs::copy(fx.join(lib_dir).join(file), root.join(lib_dir).join(file)).unwrap();
    }
    // KiCad's own layout: <root>/3dmodels/<Lib>.3dshapes/…
    let r = under(
        &root,
        "3dmodels/Resistor_SMD.3dshapes/R_0603_1608Metric.step",
    );
    fs::create_dir_all(r.parent().unwrap()).unwrap();
    fs::write(&r, b"r").unwrap();
    // A .3dshapes folder next to the .pretty one; a .wrl is used when no .step exists.
    let led = under(&root, "LED_SMD.3dshapes/LED_0603_1608Metric.wrl");
    fs::create_dir_all(led.parent().unwrap()).unwrap();
    fs::write(&led, b"led").unwrap();

    let lib = Library::open(&tmp.path().join("data"));
    let job = lib.add_folder(root.clone()).unwrap();
    assert_eq!(lib.wait(job, WAIT).state, JobState::Done);

    let available = |p: &Path| ModelState::Available {
        path: p.to_string_lossy().into_owned(),
    };
    assert_eq!(
        lib.footprint("Resistor_SMD:R_0603_1608Metric")
            .unwrap()
            .model,
        available(&r)
    );
    assert_eq!(
        lib.footprint("LED_SMD:LED_0603_1608Metric").unwrap().model,
        available(&led)
    );
    assert_eq!(
        lib.fetch_model("Resistor_SMD:R_0603_1608Metric")
            .unwrap()
            .path
            .as_deref(),
        r.to_str()
    );
    assert_eq!(
        lib.footprint("Capacitor_SMD:C_0603_1608Metric")
            .unwrap()
            .model,
        ModelState::NotInLibrary
    );
    assert_eq!(
        lib.fetch_model("Capacitor_SMD:C_0603_1608Metric")
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        lib.footprint("Package_TO_SOT_SMD:SOT-23").unwrap().model,
        ModelState::NoModel
    );
    assert_eq!(
        lib.fetch_model("Package_TO_SOT_SMD:SOT-23")
            .unwrap_err()
            .code,
        ErrorCode::NotFound
    );
    assert_eq!(
        lib.footprint("Nope:Nothing").unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn overview_names_the_models_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let lib = Library::open(tmp.path());
    let dir = lib.list().unwrap().models_dir;
    assert_eq!(Path::new(&dir), tmp.path().join("models"));
}
