//! Stage the pet packs into the webview's asset directory before Tauri embeds it.

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Deserialize)]
struct Catalog {
    pets: Vec<String>,
}

#[derive(Deserialize)]
struct Manifest {
    spine: SpineFiles,
}

#[derive(Deserialize)]
struct SpineFiles {
    skeleton: String,
    atlas: String,
}

fn main() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo = crate_dir
        .parent()
        .and_then(Path::parent)
        .expect("crate is at <repo>/crates/remi-desktop");
    let source = repo.join("assets/pets");
    let output = crate_dir.join("ui/assets");

    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", output.display());
    stage_assets(&source, &output).unwrap_or_else(|err| panic!("staging pet packs: {err}"));
    tauri_build::build();
}

fn stage_assets(source: &Path, output: &Path) -> Result<(), String> {
    let index = Path::new("index.json");
    let index_source = source.join(index);
    println!("cargo:rerun-if-changed={}", index_source.display());
    let catalog: Catalog = read_json(&index_source)?;
    if catalog.pets.is_empty() {
        return Err("pet catalog is empty".into());
    }
    let mut files = BTreeSet::from([index.to_path_buf()]);
    let mut ids = BTreeSet::new();
    for id in &catalog.pets {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(format!("invalid pet ID {id:?}"));
        }
        if !ids.insert(id) {
            return Err(format!("duplicate pet ID {id:?}"));
        }
        let pack = Path::new(id);
        println!("cargo:rerun-if-changed={}", source.join(pack).display());
        let manifest_path = pack.join("pet.json");
        let manifest_source = source.join(&manifest_path);
        println!("cargo:rerun-if-changed={}", manifest_source.display());
        let manifest: Manifest = read_json(&manifest_source)?;
        let skeleton = pack.join(asset_path(&manifest.spine.skeleton)?);
        let atlas = pack.join(asset_path(&manifest.spine.atlas)?);
        let atlas_source = source.join(&atlas);
        println!("cargo:rerun-if-changed={}", atlas_source.display());
        let text = fs::read_to_string(&atlas_source)
            .map_err(|err| format!("reading {}: {err}", atlas_source.display()))?;
        let pages = atlas_pages(&text);
        if pages.is_empty() {
            return Err(format!("{} has no atlas pages", atlas_source.display()));
        }
        let atlas_dir = atlas.parent().expect("atlas path is relative to a pack");
        for page in pages {
            files.insert(atlas_dir.join(asset_path(page)?));
        }
        files.extend([manifest_path, skeleton, atlas]);
    }
    let bundle = output.join("pets");
    let mut watched_dirs = BTreeSet::new();
    for path in &files {
        let src = source.join(path);
        println!("cargo:rerun-if-changed={}", src.display());
        if let Some(parent) = src.parent()
            && watched_dirs.insert(parent.to_path_buf())
        {
            println!("cargo:rerun-if-changed={}", parent.display());
        }
        if !src.is_file() {
            return Err(format!("missing asset {}", src.display()));
        }
    }
    println!("cargo:rerun-if-changed={}", bundle.display());
    fs::create_dir_all(&bundle).map_err(|err| format!("creating {}: {err}", bundle.display()))?;
    remove_stale(&bundle, &bundle, &files)?;
    for path in &files {
        let src = source.join(path);
        let bytes = fs::read(&src).map_err(|err| format!("reading {}: {err}", src.display()))?;
        write_if_changed(&bundle.join(path), &bytes)?;
    }
    for legacy in ["gif", "remi.json", "remi.atlas", "remi.png"] {
        let path = output.join(legacy);
        let result = if legacy == "gif" {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        if let Err(err) = result
            && err.kind() != ErrorKind::NotFound
        {
            return Err(format!("removing {}: {err}", path.display()));
        }
    }
    Ok(())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = fs::read(path).map_err(|err| format!("reading {}: {err}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|err| format!("parsing {}: {err}", path.display()))
}

fn asset_path(path: &str) -> Result<&Path, String> {
    if path.contains(['\\', ':', '?', '#', '%'])
        || path
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
    {
        return Err(format!("expected a pack-relative asset path, got {path:?}"));
    }
    Ok(Path::new(path))
}

/// The atlas begins with optional key/value metadata. Each image page starts with a filename
/// and a blank line separates it from the previous page's region entries.
fn atlas_pages(text: &str) -> Vec<&str> {
    let mut at_page = true;
    let mut pages = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            at_page = true;
        } else if at_page && !line.contains(':') {
            pages.push(line);
            at_page = false;
        }
    }
    pages
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|existing| existing == bytes) {
        return Ok(());
    }
    let parent = path.parent().expect("bundle file has a parent");
    fs::create_dir_all(parent).map_err(|err| format!("creating {}: {err}", parent.display()))?;
    fs::write(path, bytes).map_err(|err| format!("writing {}: {err}", path.display()))
}

fn remove_stale(root: &Path, dir: &Path, files: &BTreeSet<PathBuf>) -> Result<bool, String> {
    let mut empty = true;
    let entries = fs::read_dir(dir).map_err(|err| format!("reading {}: {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("reading {}: {err}", dir.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|err| format!("reading {}: {err}", path.display()))?;
        if file_type.is_dir() {
            if remove_stale(root, &path, files)? {
                fs::remove_dir(&path)
                    .map_err(|err| format!("removing {}: {err}", path.display()))?;
            } else {
                empty = false;
            }
        } else if files.contains(path.strip_prefix(root).expect("entry within bundle")) {
            empty = false;
        } else {
            fs::remove_file(&path).map_err(|err| format!("removing {}: {err}", path.display()))?;
        }
    }
    Ok(empty)
}
