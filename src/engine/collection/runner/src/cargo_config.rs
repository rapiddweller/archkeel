// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Non-manifest Cargo inputs parsed by `archkeel-runner` (#2914, AD-502, AD-774).
//!
//! Cargo metadata owns workspace facts. The TOML parser reads only manifest patch and replace settings.

use std::collections::BTreeSet;

#[path = "cargo_lock.rs"]
mod lock;
#[path = "cargo_manifest_overrides.rs"]
mod manifest_overrides;

pub(crate) use lock::lock_files;

use archkeel_facts::cargo::{CargoCited, CargoOverrides, CargoProblem};
use archkeel_source::paths::join;
use toml::{Table, Value};

use crate::repository::Root;

const CONFIGS: [&str; 2] = [".cargo/config.toml", ".cargo/config"];
const CONFIG_NAMES: [&str; 2] = ["config.toml", "config"];
const SKIPPED: [&str; 2] = [".git", "node_modules"];
const MAX_CONFIG_BYTES: u64 = 1 << 20;
const MAX_DEPTH: usize = 128;
const MAX_ENTRIES: usize = 1_000_000;

fn dirname(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn cited(rel: &str, line: i64, excerpt: &str, what: &str) -> CargoCited {
    CargoCited {
        rel: rel.to_owned(),
        line,
        excerpt: excerpt.to_owned(),
        what: what.to_owned(),
    }
}

fn hidden(dir: &str, why: &str) -> CargoCited {
    cited(
        dir,
        0,
        "",
        &format!("A directory that may hold a Cargo configuration {why}"),
    )
}

/// Find unparseable `.cargo/config.toml` or `.cargo/config` files at or above `manifests`.
pub(crate) fn unread_configs(root: &Root, manifests: &[String]) -> Vec<CargoProblem> {
    let mut dirs = BTreeSet::new();
    for file in manifests {
        let mut at = dirname(file).to_owned();
        while dirs.insert(at.clone()) && !at.is_empty() {
            at = dirname(&at).to_owned();
        }
    }
    let mut found = Vec::new();
    for dir in dirs {
        for name in CONFIGS {
            let rel = join(&dir, name);
            if !root.is_file(&rel) {
                continue;
            }
            let parsed = root
                .read(&rel, MAX_CONFIG_BYTES)
                .ok()
                .flatten()
                .ok_or_else(|| format!("Cannot read {rel}"))
                .and_then(|(_, b)| {
                    String::from_utf8(b).map_err(|_| format!("Cannot read {rel}: not UTF-8"))
                })
                .and_then(|t| {
                    toml::from_str::<Table>(&t).map_err(|e| format!("Cannot read {rel}: {e}"))
                });
            if let Err(reason) = parsed {
                found.push(CargoProblem { file: rel, reason });
            }
        }
    }
    found
}

/// Collect repository `.cargo/config(.toml)` and manifest `[patch]`/`[replace]` overrides (AD-774).
pub(crate) fn overrides(
    root: &Root,
    manifests: &[String],
    problems: &mut Vec<CargoProblem>,
) -> CargoOverrides {
    let mut found = CargoOverrides::default();
    walk_configs(root, &mut found);
    for rel in manifests {
        let parsed = root
            .read(rel, MAX_CONFIG_BYTES)
            .map_err(|_| format!("Cargo manifest {rel} exceeds the read limit"))
            .and_then(|entry| entry.ok_or_else(|| format!("Cannot read Cargo manifest {rel}")))
            .and_then(|(_, bytes)| {
                String::from_utf8(bytes).map_err(|error| {
                    format!(
                        "Cannot read Cargo manifest {rel}: invalid UTF-8 at byte {}",
                        error.utf8_error().valid_up_to()
                    )
                })
            })
            .and_then(|text| {
                manifest_overrides::parse(rel, &text).map_err(|problem| problem.reason)
            });
        match parsed {
            Ok(parsed) => {
                if found.all.is_none() {
                    found.all = parsed.all;
                }
                for (name, citation) in parsed.packages {
                    found.packages.entry(name).or_insert(citation);
                }
            }
            Err(reason) => {
                found
                    .all
                    .get_or_insert(cited(rel, 1, "", "An unreadable Cargo manifest"));
                problems.push(CargoProblem {
                    file: rel.clone(),
                    reason,
                });
            }
        }
    }
    found
}

fn walk_configs(root: &Root, found: &mut CargoOverrides) {
    let (mut pending, mut remaining) = (vec![(String::new(), 0_usize)], MAX_ENTRIES);
    while let Some((dir, depth)) = pending.pop() {
        if depth > MAX_DEPTH || remaining == 0 {
            found
                .all
                .get_or_insert(hidden(&dir, "is beyond the limits of the walk"));
            break;
        }
        let abs = if dir.is_empty() {
            root.path().to_owned()
        } else {
            root.path().join(&dir)
        };
        let Ok(Ok(entries)) = std::fs::read_dir(&abs).map(|r| r.collect::<Result<Vec<_>, _>>())
        else {
            found.all.get_or_insert(hidden(&dir, "cannot be listed"));
            break;
        };
        if entries.len() > remaining {
            found
                .all
                .get_or_insert(hidden(&dir, "is beyond the limits of the walk"));
            break;
        }
        remaining -= entries.len();
        let is_cargo_dir = dir.rsplit_once('/').map_or(dir.as_str(), |(_, n)| n) == ".cargo";
        for entry in entries {
            if let Some(sub) = inspect_entry(root, &dir, is_cargo_dir, entry, found) {
                pending.push((sub, depth + 1));
            }
        }
    }
}

fn inspect_entry(
    root: &Root,
    dir: &str,
    is_cargo_dir: bool,
    entry: std::fs::DirEntry,
    found: &mut CargoOverrides,
) -> Option<String> {
    let name = entry.file_name().to_string_lossy().into_owned();
    let rel = join(dir, &name);
    let Ok(kind) = entry.file_type() else {
        found.all.get_or_insert(hidden(&rel, "cannot be inspected"));
        return None;
    };
    if is_cargo_dir && CONFIG_NAMES.contains(&name.as_str()) {
        read_config(root, &rel, found);
    }
    if kind.is_symlink() && name == ".cargo" {
        found.all.get_or_insert(hidden(&rel, "is a link"));
        return None;
    }
    if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
        return Some(rel);
    }
    if kind.is_symlink()
        && std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir())
        && !covered_link(root, &entry.path())
    {
        found.all.get_or_insert(hidden(&rel, "is a link"));
    }
    None
}

