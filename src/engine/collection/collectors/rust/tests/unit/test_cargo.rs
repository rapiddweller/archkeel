// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test-only Cargo metadata helper using real `cargo metadata --no-deps --offline`.
//!
//! Never linked into non-test builds: `collectors/rust/src/` contains no child processes
//! and no TOML parser.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "test_cargo_lock.rs"]
mod lock;

use archkeel_facts::cargo::{
    CargoCited, CargoDependency, CargoDependencyKind, CargoEdition, CargoMetadataSnapshot,
    CargoMetadataState, CargoOverrides, CargoPackage, CargoTarget, CargoTargetKind, CargoWorkspace,
};
use lock::read_locks;
use serde_json::Value;

pub(crate) fn state_for(root: &str, scope_roots: &[String]) -> CargoMetadataState {
    let real_root = Path::new(root)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(root));
    let mut manifests = BTreeSet::new();
    for scope in scope_roots {
        let base = if scope.is_empty() || scope == "." {
            real_root.clone()
        } else {
            real_root.join(scope)
        };
        collect_manifests(&base, &mut manifests);
    }
    if manifests.is_empty() {
        return CargoMetadataState::Available(CargoMetadataSnapshot::default());
    }
    let mut workspaces = Vec::new();
    let mut seen_roots = BTreeSet::new();
    let mut lock_dirs = BTreeSet::new();
    let mut manifest_rels = Vec::new();
    for manifest in &manifests {
        let out = Command::new("cargo")
            .args([
                "metadata",
                "--no-deps",
                "--offline",
                "--format-version",
                "1",
            ])
            .arg("--manifest-path")
            .arg(manifest)
            .output()
            .expect("cargo metadata must run in unit tests");
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let first = stderr
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("cargo metadata failed");
            return CargoMetadataState::Unavailable {
                cause: format!("cargo metadata of {} failed: {first}", manifest.display()),
                next_action: "Fix fixture manifest.".to_owned(),
            };
        }
        let meta: Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
        let ws = parse_workspace(&meta, &real_root);
        if seen_roots.insert(ws.root_dir.clone()) {
            if let Some(rel) = rel_to_root(Path::new(&ws.root_dir), &real_root) {
                lock_dirs.insert(rel);
            }
            manifest_rels.extend(
                ws.packages
                    .iter()
                    .filter_map(|pkg| pkg.dir.as_deref())
                    .map(|dir| join_rel(dir, "Cargo.toml")),
            );
            workspaces.push(ws);
        }
    }
    let unread_configs = read_unread_configs(&real_root, &manifest_rels);
    let overrides = read_overrides(&real_root, &manifest_rels);
    let lock_files = read_locks(&real_root, &lock_dirs);
    CargoMetadataState::Available(CargoMetadataSnapshot {
        discovery_files: None,
        cargo_version: None,
        workspaces,
        unread_configs,
        overrides,
        lock_files,
    })
}

pub(crate) fn discover(
    root: &str,
    source: &mut archkeel_source::SourceTree,
    files: &[String],
    namespace: &str,
) -> crate::workspace::Workspace {
    let state = state_for(root, &[String::new()]);
    crate::workspace::from_cargo(&state, source, files, namespace)
}

fn collect_manifests(dir: &Path, out: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            collect_manifests(&path, out);
        } else if kind.is_file() && entry.file_name() == "Cargo.toml" {
            if let Ok(canon) = path.canonicalize() {
                out.insert(canon);
            }
        }
    }
}

fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn rel_to_root(path: &Path, real_root: &Path) -> Option<String> {
    let candidate = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let rel = candidate.strip_prefix(real_root).ok()?;
    Some(slash(rel).trim_matches('/').to_owned())
}

