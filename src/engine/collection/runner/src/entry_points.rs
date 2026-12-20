// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The entry points that the manifests of a scan declare and the file layout shows (#2040,
//! AD-1140). The core reads them for the Explorer only. A manifest that cannot be read is named in
//! `unread`; the list is then unknown, never empty. A language without a reader has no list.

use std::collections::BTreeSet;

use archkeel_facts::cargo::{CargoMetadataState, CargoTargetKind};
use archkeel_facts::data::entry_points::{
    EntryBasis, EntryEvidence, EntryKind, EntryPoint, EntryPoints,
};
use archkeel_facts::envelope::Profile;
use archkeel_python_collector::{Script, ScriptTable};
use serde_json::Value;

use crate::repository::Root;

/// The largest manifest that the scan reads.
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
/// The most manifests that the scan reads in one tree.
const MAX_MANIFESTS: usize = 500;

/// How this profile discovers executable entry points.
pub(crate) enum Reader {
    Scripts,
    CargoTargets,
    PackageManifests,
}

/// The entry points of the scan, or `None` when no reader exists for its language.
/// `files` holds the module and the path of each scanned file.
pub(crate) fn read(
    root: &Root,
    manifest: Option<&str>,
    profile: Profile,
    files: &[(&str, &str)],
    cargo: Option<&CargoMetadataState>,
) -> Option<EntryPoints> {
    let mut found = EntryPoints::default();
    let scope = manifest.and_then(|path| path.rsplit_once('/').map(|(dir, _)| dir));
    match crate::producer::registered(profile).entries? {
        Reader::Scripts => python(
            root,
            manifest.unwrap_or("pyproject.toml"),
            files,
            &mut found,
        ),
        Reader::CargoTargets => cargo_targets(root, scope, cargo, &mut found),
        Reader::PackageManifests => each_manifest(root, files, scope, &mut found),
    }
    Some(found)
}

fn declared(
    kind: EntryKind,
    name: &str,
    target: Option<&str>,
    path: &str,
    key: String,
) -> EntryPoint {
    EntryPoint {
        kind,
        basis: EntryBasis::Declared,
        name: name.to_owned(),
        target: target.map(str::to_owned),
        evidence: EntryEvidence {
            path: path.to_owned(),
            key: Some(key),
        },
    }
}

fn observed(kind: EntryKind, name: &str, path: &str) -> EntryPoint {
    EntryPoint {
        kind,
        basis: EntryBasis::Observed,
        name: name.to_owned(),
        target: Some(path.to_owned()),
        evidence: EntryEvidence {
            path: path.to_owned(),
            key: None,
        },
    }
}

fn script_entry(script: &Script, manifest: &str) -> EntryPoint {
    let (kind, table) = match script.table {
        ScriptTable::Console => (EntryKind::PythonScript, "project.scripts"),
        ScriptTable::Gui => (EntryKind::PythonGuiScript, "project.gui-scripts"),
    };
    let key = format!("{table}.{}", script.name);
    declared(kind, &script.name, Some(&script.target), manifest, key)
}

fn python(root: &Root, manifest: &str, files: &[(&str, &str)], found: &mut EntryPoints) {
    match root.path().to_str() {
        Some(text) => match archkeel_python_collector::scripts(text, manifest) {
            Ok(scripts) => found
                .entries
                .extend(scripts.iter().map(|script| script_entry(script, manifest))),
            Err(why) => found.unread.push(format!("{manifest}: {why}")),
        },
        None => found
            .unread
            .push("pyproject.toml: the root is not UTF-8".to_owned()),
    }
    for (module, path) in files {
        if path.rsplit('/').next() == Some("__main__.py") {
            found
                .entries
                .push(observed(EntryKind::PythonMainModule, module, path));
        }
    }
}

/// Map Cargo binary targets from the shared `cargo metadata` snapshot (single basis: `CargoTarget`).
fn cargo_targets(
    root: &Root,
    scope: Option<&str>,
    cargo: Option<&CargoMetadataState>,
    found: &mut EntryPoints,
) {
    let snapshot = match cargo {
        Some(CargoMetadataState::Available(snapshot)) => snapshot,
        Some(CargoMetadataState::Unavailable { cause, next_action }) => {
            found
                .unread
                .push(format!("{cause}. Next action: {next_action}"));
            return;
        }
        Some(CargoMetadataState::NotProvided) | None => {
            found
                .unread
                .push("Cargo metadata was not provided".to_owned());
            return;
        }
    };
    found.unread.extend(
        snapshot
            .unread_configs
            .iter()
            .map(|problem| format!("{}: {}", problem.file, problem.reason)),
    );
    let mut seen_manifests = BTreeSet::new();
    let mut seen_entries = BTreeSet::new();
    for workspace in &snapshot.workspaces {
        let members: BTreeSet<&str> = workspace
            .workspace_members
            .iter()
            .map(String::as_str)
            .collect();
        for pkg in workspace
            .packages
            .iter()
            .filter(|pkg| members.contains(pkg.id.as_str()))
        {
            record_package_bins(
                root,
                scope,
                pkg,
                &mut seen_manifests,
                &mut seen_entries,
                found,
            );
        }
    }
}