fn covered_link(root: &Root, path: &std::path::Path) -> bool {
    path.canonicalize()
        .ok()
        .and_then(|real| {
            real.strip_prefix(root.path())
                .ok()
                .map(|r| r.to_string_lossy().into_owned())
        })
        .is_some_and(|rel| !rel.split('/').any(|n| SKIPPED.contains(&n)))
}

fn read_config(root: &Root, rel: &str, found: &mut CargoOverrides) {
    let parsed = root
        .read(rel, MAX_CONFIG_BYTES)
        .ok()
        .flatten()
        .and_then(|(_, b)| String::from_utf8(b).ok())
        .and_then(|t| Some((toml::from_str::<Table>(&t).ok()?, t)));
    let Some((table, text)) = parsed else {
        found.all.get_or_insert(cited(
            rel,
            1,
            "",
            "A Cargo configuration that the scan cannot read",
        ));
        return;
    };
    if table
        .get("source")
        .and_then(Value::as_table)
        .and_then(|s| s.get("crates-io"))
        .is_some()
    {
        found.all.get_or_insert(find_line(
            rel,
            &text,
            "source.crates-io",
            "replace-with",
            "A replacement of crates.io",
        ));
    }
    if matches!(table.get("paths"), Some(Value::Array(p)) if !p.is_empty()) {
        found
            .all
            .get_or_insert(find_line(rel, &text, "", "paths", "A paths override"));
    }
    manifest_overrides::patches(rel, &text, &table, found);
}

fn find_line(rel: &str, text: &str, header: &str, key: &str, what: &str) -> CargoCited {
    let plain = |s: &str| s.replace(['"', '\'', ' '], "");
    let (wanted, sub) = (
        plain(header),
        plain(&format!("{header}.{key}"))
            .trim_start_matches('.')
            .to_owned(),
    );
    let (assigned, dotted) = (format!("{}=", plain(key)), format!("{sub}="));
    let (mut inside, mut table_line) = (header.is_empty(), None);
    for (n, raw) in text.lines().enumerate() {
        let t = plain(raw.trim());
        let tbl = t.strip_prefix('[').map(|s| s.trim_end_matches(']'));
        inside = tbl.map_or(inside, |name| name == wanted);
        let at = (
            i64::try_from(n + 1).unwrap_or(i64::MAX),
            raw.trim().to_owned(),
        );
        if inside && tbl.is_some() && table_line.is_none() {
            table_line = Some(at.clone());
        }
        let hit = tbl.map_or_else(
            || (inside && t.starts_with(&assigned)) || t.starts_with(&dotted),
            |name| name == sub,
        );
        if hit {
            return cited(rel, at.0, &at.1, what);
        }
    }
    let (line, excerpt) =
        table_line.unwrap_or_else(|| (1, text.lines().next().unwrap_or("").trim().to_owned()));
    cited(rel, line, &excerpt, what)
}

#[cfg(test)]
#[path = "../tests/unit/cargo_config_tests.rs"]
mod tests;