fn join_rel(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn parse_workspace(meta: &Value, real_root: &Path) -> CargoWorkspace {
    let root_dir = text(meta, "workspace_root")
        .map(|s| s.replace('\\', "/"))
        .unwrap_or_default();
    let rel_dir = rel_to_root(Path::new(&root_dir), real_root);
    let workspace_members = meta
        .get("workspace_members")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let packages = meta
        .get("packages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|pkg| parse_package(pkg, real_root))
        .collect();
    CargoWorkspace {
        root_dir,
        rel_dir,
        workspace_members,
        packages,
    }
}

fn parse_package(pkg: &Value, real_root: &Path) -> Option<CargoPackage> {
    let id = text(pkg, "id")?;
    let name = text(pkg, "name")?;
    let manifest_path = text(pkg, "manifest_path")?.replace('\\', "/");
    let version = text(pkg, "version").unwrap_or_default();
    let edition = match pkg.get("edition").and_then(Value::as_str) {
        Some("2015") => CargoEdition::Rust2015,
        Some("2018") => CargoEdition::Rust2018,
        Some("2021") => CargoEdition::Rust2021,
        Some("2024") => CargoEdition::Rust2024,
        Some(other) => CargoEdition::Unknown(other.to_owned()),
        None => CargoEdition::Rust2015,
    };
    let dir = Path::new(&manifest_path)
        .parent()
        .and_then(|p| rel_to_root(p, real_root));
    let targets = pkg
        .get("targets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| parse_target(t, real_root))
        .collect();
    let dependencies = pkg
        .get("dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| parse_dependency(d, real_root))
        .collect();
    let features = pkg
        .get("features")
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let declares_test_features = pkg
        .get("metadata")
        .and_then(|m| m.get("archkeel"))
        .and_then(|a| a.get("test-features"))
        .is_some();
    Some(CargoPackage {
        id,
        name,
        version,
        edition,
        manifest_path,
        dir,
        targets,
        dependencies,
        features,
        declares_test_features,
    })
}

fn parse_target(target: &Value, real_root: &Path) -> Option<CargoTarget> {
    let name = text(target, "name")?;
    let src_path = text(target, "src_path")?.replace('\\', "/");
    let kinds: Vec<CargoTargetKind> = target
        .get("kind")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|k| match k {
            "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" => CargoTargetKind::Lib,
            "proc-macro" => CargoTargetKind::ProcMacro,
            "bin" => CargoTargetKind::Bin,
            "test" => CargoTargetKind::Test,
            "example" => CargoTargetKind::Example,
            "bench" => CargoTargetKind::Bench,
            "custom-build" => CargoTargetKind::CustomBuild,
            _ => CargoTargetKind::Other,
        })
        .collect();
    let proc_macro = kinds.contains(&CargoTargetKind::ProcMacro)
        || target
            .get("crate_types")
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|v| v.as_str() == Some("proc-macro")));
    let rel_path = rel_to_root(Path::new(&src_path), real_root);
    Some(CargoTarget {
        name,
        kinds,
        proc_macro,
        src_path,
        rel_path,
    })
}

fn parse_dependency(dep: &Value, real_root: &Path) -> Option<CargoDependency> {
    let name = text(dep, "name")?;
    let rename = text(dep, "rename");
    let kind = match dep.get("kind").and_then(Value::as_str) {
        Some("dev") => CargoDependencyKind::Dev,
        Some("build") => CargoDependencyKind::Build,
        _ => CargoDependencyKind::Normal,
    };
    let path = text(dep, "path").map(|s| s.replace('\\', "/"));
    let dir = path
        .as_deref()
        .and_then(|p| rel_to_root(Path::new(p), real_root));
    Some(CargoDependency {
        name,
        rename,
        kind,
        path,
        dir,
        source: text(dep, "source"),
        req: text(dep, "req").unwrap_or_default(),
        registry: text(dep, "registry"),
    })
}

fn read_unread_configs(
    _root: &Path,
    _manifests: &[String],
) -> Vec<archkeel_facts::cargo::CargoProblem> {
    Vec::new()
}

fn read_overrides(root: &Path, manifests: &[String]) -> CargoOverrides {
    let mut found = CargoOverrides::default();
    walk_configs(root, "", &mut found);
    for rel in manifests {
        if let Ok(text) = std::fs::read_to_string(root.join(rel)) {
            scan_overrides(rel, &text, &mut found);
        }
    }
    found
}

fn walk_configs(root: &Path, dir: &str, found: &mut CargoOverrides) {
    let abs = if dir.is_empty() {
        root.to_owned()
    } else {
        root.join(dir)
    };
    let Ok(entries) = std::fs::read_dir(abs) else {
        return;
    };
    let is_cargo = dir == ".cargo" || dir.ends_with("/.cargo");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = join_rel(dir, &name);
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if is_cargo && (name == "config.toml" || name == "config") {
            record_config_override(&entry.path(), &rel, found);
        }
        if kind.is_dir() && name != ".git" && name != "target" {
            walk_configs(root, &rel, found);
        }
    }
}

