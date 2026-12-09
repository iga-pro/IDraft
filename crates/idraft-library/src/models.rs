//! 3D models of footprints: where the file is, or where to download it.

use std::path::{Component, Path, PathBuf};

use idraft_core::error::{CoreError, ErrorCode};
use idraft_core::library::{FootprintDetails, JobKind, ModelFetch, ModelState, SourceKind};
use idraft_kicad::footprint::Footprint;
use idraft_kicad::view::footprint_view;
use rusqlite::OptionalExtension;

use crate::Library;
use crate::db::{decompress, sql_error};
use crate::jobs::Task;
use crate::library::SourceRow;
use crate::official::model_url;

/// Variables KiCad uses for its model folder (`${KICAD10_3DMODEL_DIR}`, …).
fn model_rel(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("${")?;
    let (var, rel) = rest.split_once("}/")?;
    let known = var == "KISYS3DMOD"
        || var
            .strip_prefix("KICAD")
            .and_then(|v| v.strip_suffix("_3DMODEL_DIR"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    known.then_some(rel)
}

/// A relative path that stays inside the folder it is joined to. `:` and `\`
/// are refused too: joined part by part on Windows, `C:x` would replace the
/// folder and `a\..` would climb out of it.
fn safe_rel(rel: &str) -> bool {
    let p = Path::new(rel);
    !rel.is_empty()
        && !rel.contains([':', '\\'])
        && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// `base` joined with a `/`-separated relative path, one part at a time, so
/// the result uses the platform's separator throughout (Windows).
fn join_rel(base: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .filter(|c| !c.is_empty())
        .fold(base.to_path_buf(), |p, c| p.join(c))
}

/// `X.wrl` → `X.step`: the 3D view reads STEP; KiCad ships both.
fn as_step(rel: &str) -> Option<String> {
    let lower = rel.to_ascii_lowercase();
    lower
        .ends_with(".wrl")
        .then(|| format!("{}.step", &rel[..rel.len() - 4]))
}

/// Where a footprint's model is, or how to get it.
enum Resolved {
    State(ModelState),
    Download { url: String, dest: PathBuf },
}

impl Library {
    /// Where downloaded official 3D models are kept, one folder per version.
    pub fn models_dir(&self) -> PathBuf {
        self.data_dir().join("models")
    }

    fn footprint_row(&self, id: &str) -> Result<(String, SourceRow, Footprint), CoreError> {
        let row: Option<(String, i64, Vec<u8>)> = self
            .conn()
            .query_row(
                "SELECT library, source_id, data FROM footprints WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(sql_error)?;
        let (library, source, data) = row.ok_or_else(|| {
            CoreError::new(
                ErrorCode::NotFound,
                format!("no footprint {id} in the libraries"),
            )
        })?;
        let source = self.source(source as u64)?;
        Ok((library, source, decompress(&data)?))
    }

    /// A footprint with its drawing and the state of its 3D model.
    pub fn footprint_details(&self, id: &str) -> Result<FootprintDetails, CoreError> {
        let (library, source, footprint) = self.footprint_row(id)?;
        let model = match self.resolve_model(&source, &footprint) {
            Resolved::State(s) => s,
            Resolved::Download { .. } => ModelState::Downloadable,
        };
        Ok(FootprintDetails {
            id: id.to_string(),
            library,
            view: footprint_view(&footprint),
            footprint,
            model,
        })
    }

    /// The model's local path, or a job that downloads it into the cache.
    pub fn fetch_model_of(&self, footprint_id: &str) -> Result<ModelFetch, CoreError> {
        let (_, source, footprint) = self.footprint_row(footprint_id)?;
        match self.resolve_model(&source, &footprint) {
            Resolved::State(ModelState::Available { path }) => Ok(ModelFetch {
                path: Some(path),
                job_id: None,
            }),
            Resolved::Download { url, dest } => Ok(ModelFetch {
                path: None,
                job_id: Some(self.enqueue(
                    JobKind::FetchModel,
                    Task::FetchModel { url, dest },
                    None,
                )),
            }),
            Resolved::State(ModelState::NoModel) => Err(CoreError::new(
                ErrorCode::NotFound,
                format!("footprint {footprint_id} has no 3D model"),
            )),
            Resolved::State(_) => Err(CoreError::new(
                ErrorCode::NotFound,
                format!("the 3D model of {footprint_id} is not in its library"),
            )),
        }
    }

    fn resolve_model(&self, source: &SourceRow, fp: &Footprint) -> Resolved {
        let Some(model) = fp.models.iter().find(|m| !m.hidden) else {
            return Resolved::State(ModelState::NoModel);
        };
        let available = |p: &Path| {
            Resolved::State(ModelState::Available {
                path: p.to_string_lossy().into_owned(),
            })
        };
        let not_here = Resolved::State(ModelState::NotInLibrary);
        match (model_rel(&model.path), source.kind) {
            (Some(rel), SourceKind::Official) => {
                let Some(version) = &source.version else {
                    return not_here;
                };
                let rel = as_step(rel).unwrap_or_else(|| rel.to_string());
                if !safe_rel(&rel) {
                    return not_here;
                }
                let dest = join_rel(&self.models_dir().join(version), &rel);
                if dest.is_file() {
                    available(&dest)
                } else {
                    Resolved::Download {
                        url: model_url(self.host(), version, &rel),
                        dest,
                    }
                }
            }
            (Some(rel), _) => {
                let Some(root) = source.path.as_deref().map(PathBuf::from) else {
                    return not_here;
                };
                let names: Vec<String> =
                    as_step(rel).into_iter().chain([rel.to_string()]).collect();
                for name in names.iter().filter(|n| safe_rel(n)) {
                    for base in [root.join("3dmodels"), root.clone()] {
                        let candidate = join_rel(&base, name);
                        if candidate.is_file() {
                            return available(&candidate);
                        }
                    }
                }
                not_here
            }
            (None, _) => {
                // A plain path: absolute, or relative to the source folder.
                let p = Path::new(&model.path);
                let candidate = if p.is_absolute() {
                    Some(p.to_path_buf())
                } else {
                    source
                        .path
                        .as_deref()
                        .filter(|_| safe_rel(&model.path))
                        .map(|root| join_rel(Path::new(root), &model.path))
                };
                match candidate {
                    Some(c) if c.is_file() => available(&c),
                    _ => not_here,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::safe_rel;

    #[test]
    fn safe_rel_keeps_paths_inside() {
        assert!(safe_rel("Resistor_SMD.3dshapes/R_0603_1608Metric.step"));
        for bad in [
            "",
            "../x.step",
            "a/../../x.step",
            "/etc/x.step",
            // A drive-relative part would replace the base when joined on Windows.
            "Lib.3dshapes/C:evil.step",
            "Lib.3dshapes\\..\\..\\x.step",
        ] {
            assert!(!safe_rel(bad), "{bad}");
        }
    }
}
