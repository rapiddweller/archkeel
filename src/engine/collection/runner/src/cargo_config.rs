// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Non-manifest Cargo inputs parsed by `archkeel-runner` (#2914, AD-502, AD-774).
//!
//! `cargo metadata --no-deps` does not emit `Cargo.lock` checksums, `.cargo/config(.toml)`
//! settings, or `[patch]`/`[replace]` override citations. This module owns those reads:
//! - `.cargo/config.toml` and `.cargo/config` are parsed with `toml`.
//! - `Cargo.lock` is parsed with `toml`.
//! - `Cargo.toml` is NEVER parsed as TOML here; `[patch]` and `[replace]` headers are read
//!   with a plain-text line scan only.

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

fn basename(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn dirname(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

const CONFIGS: [&str; 2] = [".cargo/config.toml", ".cargo/config"];
const CONFIG_NAMES: [&str; 2] = ["config.toml", "config"];
const SKIPPED: [&str; 2] = [".git", "node_modules"];
const MAX_CONFIG_BYTES: u64 = 1 << 20;
const MAX_DEPTH: usize = 128;
const MAX_ENTRIES: usize = 1_000_000;

/// Find unparseable `.cargo/config.toml` or `.cargo/config` files at or above `manifests`.
pub(crate) fn unread_configs(root: &Root, manifests: &[String]) -> Vec<CargoProblem> {
    let mut directories = BTreeSet::new();
    for file in manifests {
        let mut at = dirname(file).to_owned();
        while directories.insert(at.clone()) && !at.is_empty() {
            at = dirname(&at).to_owned();
        }
    }
    let mut found = Vec::new();
    for dir in directories {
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
                .and_then(|(_, bytes)| {
                    String::from_utf8(bytes).map_err(|_| format!("Cannot read {rel}: not UTF-8"))
                })
                .and_then(|text| {
                    toml::from_str::<Table>(&text).map_err(|e| format!("Cannot read {rel}: {e}"))
                });
            if let Err(reason) = parsed {
                found.push(CargoProblem { file: rel, reason });
            }
        }
    }
    found
}

/// Collect repository-wide `.cargo/config(.toml)` overrides and manifest `[patch]`/`[replace]`
/// overrides (AD-774).
pub(crate) fn overrides(root: &Root, manifests: &[String]) -> CargoOverrides {
    let mut found = CargoOverrides::default();
    walk_cargo_configs(root, &mut found);
    for rel in manifests {
        match root.read(rel, MAX_CONFIG_BYTES) {
            Ok(Some((_, bytes))) => match String::from_utf8(bytes) {
                Ok(text) => manifest_overrides::scan(rel, &text, &mut found),
                Err(_) => set_all(
                    &mut found,
                    CargoCited {
                        rel: rel.to_owned(),
                        line: 1,
                        excerpt: String::new(),
                        what: "A Cargo manifest that is not UTF-8".to_owned(),
                    },
                ),
            },
            Ok(None) | Err(_) => set_all(
                &mut found,
                CargoCited {
                    rel: rel.to_owned(),
                    line: 1,
                    excerpt: String::new(),
                    what: "A Cargo manifest that the scan cannot read".to_owned(),
                },
            ),
        }
    }
    found
}

fn hidden(dir: &str, why: &str) -> CargoCited {
    CargoCited {
        rel: dir.to_owned(),
        line: 0,
        excerpt: String::new(),
        what: format!("A directory that may hold a Cargo configuration {why}"),
    }
}

fn set_all(found: &mut CargoOverrides, cited: CargoCited) {
    found.all.get_or_insert(cited);
}

fn set_one(found: &mut CargoOverrides, name: &str, cited: CargoCited) {
    found.packages.entry(name.to_owned()).or_insert(cited);
}

fn walk_cargo_configs(root: &Root, found: &mut CargoOverrides) {
    let mut pending = vec![(String::new(), 0_usize)];
    let mut remaining = MAX_ENTRIES;
    while let Some((dir, depth)) = pending.pop() {
        if depth > MAX_DEPTH || remaining == 0 {
            set_all(found, hidden(&dir, "is beyond the limits of the walk"));
            break;
        }
        let abs = if dir.is_empty() {
            root.path().to_owned()
        } else {
            root.path().join(&dir)
        };
        let Ok(read_dir) = std::fs::read_dir(&abs) else {
            set_all(found, hidden(&dir, "cannot be listed"));
            break;
        };
        let entries: Vec<_> = match read_dir.collect::<Result<Vec<_>, _>>() {
            Ok(list) => list,
            Err(_) => {
                set_all(found, hidden(&dir, "cannot be listed"));
                break;
            }
        };
        if entries.len() > remaining {
            set_all(found, hidden(&dir, "is beyond the limits of the walk"));
            break;
        }
        remaining -= entries.len();
        let is_cargo_dir = basename(&dir) == ".cargo";
        for entry in entries {
            let Some(entry) = inspect_entry(root, &dir, is_cargo_dir, entry, found) else {
                continue;
            };
            pending.push((entry, depth + 1));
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
        set_all(found, hidden(&rel, "cannot be inspected"));
        return None;
    };
    if is_cargo_dir && CONFIG_NAMES.contains(&name.as_str()) {
        read_config_file(root, &rel, found);
    }
    if kind.is_symlink() && name == ".cargo" {
        set_all(found, hidden(&rel, "is a link"));
        return None;
    }
    if kind.is_dir() && !SKIPPED.contains(&name.as_str()) {
        return Some(rel);
    }
    if kind.is_symlink() {
        let target_is_dir = std::fs::metadata(entry.path()).is_ok_and(|m| m.is_dir());
        if target_is_dir && !covered_link(root, &entry.path()) {
            set_all(found, hidden(&rel, "is a link"));
        }
    }
    None
}

fn covered_link(root: &Root, path: &std::path::Path) -> bool {
    let Ok(real) = path.canonicalize() else {
        return false;
    };
    let Ok(rel) = real.strip_prefix(root.path()) else {
        return false;
    };
    !rel.to_string_lossy()
        .split('/')
        .any(|name| SKIPPED.contains(&name))
}

fn read_config_file(root: &Root, rel: &str, found: &mut CargoOverrides) {
    let read = root
        .read(rel, MAX_CONFIG_BYTES)
        .ok()
        .flatten()
        .and_then(|(_, bytes)| String::from_utf8(bytes).ok())
        .and_then(|text| Some((toml::from_str::<Table>(&text).ok()?, text)));
    let Some((table, text)) = read else {
        set_all(
            found,
            CargoCited {
                rel: rel.to_owned(),
                line: 1,
                excerpt: String::new(),
                what: "A Cargo configuration that the scan cannot read".to_owned(),
            },
        );
        return;
    };
    let lines = Lines::new(rel, &text);
    if table
        .get("source")
        .and_then(Value::as_table)
        .and_then(|s| s.get("crates-io"))
        .is_some()
    {
        set_all(
            found,
            lines.cite(
                "source.crates-io",
                "replace-with",
                "A replacement of crates.io",
            ),
        );
    }
    if matches!(table.get("paths"), Some(Value::Array(paths)) if !paths.is_empty()) {
        set_all(found, lines.cite("", "paths", "A paths override"));
    }
    record_table_patches(&table, &lines, found);
}

fn record_table_patches(table: &Table, lines: &Lines<'_>, found: &mut CargoOverrides) {
    let registries = table
        .get("patch")
        .and_then(Value::as_table)
        .into_iter()
        .flatten();
    for (registry, entries) in registries {
        let header = format!("patch.{registry}");
        for (key, value) in entries.as_table().into_iter().flatten() {
            let renamed = value
                .as_table()
                .and_then(|t| t.get("package"))
                .and_then(Value::as_str);
            let name = renamed.unwrap_or(key);
            set_one(found, name, lines.cite(&header, key, "A patch"));
        }
    }
}

struct Lines<'a> {
    rel: &'a str,
    text: &'a str,
}

impl<'a> Lines<'a> {
    fn new(rel: &'a str, text: &'a str) -> Self {
        Self { rel, text }
    }

    fn cite(&self, header: &str, key: &str, what: &str) -> CargoCited {
        let (line, excerpt) = self.find(header, key);
        CargoCited {
            rel: self.rel.to_owned(),
            line,
            excerpt,
            what: what.to_owned(),
        }
    }

    fn find(&self, header: &str, key: &str) -> (i64, String) {
        let plain = |s: &str| s.replace(['"', '\'', ' '], "");
        let wanted = plain(header);
        let sub = plain(&format!("{header}.{key}"));
        let sub = sub.trim_start_matches('.');
        let assigned = format!("{}=", plain(key));
        let dotted = format!("{sub}=");
        let mut inside = header.is_empty();
        let mut table_line = None;
        for (number, line) in self.text.lines().enumerate() {
            let text = plain(line.trim());
            let table = text
                .strip_prefix('[')
                .map(|name| name.trim_end_matches(']'));
            inside = table.map_or(inside, |name| name == wanted);
            let cited = (
                i64::try_from(number + 1).unwrap_or(i64::MAX),
                line.trim().to_owned(),
            );
            if inside && table.is_some() && table_line.is_none() {
                table_line = Some(cited.clone());
            }
            let hit = match table {
                Some(name) => name == sub,
                None => (inside && text.starts_with(&assigned)) || text.starts_with(&dotted),
            };
            if hit {
                return cited;
            }
        }
        let first = (1, self.text.lines().next().unwrap_or("").trim().to_owned());
        table_line.unwrap_or(first)
    }
}

#[cfg(test)]
#[path = "../tests/unit/cargo_config_tests.rs"]
mod tests;