fn record_config_override(path: &Path, rel: &str, found: &mut CargoOverrides) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    if text.contains("crates-io") || text.contains("replace-with") {
        found.all.get_or_insert_with(|| CargoCited {
            rel: rel.to_owned(),
            line: 1,
            excerpt: text.lines().next().unwrap_or("").trim().to_owned(),
            what: "A replacement of crates.io".to_owned(),
        });
    }
}

fn scan_overrides(rel: &str, text: &str, found: &mut CargoOverrides) {
    let mut section = "";
    for (idx, line) in text.lines().enumerate() {
        let line_no = i64::try_from(idx + 1).unwrap_or(i64::MAX);
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if let Some(h) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = h.trim();
            continue;
        }
        if section.starts_with("patch.") || section == "replace" {
            record_manifest_override(section, rel, line_no, trimmed, line.trim(), found);
        }
    }
}

fn record_manifest_override(
    section: &str,
    rel: &str,
    line_no: i64,
    trimmed: &str,
    excerpt: &str,
    found: &mut CargoOverrides,
) {
    let Some((lhs, _)) = trimmed.split_once('=') else {
        return;
    };
    let raw_key = lhs.trim().trim_matches(|c| c == '"' || c == '\'');
    let (key, what) = if section == "replace" {
        let tail = raw_key.rsplit_once('#').map_or(raw_key, |(_, t)| t);
        (
            tail.split([':', '@']).next().unwrap_or(raw_key),
            "A replace",
        )
    } else {
        (raw_key, "A patch")
    };
    found
        .packages
        .entry(key.to_owned())
        .or_insert_with(|| CargoCited {
            rel: rel.to_owned(),
            line: line_no,
            excerpt: excerpt.to_owned(),
            what: what.to_owned(),
        });
}

pub(crate) fn duplicate_package_state(ambiguous: bool) -> CargoMetadataState {
    let pkg = |id: &str, name: &str, kind: CargoTargetKind, file: &str| CargoPackage {
        id: id.to_owned(),
        name: name.to_owned(),
        version: "0.1.0".to_owned(),
        edition: CargoEdition::Rust2021,
        manifest_path: format!("/crates/{id}/Cargo.toml"),
        dir: Some(format!("crates/{id}")),
        targets: vec![CargoTarget {
            name: name.replace('-', "_"),
            kinds: vec![kind],
            proc_macro: false,
            src_path: format!("/crates/{id}/src/{file}"),
            rel_path: Some(format!("crates/{id}/src/{file}")),
        }],
        ..CargoPackage::default()
    };
    let dep = |kind: CargoDependencyKind, id: &str| CargoDependency {
        name: "base-crate".to_owned(),
        rename: Some("base".to_owned()),
        kind,
        path: Some(format!("/crates/{id}")),
        dir: Some(format!("crates/{id}")),
        source: None,
        req: "*".to_owned(),
        registry: None,
    };
    let mut app = pkg("app", "app", CargoTargetKind::Bin, "main.rs");
    app.dependencies
        .push(dep(CargoDependencyKind::Normal, "base"));
    if ambiguous {
        app.dependencies.push(dep(CargoDependencyKind::Dev, "two"));
    }
    CargoMetadataState::Available(CargoMetadataSnapshot {
        workspaces: vec![CargoWorkspace {
            root_dir: "/crates".to_owned(),
            rel_dir: Some("crates".to_owned()),
            workspace_members: vec!["base".to_owned(), "app".to_owned(), "two".to_owned()],
            packages: vec![
                pkg("base", "base-crate", CargoTargetKind::Lib, "lib.rs"),
                pkg("two", "base-crate", CargoTargetKind::Lib, "lib.rs"),
                app,
            ],
        }],
        ..CargoMetadataSnapshot::default()
    })
}
