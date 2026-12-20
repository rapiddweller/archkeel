// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Select ambient Rust inputs once. Cargo and module declarations can name further files.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::refusal::Refusal;

pub(super) struct CargoFiles {
    pub(super) manifests: BTreeSet<PathBuf>,
    pub(super) discovery_files: Option<BTreeSet<String>>,
}

pub(super) fn select(
    real_root: &Path,
    scan_roots: &[String],
    excluded: &[String],
) -> Result<CargoFiles, Refusal> {
    let mut manifests = BTreeSet::new();
    let roots: Vec<_> = scan_roots.iter().map(|r| real_root.join(r)).collect();
    for base in &roots {
        if let Some(path) = nearest_manifest(real_root, base).and_then(|m| m.canonicalize().ok()) {
            manifests.insert(path);
        }
    }
    // A standalone collector oracle can receive an unpacked snapshot without Git.
    #[cfg(any(test, feature = "oracle"))]
    if crate::git::root(real_root).is_err() {
        for base in &roots {
            collect_nested_manifests(base, &mut manifests);
        }
        return Ok(CargoFiles {
            manifests,
            discovery_files: None,
        });
    }
    let mut discovery_files = BTreeSet::new();
    for path in crate::git::project_files(
        real_root,
        &["**/Cargo.toml".to_owned(), "**/*.rs".to_owned()],
    )? {
        let rel = Path::new(&path);
        if excluded.iter().any(|dir| rel.starts_with(dir)) {
            continue;
        }
        if path.ends_with(".rs") {
            discovery_files.insert(path);
            continue;
        }
        let file = real_root.join(rel);
        let in_scope = roots.iter().any(|base| {
            file.strip_prefix(base)
                .is_ok_and(|suffix| !suffix.iter().any(ignored_directory))
        });
        if in_scope && file.is_file() && file.canonicalize().is_ok_and(|real| real == file) {
            discovery_files.insert(path);
            manifests.insert(file);
        }
    }
    Ok(CargoFiles {
        manifests,
        discovery_files: Some(discovery_files),
    })
}

pub(crate) fn nearest_manifest(repo_root: &Path, start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .take_while(|dir| dir.starts_with(repo_root))
        .map(|dir| dir.join("Cargo.toml"))
        .find(|path| path.is_file())
}

fn ignored_directory(name: &std::ffi::OsStr) -> bool {
    matches!(
        name.to_str(),
        Some(".git" | "target" | "node_modules" | ".venv" | "venv" | "dist")
    )
}

#[cfg(any(test, feature = "oracle"))]
fn collect_nested_manifests(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_dir() && !ignored_directory(&entry.file_name()) {
            collect_nested_manifests(&entry.path(), out);
        } else if ft.is_file() && entry.file_name() == "Cargo.toml" {
            out.insert(entry.path());
        }
    }
}
