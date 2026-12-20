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

/// Read Cargo configuration files at or above the manifests once.
pub(crate) fn ancestor_configs(
    root: &Root,
    manifests: &[String],
) -> (CargoOverrides, Vec<CargoProblem>, BTreeSet<String>) {
    let mut dirs = BTreeSet::new();
    for file in manifests {
        let mut at = dirname(file).to_owned();
        while dirs.insert(at.clone()) && !at.is_empty() {
            at = dirname(&at).to_owned();
        }
    }
    let (mut found, mut problems, mut seen) =
        (CargoOverrides::default(), Vec::new(), BTreeSet::new());
    for dir in dirs {
        for name in CONFIGS {
            let rel = join(&dir, name);
            if !root.is_file(&rel) {
                continue;
            }
            if let Err(problem) = read_config(root, &rel, &mut found) {
                problems.push(problem);
            }
            seen.insert(rel);
        }
    }
    (found, problems, seen)
}

/// Collect repository `.cargo/config(.toml)` and manifest `[patch]`/`[replace]` overrides (AD-774).
pub(crate) fn overrides(
    root: &Root,
    manifests: &[String],
    problems: &mut Vec<CargoProblem>,
) -> CargoOverrides {
    let (mut found, ancestor_problems, seen) = ancestor_configs(root, manifests);
    problems.extend(ancestor_problems);
    walk_configs(root, &mut found, &seen);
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

fn walk_configs(root: &Root, found: &mut CargoOverrides, seen: &BTreeSet<String>) {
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
            if let Some(sub) = inspect_entry(root, &dir, is_cargo_dir, entry, found, seen) {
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
    seen: &BTreeSet<String>,
) -> Option<String> {
    let name = entry.file_name().to_string_lossy().into_owned();
    let rel = join(dir, &name);
    let Ok(kind) = entry.file_type() else {
        found.all.get_or_insert(hidden(&rel, "cannot be inspected"));
        return None;
    };
    if is_cargo_dir && CONFIG_NAMES.contains(&name.as_str()) && !seen.contains(&rel) {
        let _ = read_config(root, &rel, found);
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

fn read_config(root: &Root, rel: &str, found: &mut CargoOverrides) -> Result<(), CargoProblem> {
    let parsed = root
        .read(rel, MAX_CONFIG_BYTES)
        .ok()
        .flatten()
        .ok_or_else(|| format!("Cannot read {rel}"))
        .and_then(|(_, bytes)| {
            String::from_utf8(bytes).map_err(|_| format!("Cannot read {rel}: not UTF-8"))
        });
    let mut failure = |reason| {
        found.all.get_or_insert(cited(
            rel,
            0,
            "",
            "A Cargo configuration that the scan cannot read",
        ));
        CargoProblem {
            file: rel.to_owned(),
            reason,
        }
    };
    let text = parsed.map_err(&mut failure)?;
    let doc = manifest_overrides::document(rel, &text)
        .map_err(|problem| failure(format!("Cannot read {rel}: {}", problem.reason)))?;
    if let Some(source) = doc.get("source").and_then(|v| v.get("crates-io")) {
        found.all.get_or_insert_with(|| {
            let setting = source.get("replace-with").unwrap_or(source);
            manifest_overrides::cite(rel, &text, setting.span(), "A replacement of crates.io")
        });
    }
    if let Some(paths) = doc
        .get("paths")
        .filter(|p| p.as_array().is_some_and(|a| !a.is_empty()))
    {
        found.all.get_or_insert_with(|| {
            manifest_overrides::cite(rel, &text, paths.span(), "A paths override")
        });
    }
    manifest_overrides::patches(rel, &text, doc.get("patch"), found);
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/unit/cargo_config_tests.rs"]
mod tests;
