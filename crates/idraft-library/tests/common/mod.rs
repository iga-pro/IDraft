//! Test helpers: a tiny HTTP server and KiCad-like `.tar.gz` archives.
#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flate2::Compression;
use flate2::write::GzEncoder;

pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/search");

#[derive(Clone)]
struct Route {
    status: u16,
    body: Vec<u8>,
    delay: Duration,
    /// Claim this many extra bytes, then close: a connection cut mid-body.
    missing: usize,
}

/// Serves fixed responses on 127.0.0.1; unknown paths get 404.
pub struct Server {
    pub url: String,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    hits: Arc<Mutex<Vec<String>>>,
}

impl Server {
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let routes: Arc<Mutex<HashMap<String, Route>>> = Arc::default();
        let hits: Arc<Mutex<Vec<String>>> = Arc::default();
        let (r, h) = (routes.clone(), hits.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (r, h) = (r.clone(), h.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() {
                        return;
                    }
                    let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                    loop {
                        let mut header = String::new();
                        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                            break;
                        }
                    }
                    h.lock().unwrap().push(path.clone());
                    let route = r.lock().unwrap().get(&path).cloned().unwrap_or(Route {
                        status: 404,
                        body: b"not found".to_vec(),
                        delay: Duration::ZERO,
                        missing: 0,
                    });
                    std::thread::sleep(route.delay);
                    let head = format!(
                        "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        route.status,
                        route.body.len() + route.missing
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&route.body);
                });
            }
        });
        Server { url, routes, hits }
    }

    pub fn route(&self, path: &str, status: u16, body: impl Into<Vec<u8>>) {
        self.slow_route(path, status, body, Duration::ZERO);
    }

    pub fn slow_route(&self, path: &str, status: u16, body: impl Into<Vec<u8>>, delay: Duration) {
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status,
                body: body.into(),
                delay,
                missing: 0,
            },
        );
    }

    /// Sends the first half of `body` under a Content-Length for all of it,
    /// then closes the connection.
    pub fn cut_route(&self, path: &str, body: impl Into<Vec<u8>>) {
        let mut body = body.into();
        let missing = body.len() - body.len() / 2;
        body.truncate(body.len() / 2);
        self.routes.lock().unwrap().insert(
            path.to_string(),
            Route {
                status: 200,
                body,
                delay: Duration::ZERO,
                missing,
            },
        );
    }

    pub fn hits(&self) -> Vec<String> {
        self.hits.lock().unwrap().clone()
    }

    /// Serves the two KiCad archives of `version` built from the fixtures.
    pub fn serve_official(&self, version: &str) {
        for repo in ["kicad-symbols", "kicad-footprints"] {
            self.route(
                &archive_path(repo, version),
                200,
                kicad_archive(repo, version),
            );
        }
    }
}

pub fn archive_path(repo: &str, version: &str) -> String {
    format!("/kicad/libraries/{repo}/-/archive/{version}/{repo}-{version}.tar.gz")
}

/// `kicad-symbols-<v>/…` with the fixtures' symbol libraries and a LICENSE.md,
/// or `kicad-footprints-<v>/…` with the `.pretty` folders.
pub fn kicad_archive(repo: &str, version: &str) -> Vec<u8> {
    let top = format!("{repo}-{version}");
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut add = |rel: &str, data: &[u8]| {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, format!("{top}/{rel}"), data)
            .unwrap();
    };
    add(
        "LICENSE.md",
        format!("Test license for {repo} {version}\n").as_bytes(),
    );
    add("README.md", b"not a library");
    let suffix = if repo == "kicad-symbols" {
        ".kicad_symdir"
    } else {
        ".pretty"
    };
    for (rel, path) in files(Path::new(FIXTURES)) {
        if rel.split('/').next().is_some_and(|d| d.ends_with(suffix)) {
            add(&rel, &std::fs::read(path).unwrap());
        }
    }
    tar.into_inner().unwrap().finish().unwrap()
}

/// Files under `root`, sorted, with `/`-separated relative paths.
fn files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, p));
            }
        }
    }
    out.sort();
    out
}

/// Every file left in a folder (empty when it does not exist).
pub fn leftovers(dir: &Path) -> Vec<PathBuf> {
    if !dir.exists() {
        return Vec::new();
    }
    files(dir).into_iter().map(|(_, p)| p).collect()
}
