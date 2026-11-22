//! Materialises the NC-UI application directory from the built web frontend.
//!
//! The generated directory is a build artifact: it is regenerated whenever a
//! file under the web dist is newer than the copied entry page. It never lives
//! in the source tree and never inside G:/nc-ui.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MANIFEST: &str = include_str!("../assets/ncui.app.json");

/// Prepare `out_root/zcode-desktop` and return its path.
pub fn prepare(web_dist: &Path, out_root: &Path) -> Result<PathBuf, String> {
    if !web_dist.join("index.html").is_file() {
        return Err(format!(
            "web frontend build not found at {} (run `bun run --filter @zcode/web build` first)",
            web_dist.display()
        ));
    }
    let app_dir = out_root.join("zcode-desktop");
    let public = app_dir.join("public");
    if needs_refresh(web_dist, &public) {
        if public.exists() {
            fs::remove_dir_all(&public)
                .map_err(|error| format!("cannot clear {}: {error}", public.display()))?;
        }
        fs::create_dir_all(&public)
            .map_err(|error| format!("cannot create {}: {error}", public.display()))?;
        copy_tree(web_dist, &public)?;
    }
    let manifest = app_dir.join("ncui.app.json");
    let current = fs::read_to_string(&manifest).unwrap_or_default();
    if current != MANIFEST {
        fs::create_dir_all(&app_dir)
            .map_err(|error| format!("cannot create {}: {error}", app_dir.display()))?;
        fs::write(&manifest, MANIFEST)
            .map_err(|error| format!("cannot write {}: {error}", manifest.display()))?;
    }
    if !public.join("index.html").is_file() {
        return Err(format!(
            "entry page missing after staging: {}",
            public.display()
        ));
    }
    Ok(app_dir)
}

fn needs_refresh(source: &Path, target: &Path) -> bool {
    let Ok(target_time) = fs::metadata(target.join("index.html")).and_then(|meta| meta.modified())
    else {
        return true;
    };
    match newest(source) {
        Some(source_time) => source_time > target_time,
        None => true,
    }
}

fn newest(dir: &Path) -> Option<SystemTime> {
    let mut latest: Option<SystemTime> = None;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(entries) = fs::read_dir(&path) else {
            return None;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                return None;
            };
            if meta.is_dir() {
                pending.push(entry.path());
            } else if meta.is_file() {
                if let Ok(modified) = meta.modified() {
                    if latest.is_none_or(|current| modified > current) {
                        latest = Some(modified);
                    }
                }
            }
        }
    }
    latest
}

fn copy_tree(source: &Path, target: &Path) -> Result<(), String> {
    for entry in fs::read_dir(source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?
    {
        let entry = entry
            .map_err(|error| format!("cannot read an entry in {}: {error}", source.display()))?;
        let kind = entry
            .file_type()
            .map_err(|error| format!("cannot stat {}: {error}", entry.path().display()))?;
        let destination = target.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir_all(&destination)
                .map_err(|error| format!("cannot create {}: {error}", destination.display()))?;
            copy_tree(&entry.path(), &destination)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &destination).map_err(|error| {
                format!(
                    "cannot copy {} to {}: {error}",
                    entry.path().display(),
                    destination.display()
                )
            })?;
        }
    }
    Ok(())
}

/// The stable directory for generated app artifacts, independent of the source tree.
pub fn output_root() -> Result<PathBuf, String> {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let native_root = crate_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "cannot locate the native workspace root".to_owned())?;
    let configured = std::env::var("ZCODE_NCUI_APP_DIR")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| native_root.join("target").join("ncui-app"));
    fs::create_dir_all(&configured)
        .map_err(|error| format!("cannot create {}: {error}", configured.display()))?;
    Ok(configured)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid_for_ncui() {
        let root = std::env::temp_dir().join(format!("zcode-ncui-manifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp app dir");
        fs::write(root.join("ncui.app.json"), MANIFEST).expect("write manifest");
        let manifest = ncui_app::AppManifest::load(&root).expect("manifest must load");
        assert_eq!(manifest.name, "zcode-desktop");
        assert_eq!(manifest.entry, "index.html");
        assert_eq!(manifest.assets, "public");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prepare_copies_the_frontend_and_manifest() {
        let root = std::env::temp_dir().join(format!("zcode-ncui-appdir-{}", std::process::id()));
        let web = root.join("web");
        let out = root.join("out");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&web).expect("create web dist");
        fs::write(web.join("index.html"), "<html></html>").expect("write entry");
        let app = prepare(&web, &out).expect("prepare app dir");
        assert!(app.join("ncui.app.json").is_file());
        assert!(app.join("public").join("index.html").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prepare_rejects_a_missing_frontend() {
        let root = std::env::temp_dir().join(format!("zcode-ncui-missing-{}", std::process::id()));
        let error = prepare(&root.join("absent"), &root).expect_err("must fail");
        assert!(error.contains("web frontend build not found"));
    }
}
