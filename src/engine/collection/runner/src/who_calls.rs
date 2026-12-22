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
/// Row limits of the lists beside the calls. The caller pages the calls.
const OPEN_ROWS: usize = 10;
const SUFFIX_ROWS: usize = 30;
/// A longer text is no function name, and the answer repeats it.
const NAME_BYTES: usize = 256;
/// The fields beside the calls stay below this, so one MCP answer keeps room for calls.
const FRAME_BYTES: usize = 8 << 10;
const REASON_CHARS: usize = 120;
/// AD-738: one data file owns the source suffixes.
const SUFFIXES: &str = include_str!("../../../../../data/archkeel-source-suffixes.txt");
const PARTIAL: &str = "syntax errors: calls can be missing";

const NOTICE: &str = "Syntax only. Each item is a written call of this name. It is a candidate, \
    not resolved to a definition, and no evidence for a verdict. Zero items do not prove that no \
    caller exists. A language that `searched` does not count was not searched. `skipped` counts \
    the other files by suffix.";
const NOT_FOLLOWED: [&str; 5] = [
    "A rename is followed only for an import with `as` in the same file (Python, Rust, \
     TypeScript, Kotlin). Default imports and renames in another file are not followed.",
    "Calls through a variable, a callback, a method reference, getattr or reflection are not seen. \
     A decorator without parentheses and a JSX element are not calls.",
    "A name that is written with Unicode escapes or compatibility characters is not seen.",
    "Kotlin: the parser can read a call with one type argument, such as `name<T>(x)` or \
     `name<T> { }`, as a comparison, so it does not see that call.",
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
struct Skipped {
    suffix: String,
    files: usize,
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

    fn drop_last(&mut self) -> bool {
        let dropped = self.items.pop().is_some();
        self.truncated |= dropped;
        dropped
    }
}

#[derive(Serialize)]
struct Answer {
    name: String,
    notice: &'static str,
    /// Every call: the number of `items`.
    total: usize,
    items: Vec<Item>,
    /// Files of each language that were searched.
    searched: BTreeMap<&'static str, usize>,
    /// Files of each language that has no caller search.
    unsupported: BTreeMap<&'static str, usize>,
    /// Files with a suffix that no language owns: they were not searched.
    skipped: Capped<Skipped>,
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
    let bare = name.len() <= NAME_BYTES
        && name.chars().all(part)
        && name.chars().next().is_some_and(|c| !c.is_numeric());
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
    let mut skipped = BTreeMap::new();
    for file in files {
        // Git lists a submodule, a nested repository and a linked directory as one entry.
        if root.contained(&file).is_some_and(|path| path.is_dir()) {
            unread.push(Unread {
                file,
                reason: "a nested repository or linked directory: not followed".to_owned(),
            });
            continue;
        }
        // A tracked file that was deleted has no calls.
        if root.absent(&file) {
            continue;
        }
        let Some(profile) = language(&file) else {
            *skipped.entry(suffix(&file)).or_insert(0) += 1;
            continue;
        };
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
    let mut skipped: Vec<_> = skipped
        .into_iter()
        .map(|(suffix, files)| Skipped { suffix, files })
        .collect();
    skipped.sort_by_key(|row| std::cmp::Reverse(row.files));
    let mut found = Answer {
        name,
        notice: NOTICE,
        total: calls.len(),
        items: Vec::new(),
        searched,
        unsupported,
        skipped: Capped::of(skipped, SUFFIX_ROWS),
        unread_macros_naming_it: Capped::of(macros, OPEN_ROWS),
        unread_files: Capped::of(unread, OPEN_ROWS),
        not_followed: NOT_FOLLOWED,
    };
    while wire_bytes(&found) > FRAME_BYTES
        && (found.unread_files.drop_last()
            || found.unread_macros_naming_it.drop_last()
            || found.skipped.drop_last())
    {}
    // The order is stable: by file, then by line. So pages neither overlap nor skip.
    found.items = calls;
    Ok(found)
}

/// Not less than the bytes that Python's `json.dumps` writes for the answer: it puts a space after
/// each `,` and `:` and escapes each character outside ASCII.
fn wire_bytes(answer: &Answer) -> usize {
    serde_json::to_vec(answer).map_or(usize::MAX, |bytes| {
        bytes
            .iter()
            .map(|byte| match byte {
                b',' | b':' => 2,
                0x7f => 6,
                0x80.. => 3,
                _ => 1,
            })
            .sum()
    })
}

fn suffix(file: &str) -> String {
    Path::new(file).extension().map_or_else(
        || "(none)".to_owned(),
        |s| s.to_string_lossy().to_lowercase(),
    )
}

fn language(file: &str) -> Option<Profile> {
    let suffix = suffix(file);
    let (language, _) = SUFFIXES
        .lines()
        .filter_map(|row| row.split_once(" ."))
        .find(|(_, known)| *known == suffix)?;
    Profile::ALL
        .iter()
        .copied()
        .find(|profile| profile.language_name() == language)
}

#[cfg(test)]
#[path = "../tests/unit/who_calls_tests.rs"]
mod tests;
