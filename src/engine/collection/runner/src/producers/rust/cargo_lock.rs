// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `Cargo.lock` summary parser for bounded registry identity proofs (#2914, AD-774).

use std::collections::BTreeSet;

use archkeel_facts::cargo::{CargoLockFile, CargoLockPackage};
use archkeel_source::paths::join;
use toml::{Table, Value};

use crate::repository::Root;

const MAX_LOCK_BYTES: u64 = 16 << 20;

/// Parse `Cargo.lock` in each workspace root directory.
pub(crate) fn lock_files(root: &Root, dirs: &BTreeSet<String>) -> Vec<CargoLockFile> {
    dirs.iter().filter_map(|dir| read_lock(root, dir)).collect()
}

fn read_lock(root: &Root, dir: &str) -> Option<CargoLockFile> {
    let rel = join(dir, "Cargo.lock");
    if !root.is_file(&rel) {
        return None;
    }
    let (_, bytes) = root.read(&rel, MAX_LOCK_BYTES).ok()??;
    let text = String::from_utf8(bytes).ok()?;
    let table = toml::from_str::<Table>(&text).ok()?;
    let supported_version = matches!(table.get("version"), Some(Value::Integer(3 | 4)));
    let packages = if supported_version {
        table
            .get("package")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_table)
            .filter_map(lock_package)
            .collect()
    } else {
        Vec::new()
    };
    Some(CargoLockFile {
        dir: dir.to_owned(),
        supported_version,
        packages,
    })
}

fn lock_package(table: &Table) -> Option<CargoLockPackage> {
    let str_key = |k: &str| table.get(k).and_then(Value::as_str).map(str::to_owned);
    let dependencies = table
        .get("dependencies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|s| s.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    Some(CargoLockPackage {
        name: str_key("name")?,
        version: str_key("version").unwrap_or_default(),
        source: str_key("source"),
        checksum: str_key("checksum"),
        dependencies,
    })
}
