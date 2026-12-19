// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Test-only `Cargo.lock` line reader for `test_cargo.rs`.

use std::collections::BTreeSet;
use std::path::Path;

use archkeel_facts::cargo::{CargoLockFile, CargoLockPackage};

use super::join_rel;

pub(super) fn read_locks(root: &Path, dirs: &BTreeSet<String>) -> Vec<CargoLockFile> {
    dirs.iter()
        .filter_map(|dir| parse_lock_file(root, dir))
        .collect()
}

fn parse_lock_file(root: &Path, dir: &str) -> Option<CargoLockFile> {
    let text = std::fs::read_to_string(root.join(join_rel(dir, "Cargo.lock"))).ok()?;
    let mut supported = false;
    let mut packages = Vec::new();
    let mut current: Option<CargoLockPackage> = None;
    let mut in_deps = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line == "version = 3" || line == "version = 4" {
            supported = true;
        } else if line == "[[package]]" {
            packages.extend(current.take());
            current = Some(CargoLockPackage::default());
            in_deps = false;
        } else if let Some(pkg) = current.as_mut() {
            apply_lock_line(pkg, line, &mut in_deps);
        }
    }
    packages.extend(current);
    Some(CargoLockFile {
        dir: dir.to_owned(),
        supported_version: supported,
        packages,
    })
}

fn apply_lock_line(pkg: &mut CargoLockPackage, line: &str, in_deps: &mut bool) {
    if *in_deps {
        if line == "]" {
            *in_deps = false;
        } else if let Some(name) = line
            .trim_end_matches(',')
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .and_then(|s| s.split_whitespace().next())
        {
            pkg.dependencies.push(name.to_owned());
        }
        return;
    }
    if let Some(val) = unquote_field(line, "name") {
        pkg.name = val;
    } else if let Some(val) = unquote_field(line, "version") {
        pkg.version = val;
    } else if let Some(val) = unquote_field(line, "source") {
        pkg.source = Some(val);
    } else if let Some(val) = unquote_field(line, "checksum") {
        pkg.checksum = Some(val);
    } else if let Some(rest) = line.strip_prefix("dependencies = [") {
        parse_inline_deps(pkg, rest, in_deps);
    }
}

fn parse_inline_deps(pkg: &mut CargoLockPackage, rest: &str, in_deps: &mut bool) {
    let Some(inner) = rest.strip_suffix(']') else {
        *in_deps = true;
        return;
    };
    for item in inner.split(',') {
        if let Some(name) = item.trim().trim_matches('"').split_whitespace().next() {
            pkg.dependencies.push(name.to_owned());
        }
    }
}

fn unquote_field(line: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} = ");
    let rest = line.strip_prefix(&prefix)?;
    Some(rest.trim().trim_matches('"').to_owned())
}