fn record_package_bins(
    root: &Root,
    scope: Option<&str>,
    pkg: &archkeel_facts::cargo::CargoPackage,
    seen_manifests: &mut BTreeSet<String>,
    seen_entries: &mut BTreeSet<(String, String)>,
    found: &mut EntryPoints,
) {
    let Some(dir) = pkg.dir.as_deref() else {
        return;
    };
    if scope.is_some_and(|base| !archkeel_source::paths::within(base, dir)) {
        return;
    }
    let manifest_rel = if dir.is_empty() {
        "Cargo.toml".to_owned()
    } else {
        format!("{dir}/Cargo.toml")
    };
    if seen_manifests.insert(manifest_rel.clone()) {
        record_manifest_digest(root, &manifest_rel, found);
    }
    for target in pkg
        .targets
        .iter()
        .filter(|target| target.kinds.contains(&CargoTargetKind::Bin))
    {
        if !seen_entries.insert((manifest_rel.clone(), target.name.clone())) {
            continue;
        }
        found.entries.push(EntryPoint {
            kind: EntryKind::CargoBin,
            basis: EntryBasis::CargoTarget,
            name: target.name.clone(),
            target: target.rel_path.clone(),
            evidence: EntryEvidence {
                path: manifest_rel.clone(),
                key: Some(format!("target.bin={}", target.name)),
            },
        });
    }
}

fn record_manifest_digest(root: &Root, manifest_rel: &str, found: &mut EntryPoints) {
    match root.read(manifest_rel, MAX_MANIFEST_BYTES) {
        Ok(Some((identity, bytes))) if identity == manifest_rel => {
            found.manifest_digests.insert(
                manifest_rel.to_owned(),
                archkeel_facts::identity::sha256_hex(&bytes),
            );
        }
        Ok(Some(_)) => {}
        Ok(None) => found.unread.push(format!("{manifest_rel}: cannot be read")),
        Err(_) => found.unread.push(format!(
            "{manifest_rel}: more than {MAX_MANIFEST_BYTES} bytes"
        )),
    }
}

/// Stop at the selected project, even when a parent package also declares commands.
fn each_manifest(
    root: &Root,
    files: &[(&str, &str)],
    scope: Option<&str>,
    found: &mut EntryPoints,
) {
    let name = "package.json";
    let mut dirs = BTreeSet::from([scope.unwrap_or_default()]);
    for (_, file) in files {
        let mut dir = *file;
        while let Some((above, _)) = dir.rsplit_once('/') {
            if scope.is_some_and(|base| !archkeel_source::paths::within(base, above)) {
                break;
            }
            dirs.insert(above);
            dir = above;
        }
    }
    let mut manifests = 0;
    for dir in dirs {
        let path = if dir.is_empty() {
            name.to_owned()
        } else {
            format!("{dir}/{name}")
        };
        if !root.is_file(&path) {
            continue;
        }
        manifests += 1;
        if manifests > MAX_MANIFESTS {
            found
                .unread
                .push(format!("{path}: more than {MAX_MANIFESTS} manifests"));
            break;
        }
        match root.read(&path, MAX_MANIFEST_BYTES) {
            Ok(Some((identity, bytes))) => match String::from_utf8(bytes) {
                Ok(text) => {
                    if identity == path {
                        found.manifest_digests.insert(
                            path.clone(),
                            archkeel_facts::identity::sha256_hex(text.as_bytes()),
                        );
                    }
                    package(&path, &text, found);
                }
                Err(_) => found.unread.push(format!("{path}: not UTF-8")),
            },
            Ok(None) => found.unread.push(format!("{path}: cannot be read")),
            Err(_) => found
                .unread
                .push(format!("{path}: more than {MAX_MANIFEST_BYTES} bytes")),
        }
    }
}

/// The command that npm installs for a name: the part after the last `/`, so `@acme/tool` is `tool`.
fn command(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// The `bin` and `main` keys of a `package.json`.
fn package(path: &str, text: &str, found: &mut EntryPoints) {
    let Ok(Value::Object(manifest)) = serde_json::from_str::<Value>(text) else {
        found.unread.push(format!("{path}: cannot be parsed"));
        return;
    };
    let package = manifest.get("name").and_then(Value::as_str);
    match manifest.get("bin") {
        None => {}
        Some(Value::String(file)) => {
            let name = command(package.unwrap_or(file));
            found.entries.push(declared(
                EntryKind::PackageBin,
                name,
                Some(file),
                path,
                "bin".to_owned(),
            ));
        }
        Some(Value::Object(bins)) => {
            for (name, file) in bins {
                match file.as_str() {
                    Some(file) => found.entries.push(declared(
                        EntryKind::PackageBin,
                        command(name),
                        Some(file),
                        path,
                        format!("bin.{name}"),
                    )),
                    None => found
                        .unread
                        .push(format!("{path}: bin.{name} is not a string")),
                }
            }
        }
        Some(_) => found
            .unread
            .push(format!("{path}: bin is not a string or an object")),
    }
    match manifest.get("main") {
        None => {}
        Some(Value::String(file)) => found.entries.push(declared(
            EntryKind::PackageMain,
            package.unwrap_or(file),
            Some(file),
            path,
            "main".to_owned(),
        )),
        Some(_) => found.unread.push(format!("{path}: main is not a string")),
    }
}

#[cfg(test)]
#[path = "../tests/unit/entry_points_tests.rs"]
mod tests;
