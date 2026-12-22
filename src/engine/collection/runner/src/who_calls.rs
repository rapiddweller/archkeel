// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written callers of one name, from syntax only (AD-4463).
//!
//! It reads the tracked and unignored files of the work tree and asks each producer for the calls
//! that it can read. It resolves nothing, stores nothing and decides no verdict. It reads no
//! contract, so `scan.exclude` and the scan roots do not apply.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::Path;

use archkeel_facts::envelope::Profile;
use serde::{Deserialize, Serialize};

use crate::producers::registered;
use crate::refusal::{refused, Refusal};
use crate::repository_root::Root;

const REQUEST_BYTES: u64 = 1 << 16;
/// A larger source file is named as not read.
const FILE_BYTES: u64 = 8 << 20;
/// These limits keep one answer below the MCP answer size.
const ITEMS: usize = 80;
const OPEN_ROWS: usize = 10;
const REASON_CHARS: usize = 120;
/// AD-738: one data file owns the source suffixes.
const SUFFIXES: &str = include_str!("../../../../../data/archkeel-source-suffixes.txt");
const PARTIAL: &str = "syntax errors: calls can be missing";

const NOTICE: &str = "Syntax only. Each item is a written call of this name. It is a candidate, \
    not resolved to a definition, and no evidence for a verdict. Zero items do not prove that no \
    caller exists. A language that `searched` does not count was not searched.";
const NOT_FOLLOWED: [&str; 5] = [
    "A rename is followed only for an import with `as` in the same file (Python, Rust, \
     TypeScript, Kotlin). Default imports and renames in another file are not followed.",
    "Calls through a variable, a callback, a method reference, getattr or reflection are not seen. \
     A decorator without parentheses and a JSX element are not calls.",
    "A name that is written with Unicode escapes or compatibility characters is not seen.",
    "Kotlin: the parser reads `name<T>(x)` and `name<T> { }` as a comparison, so it does not see \
     that call.",
    "`scan.exclude` and the scan roots do not apply: all tracked and unignored files are read, \
     test files included.",
];

#[derive(Deserialize)]
struct Request {
    root: String,
    name: String,
}

#[derive(Serialize)]
struct Item {
    file: String,
    line: i64,
    function: String,
}

#[derive(Serialize)]
struct MacroSite {
    file: String,
    line: i64,
}

#[derive(Serialize)]
struct Unread {
    file: String,
    reason: String,
}

#[derive(Serialize)]
struct Capped<T> {
    total: usize,
    truncated: bool,
    items: Vec<T>,
}

impl<T> Capped<T> {
    fn of(mut items: Vec<T>, limit: usize) -> Self {
        let total = items.len();
        items.truncate(limit);
        Self {
            total,
            truncated: total > limit,
            items,
        }
    }
}

#[derive(Serialize)]
struct Answer {
    name: String,
    notice: &'static str,
    #[serde(flatten)]
    calls: Capped<Item>,
    /// Files of each language that were searched.
    searched: BTreeMap<&'static str, usize>,
    /// Files of each language that has no caller search.
    unsupported: BTreeMap<&'static str, usize>,
    unread_macros_naming_it: Capped<MacroSite>,
    unread_files: Capped<Unread>,
    not_followed: [&'static str; 5],
}

/// Answer one request from standard input on standard output.
pub(crate) fn run() -> io::Result<()> {
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .take(REQUEST_BYTES)
        .read_to_end(&mut input)?;
    let request: Request = serde_json::from_slice(&input).map_err(io::Error::other)?;
    let found = crate::run::isolated(|| answer(&request.root, request.name))
        .and_then(|found| found)
        .map_err(|why| io::Error::other(why.to_string()))?;
    serde_json::to_writer(io::stdout().lock(), &found)?;
    io::stdout().flush()
}

fn answer(root: &str, name: String) -> Result<Answer, Refusal> {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let bare = name.chars().all(part) && name.chars().next().is_some_and(|c| !c.is_numeric());
    if !bare {
        return Err(refused(
            "request",
            "give one bare function name, without a module, a class or parentheses",
        ));
    }
    let root = Root::of(root).map_err(|why| refused("root", why))?;
    let mut files = crate::git::project_files(root.path(), &[])?;
    files.sort();
    let mut calls = Vec::new();
    let mut macros = Vec::new();
    let mut unread = Vec::new();
    let mut searched = BTreeMap::new();
    let mut unsupported = BTreeMap::new();
    for file in files {
        // Git lists a submodule, a nested repository and a linked directory as one entry.
        if root.contained(&file).is_some_and(|path| path.is_dir()) {
            unread.push(Unread {
                file,
                reason: "a nested repository or linked directory: not followed".to_owned(),
            });
            continue;
        }
        let Some(profile) = language(&file) else {
            continue;
        };
        // A tracked file that was deleted has no calls.
        if root.absent(&file) {
            continue;
        }
        let Some(search) = registered(profile).callers else {
            *unsupported.entry(profile.language_name()).or_insert(0) += 1;
            continue;
        };
        let text = match root.read(&file, FILE_BYTES) {
            Ok(Some((_, bytes))) => String::from_utf8(bytes).map_err(|_| "not UTF-8"),
            Ok(None) => Err("not a readable file inside the root"),
            Err(_) => Err("larger than 8 MiB"),
        };
        let found = match text {
            // A written call holds the name, so other files need no parse.
            Ok(text) if !text.contains(&name) => Ok(Default::default()),
            Ok(text) => search.read(&file, &text, &name),
            Err(reason) => Err(reason.to_owned()),
        };
        match found {
            Ok(mut found) => {
                *searched.entry(profile.language_name()).or_insert(0) += 1;
                found.calls.sort_by_key(|&(line, _)| line);
                calls.extend(found.calls.into_iter().map(|(line, function)| Item {
                    file: file.clone(),
                    line,
                    function,
                }));
                macros.extend(found.open_macros.into_iter().map(|line| MacroSite {
                    file: file.clone(),
                    line,
                }));
                if found.partial {
                    unread.push(Unread {
                        file,
                        reason: PARTIAL.to_owned(),
                    });
                }
            }
            Err(reason) => unread.push(Unread {
                file,
                reason: reason.chars().take(REASON_CHARS).collect(),
            }),
        }
    }
    Ok(Answer {
        name,
        notice: NOTICE,
        calls: Capped::of(calls, ITEMS),
        searched,
        unsupported,
        unread_macros_naming_it: Capped::of(macros, OPEN_ROWS),
        unread_files: Capped::of(unread, OPEN_ROWS),
        not_followed: NOT_FOLLOWED,
    })
}

fn language(file: &str) -> Option<Profile> {
    let suffix = Path::new(file).extension()?.to_str()?;
    let (language, _) = SUFFIXES
        .lines()
        .filter_map(|row| row.split_once(" ."))
        .find(|(_, known)| known.eq_ignore_ascii_case(suffix))?;
    Profile::ALL
        .iter()
        .copied()
        .find(|profile| profile.language_name() == language)
}

#[cfg(test)]
#[path = "../tests/unit/who_calls_tests.rs"]
mod tests;
