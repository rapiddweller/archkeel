// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The package folders that setuptools declares (AD-293). `setup.py` is code, so nothing reads it.

use toml::{Table, Value};

/// `packages.find.where` of `pyproject.toml`, else the root entry of `package-dir`.
pub(crate) fn manifest_folders(table: &Table) -> Vec<String> {
    let Some(settings) = table.get("tool").and_then(|tool| tool.get("setuptools")) else {
        return Vec::new();
    };
    let find = settings.get("packages").and_then(|kind| kind.get("find"));
    let folders = find.and_then(|find| find.get("where"));
    let root = settings.get("package-dir").and_then(|dirs| dirs.get(""));
    let listed = folders.and_then(Value::as_array).into_iter().flatten();
    let mut declared: Vec<_> = listed.filter_map(Value::as_str).collect();
    if declared.is_empty() {
        declared.extend(root.and_then(Value::as_str));
    }
    declared.into_iter().map(str::to_owned).collect()
}

/// `where` of `[options.packages.find]` in `setup.cfg`, else the root entry of `package_dir`.
pub(crate) fn setup_cfg_folders(text: &str) -> Vec<String> {
    let (mut section, mut key) = ("", "");
    let (mut found, mut root) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let entry = line.trim();
        if entry.is_empty() || entry.starts_with(['#', ';']) {
            continue;
        }
        // A line with an indent continues the value of the key above it.
        let value = if line.starts_with([' ', '\t']) {
            entry
        } else if let Some(name) = entry.strip_prefix('[').and_then(|it| it.strip_suffix(']')) {
            (section, key) = (name, "");
            continue;
        } else if let Some((name, value)) = entry.split_once(['=', ':']) {
            key = name.trim();
            value.trim()
        } else {
            continue;
        };
        match (section, key) {
            ("options.packages.find", "where") if !value.is_empty() => found.push(value.to_owned()),
            ("options", "package_dir") => {
                let folder = value.strip_prefix('=').map(str::trim);
                root.extend(folder.map(str::to_owned));
            }
            _ => {}
        }
    }
    if found.is_empty() {
        root
    } else {
        found
    }
}
