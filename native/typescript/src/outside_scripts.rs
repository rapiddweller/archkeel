// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The window of a script outside the scan roots (AD-2390). A JavaScript, TypeScript or HTML
//! file of the repository outside the scan roots (test files, declarations, installed packages
//! and hidden directories excepted) can write a global that scanned code reads. The collector
//! does not resolve which scanned code reads which global, so each such file is one window. A file
//! is a writer when it has a write that replaces or patches a global (`window.x = …`,
//! `globalThis`, `Object.assign(window, …)`, an assignment to an undeclared name or to a member of
//! one) or a top-level binding of a classic script. A file that the collector cannot parse is a
//! window too.

use archkeel_facts::data::GapEffect;
use archkeel_facts::identity::outside_script_id;
use archkeel_facts::ids::FactId;
use archkeel_facts::{GapFact, Record};
use archkeel_snapshot::paths::{join, within};
use archkeel_snapshot::Snapshot;

use crate::collection::Collection;
use crate::outside_forms::writes_of;
use crate::source::Span;
use crate::source_input::{classify_file, skipped_directory};
use crate::test_sources::is_test_source;

impl Collection<'_> {
    /// One window for each script outside the scan roots that can write a global.
    pub(crate) fn outside_scripts(&mut self) {
        let roots = self.roots.clone();
        for rel in outside_files(&mut self.snapshot, &roots) {
            let Some(data) = self.snapshot.read(&rel) else {
                let reason = format!("Script {rel} outside the scan roots cannot be read");
                self.outside_window(&rel, 1, &reason);
                continue;
            };
            let found = programs(&rel, &data)
                .into_iter()
                .find_map(|program| self.global_write(program));
            if let Some((line, what)) = found {
                let reason = format!("Script {rel} outside the scan roots {what}");
                self.outside_window(&rel, line, &reason);
            }
        }
    }

    /// The line and the cause of the first reason to open a window in one program.
    fn global_write(
        &mut self,
        (typescript, module, program): Program,
    ) -> Option<(i64, &'static str)> {
        let Some((tree, _)) = self.parsers.parse(typescript, &program) else {
            return Some((1, "cannot be parsed"));
        };
        let root = tree.root_node();
        if root.has_error() {
            return Some((1, "cannot be parsed"));
        }
        let write = writes_of(root, &program, module).into_iter().next()?;
        Some((write.span.line, "can write a global"))
    }

    fn outside_window(&mut self, rel: &str, line: i64, reason: &str) {
        let span = Span {
            line,
            end_line: line,
            column: 0,
            excerpt: String::new(),
        };
        let evidence = self.cite(rel, &span);
        let mut fact = GapFact::resolution(reason, "");
        if let GapFact::SourceResolutionGap(data) = &mut fact {
            data.runtime_hazard = true;
            data.effect = Some(GapEffect::EveryModule);
            data.file = Some(rel.to_owned());
            data.line = Some(line);
        }
        let id = outside_script_id(rel);
        let record = Record::unknown(FactId::new(id.clone()), reason, Some(&evidence), "", fact);
        self.gaps.entry(id).or_insert(record);
    }
}

/// The source files of the repository outside the scan roots, sorted.
fn outside_files(snapshot: &mut Snapshot, roots: &[String]) -> Vec<String> {
    let inside = |path: &str| roots.iter().any(|root| within(root, path));
    let mut found = Vec::new();
    let mut pending = vec![".".to_owned()];
    while let Some(directory) = pending.pop() {
        let (files, children) = snapshot.entries(&directory);
        for name in files {
            let rel = join(&directory, &name);
            if !inside(&rel) && outside_source(&rel) {
                Vec::push(&mut found, rel);
            }
        }
        for child in children {
            let path = join(&directory, &child);
            let name = String::as_str(&child);
            let skipped = skipped_directory(name);
            // A directory below a scan root is scanned; a directory above one is walked for its
            // other entries.
            if !skipped && !inside(&path) {
                Vec::push(&mut pending, path);
            }
        }
    }
    found.sort();
    found
}

/// A JavaScript, TypeScript or HTML file that is no declaration and no test file.
fn outside_source(rel: &str) -> bool {
    if is_test_source(rel) {
        return false;
    }
    let lower = rel.to_ascii_lowercase();
    let page = lower.ends_with(".html") || lower.ends_with(".htm");
    let code = classify_file(rel).is_some_and(|suffix| {
        matches!(
            suffix.source_kind(),
            Some(
                crate::source_input::SourceKind::JavaScript
                    | crate::source_input::SourceKind::TypeScript
            )
        )
    });
    page || code
}

/// One program of a file: the grammar, the module flag and the bytes.
type Program = (bool, bool, Vec<u8>);

/// The programs of a file: the grammar (TypeScript or TSX), whether the program is a module by
/// its element (`type="module"`), and the bytes. A code file is one program; a page gives one
/// program for each inline script, each with the other bytes blanked so that the lines stay the
/// lines of the page.
fn programs(rel: &str, data: &[u8]) -> Vec<Program> {
    match classify_file(rel) {
        Some(suffix) => vec![(suffix.parser_typescript(), false, data.to_vec())],
        None => crate::outside_page::inline_scripts(data)
            .into_iter()
            .map(|(module, program)| (false, module, program))
            .collect(),
    }
}

#[cfg(test)]
#[path = "outside_scripts_tests.rs"]
mod tests;
