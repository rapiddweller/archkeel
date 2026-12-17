// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The Cargo targets of one manifest: the declared ones and the ones that Cargo discovers by
//! folder, each with the file that starts its module tree.

use crate::manifest::{Manifest, Target, TargetKind};
use crate::paths::normalize;
use archkeel_source::paths::join;

/// Whether a manifest path is the default root file of a binary. A bin with that path is the main
/// binary of a package without a library, whatever its name: `fd-find` names its bin `fd`.
pub(super) fn is_default_main(path: &str) -> bool {
    path.trim_start_matches("./") == "src/main.rs"
}

/// The module name of a target that is not the main one: `crate.bin_tool`, `crate.build_script`.
pub(super) fn secondary(package: &str, target: &Target) -> String {
    let name: String = target
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    match target.kind {
        TargetKind::Build => format!("{package}.build_script"),
        kind => format!("{package}.{}_{name}", kind.word()),
    }
}

/// The targets that the manifest names and the files that Cargo finds by its conventions,
/// each with its path relative to the source tree. A target whose file is missing is left out;
/// the missing file is a gap in the walk, not here.
pub(super) fn declared(manifest: &Manifest, dir: &str, files: &[String]) -> Vec<(Target, String)> {
    let mut targets: Vec<Target> = Vec::new();
    let lib = manifest
        .lib_path
        .clone()
        .unwrap_or_else(|| "src/lib.rs".to_owned());
    targets.push(Target {
        kind: TargetKind::Lib,
        name: manifest.package.clone(),
        path: lib,
    });
    targets.extend(manifest.bins.iter().cloned());
    targets.extend(manifest.extra.iter().cloned());
    // A `[[bin]]` that names `src/main.rs` replaces the default binary of the package (#1952).
    if !manifest.bins.iter().any(|bin| is_default_main(&bin.path)) {
        targets.push(Target {
            kind: TargetKind::Bin,
            name: manifest.package.clone(),
            path: "src/main.rs".to_owned(),
        });
    }
    for (kind, folder) in [
        (TargetKind::Bin, "src/bin"),
        (TargetKind::Test, "tests"),
        (TargetKind::Example, "examples"),
        (TargetKind::Bench, "benches"),
    ] {
        targets.extend(discovered(kind, folder, &join(dir, folder), files));
    }
    match &manifest.build {
        Some(Some(path)) => targets.push(Target {
            kind: TargetKind::Build,
            name: "build".to_owned(),
            path: path.clone(),
        }),
        Some(None) => targets.push(Target {
            kind: TargetKind::Build,
            name: "build".to_owned(),
            path: "build.rs".to_owned(),
        }),
        None => {}
    }
    let mut seen = Vec::new();
    let mut resolved = Vec::new();
    for target in targets {
        let Some(rel) = normalize(&join(dir, &target.path)) else {
            continue;
        };
        if files.contains(&rel) && !seen.contains(&rel) {
            seen.push(rel.clone());
            resolved.push((target, rel));
        }
    }
    resolved
}

/// The targets that Cargo finds in `folder`: `folder/name.rs` and `folder/name/main.rs`.
fn discovered(kind: TargetKind, folder: &str, below: &str, files: &[String]) -> Vec<Target> {
    let prefix = format!("{below}/");
    let mut found = Vec::new();
    for file in files {
        let Some(rest) = file.strip_prefix(&prefix) else {
            continue;
        };
        let name = match rest.split('/').collect::<Vec<_>>()[..] {
            [leaf] => leaf.strip_suffix(".rs"),
            [name, "main.rs"] => Some(name),
            _ => None,
        };
        if let Some(name) = name {
            let path = rest.to_owned();
            found.push(Target {
                kind,
                name: name.to_owned(),
                path: format!("{folder}/{path}"),
            });
        }
    }
    found
}
