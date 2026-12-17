// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Ask rust-analyzer for the definitions of each written call name of the scanned files.

use std::collections::BTreeMap;

use ra_ap_hir::Semantics;
use ra_ap_ide::{Analysis, FilePosition, GotoDefinitionConfig, RaFixtureConfig, TextSize};
use ra_ap_ide_db::FileId;
use ra_ap_syntax::ast::HasArgList;
use ra_ap_syntax::{ast, AstNode};

use serde::{Deserialize, Serialize};

use super::graph::Loaded;

/// A place in a scanned file: path, 1-based line and 0-based column in characters, as the
/// written call sites and the definition anchors of the collector count them.
pub(super) type Place = (String, i64, i64);

/// The definitions that rust-analyzer gave for one written call name.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Answer {
    /// The anchor of the written site: the `(` of a call, the name of a method call.
    pub(super) site: Place,
    /// Each definition in a scanned file, at its name, with the name.
    pub(super) local: Vec<(Place, String)>,
    /// The definitions outside the scanned files, for example in `std`.
    pub(super) outside: usize,
}

/// The most threads that ask rust-analyzer at once: the gain flattens, the CPU cost grows.
const MAX_THREADS: usize = 4;
/// The stack of a query thread: name resolution and inference recurse deeply.
const STACK_BYTES: usize = 8 << 20;

/// A written call: its file and the offsets of its anchor and of its name.
type Site = (FileId, TextSize, TextSize);
/// Each scanned file by id: its path and its text.
type Files<'a> = BTreeMap<FileId, (&'a str, &'a str)>;

/// Every call and method call name of the scanned files, in file and offset order.
pub(super) fn answers(loaded: &Loaded) -> Result<Vec<Answer>, String> {
    let files: Files<'_> = loaded
        .local
        .iter()
        .map(|(rel, id, text)| (*id, (rel.as_str(), text.as_str())))
        .collect();
    let sites = written_sites(loaded, &files);
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(1, MAX_THREADS)
        .min(sites.len().max(1));
    let size = sites.len().div_ceil(threads).max(1);
    if threads == 1 {
        return resolve(&loaded.host.analysis(), &sites, &files);
    }
    // One snapshot of the one database for each range; the ranges join in order.
    let ranges: Vec<_> = sites
        .chunks(size)
        .map(|range| (range, loaded.host.analysis()))
        .collect();
    std::thread::scope(|scope| {
        let mut running = Vec::new();
        for (range, analysis) in ranges {
            let files = &files;
            let spawned = std::thread::Builder::new()
                .name("archkeel-rust-navigation".to_owned())
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, move || resolve(&analysis, range, files))
                .map_err(|why| format!("cannot start a navigation thread: {why}"))?;
            running.push(spawned);
        }
        let mut found = Vec::new();
        for handle in running {
            let part = handle
                .join()
                .map_err(|_| "a navigation thread stopped".to_owned())??;
            found.extend(part);
        }
        Ok(found)
    })
}

/// The written calls of each file, parsed as `goto_definition` parses: with the edition of the
/// crate of the file, not the newest.
fn written_sites(loaded: &Loaded, files: &Files<'_>) -> Vec<Site> {
    let sema = Semantics::new(loaded.host.raw_database());
    let mut sites = Vec::new();
    for id in files.keys() {
        let tree = sema.parse_guess_edition(*id);
        sites.extend(
            tree.syntax()
                .descendants()
                .filter_map(written)
                .map(|(anchor, name)| (*id, anchor, name)),
        );
    }
    sites
}

/// Ask rust-analyzer for the definitions of each site, in order.
fn resolve(analysis: &Analysis, sites: &[Site], files: &Files<'_>) -> Result<Vec<Answer>, String> {
    let config = GotoDefinitionConfig {
        ra_fixture: RaFixtureConfig::default(),
    };
    let mut found = Vec::with_capacity(sites.len());
    for &(id, anchor, name) in sites {
        let Some(&(rel, text)) = files.get(&id) else {
            continue;
        };
        let position = FilePosition {
            file_id: id,
            offset: name,
        };
        let targets = analysis
            .goto_definition(position, &config)
            .map_err(cancelled)?
            .map(|range| range.info)
            .unwrap_or_default();
        let mut answer = Answer {
            site: place(rel, text, anchor),
            local: Vec::new(),
            outside: 0,
        };
        for target in targets {
            let start = target.focus_range.unwrap_or(target.full_range).start();
            match files.get(&target.file_id) {
                Some((file, body)) => answer
                    .local
                    .push((place(file, body, start), target.name.as_str().to_owned())),
                None => answer.outside += 1,
            }
        }
        answer.local.sort();
        answer.local.dedup();
        found.push(answer);
    }
    Ok(found)
}

/// The anchor and the name offset of a call with a path callee or of a method call.
fn written(node: ra_ap_syntax::SyntaxNode) -> Option<(TextSize, TextSize)> {
    if let Some(call) = ast::CallExpr::cast(node.clone()) {
        let ast::Expr::PathExpr(path) = call.expr()? else {
            return None;
        };
        let name = path.path()?.segment()?.name_ref()?;
        let open = call.arg_list()?.l_paren_token()?;
        return Some((
            open.text_range().start(),
            name.syntax().text_range().start(),
        ));
    }
    let call = ast::MethodCallExpr::cast(node)?;
    let start = call.name_ref()?.syntax().text_range().start();
    Some((start, start))
}

fn place(rel: &str, text: &str, offset: TextSize) -> Place {
    let offset = usize::from(offset).min(text.len());
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rfind('\n')
        .map_or(before, |end| &before[end + 1..])
        .chars()
        .count();
    (
        rel.to_owned(),
        i64::try_from(line).unwrap_or(i64::MAX),
        i64::try_from(column).unwrap_or(i64::MAX),
    )
}

fn cancelled(_: ra_ap_ide_db::base_db::salsa::Cancelled) -> String {
    "rust-analyzer cancelled a query".to_owned()
}

#[cfg(test)]
#[path = "../../tests/unit/analyzer_query_tests.rs"]
mod tests;
