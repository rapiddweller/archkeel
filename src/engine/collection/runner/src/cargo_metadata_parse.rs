// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Typed decoding of `cargo metadata --no-deps --format-version 1` JSON (#2914).

use std::path::Path;

use archkeel_facts::cargo::{
    CargoDependency, CargoDependencyKind, CargoEdition, CargoPackage, CargoTarget, CargoTargetKind,
    CargoWorkspace,
};
use serde_json::Value;

pub(super) fn slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(super) fn rel_to_root(path: &Path, real_root: &Path) -> Option<String> {
    let candidate = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let rel = candidate.strip_prefix(real_root).ok()?;
    Some(slash(rel).trim_matches('/').to_owned())
}

pub(super) fn relativize_workspace(workspace: &mut CargoWorkspace, real_root: &Path) {
    workspace.rel_dir = rel_to_root(Path::new(&workspace.root_dir), real_root);
    for pkg in &mut workspace.packages {
        let manifest_path = Path::new(&pkg.manifest_path);
        pkg.dir = manifest_path
            .parent()
            .and_then(|parent| rel_to_root(parent, real_root));
        for target in &mut pkg.targets {
            target.rel_path = rel_to_root(Path::new(&target.src_path), real_root);
        }
        for dep in &mut pkg.dependencies {
            dep.dir = dep
                .path
                .as_deref()
                .and_then(|path| rel_to_root(Path::new(path), real_root));
        }
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

pub(super) fn parse_workspace(
    meta: &Value,
    repo_root: Option<&Path>,
) -> Result<CargoWorkspace, String> {
    let root_dir = meta
        .get("workspace_root")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing or invalid `workspace_root` in cargo metadata JSON".to_owned())?
        .replace('\\', "/");
    let raw_members = meta
        .get("workspace_members")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            "missing or invalid `workspace_members` in cargo metadata JSON".to_owned()
        })?;
    let mut workspace_members = Vec::with_capacity(raw_members.len());
    for item in raw_members {
        let id = item
            .as_str()
            .ok_or_else(|| "non-string entry in `workspace_members`".to_owned())?;
        workspace_members.push(id.to_owned());
    }
    let raw_packages = meta
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing or invalid `packages` in cargo metadata JSON".to_owned())?;
    let mut packages = Vec::with_capacity(raw_packages.len());
    for pkg in raw_packages {
        let parsed = parse_package(pkg, repo_root)
            .ok_or_else(|| "invalid package entry in `packages`".to_owned())?;
        packages.push(parsed);
    }
    let rel_dir = repo_root.and_then(|root| rel_to_root(Path::new(&root_dir), root));
    Ok(CargoWorkspace {
        root_dir,
        rel_dir,
        workspace_members,
        packages,
    })
}

fn parse_package(pkg: &Value, repo_root: Option<&Path>) -> Option<CargoPackage> {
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
    let dir = repo_root.and_then(|root| {
        Path::new(&manifest_path)
            .parent()
            .and_then(|parent| rel_to_root(parent, root))
    });
    let targets = pkg
        .get("targets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|target| parse_target(target, repo_root))
        .collect();
    let dependencies = pkg
        .get("dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|dep| parse_dependency(dep, repo_root))
        .collect();
    let features = pkg
        .get("features")
        .and_then(Value::as_object)
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default();
    let declares_test_features = pkg
        .get("metadata")
        .and_then(|meta| meta.get("archkeel"))
        .and_then(|archkeel| archkeel.get("test-features"))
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

fn parse_target_kind(raw: &str) -> CargoTargetKind {
    match raw {
        "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" => CargoTargetKind::Lib,
        "proc-macro" => CargoTargetKind::ProcMacro,
        "bin" => CargoTargetKind::Bin,
        "test" => CargoTargetKind::Test,
        "example" => CargoTargetKind::Example,
        "bench" => CargoTargetKind::Bench,
        "custom-build" => CargoTargetKind::CustomBuild,
        _ => CargoTargetKind::Other,
    }
}

fn parse_target(target: &Value, repo_root: Option<&Path>) -> Option<CargoTarget> {
    let name = text(target, "name")?;
    let src_path = text(target, "src_path")?.replace('\\', "/");
    let kinds: Vec<CargoTargetKind> = target
        .get("kind")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(parse_target_kind)
        .collect();
    let crate_types_proc = target
        .get("crate_types")
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|v| v.as_str() == Some("proc-macro")));
    let proc_macro = kinds.contains(&CargoTargetKind::ProcMacro) || crate_types_proc;
    let rel_path = repo_root.and_then(|root| rel_to_root(Path::new(&src_path), root));
    Some(CargoTarget {
        name,
        kinds,
        proc_macro,
        src_path,
        rel_path,
    })
}

fn parse_dependency(dep: &Value, repo_root: Option<&Path>) -> Option<CargoDependency> {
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
        .zip(repo_root)
        .and_then(|(p, root)| rel_to_root(Path::new(p), root));
    let source = text(dep, "source");
    let req = text(dep, "req").unwrap_or_default();
    let registry = text(dep, "registry");
    Some(CargoDependency {
        name,
        rename,
        kind,
        path,
        dir,
        source,
        req,
        registry,
    })
}
