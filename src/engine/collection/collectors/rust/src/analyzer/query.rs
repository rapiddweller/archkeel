// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Ask rust-analyzer for the definitions of each written call name of the scanned files.

use std::collections::BTreeMap;

use ra_ap_hir::Semantics;
use ra_ap_ide::{Analysis, FilePosition, GotoDefinitionConfig, RaFixtureConfig, TextSize};
use ra_ap_ide_db::line_index::{LineIndex, WideEncoding};
use ra_ap_ide_db::FileId;
use ra_ap_syntax::ast::HasArgList;
use ra_ap_syntax::{ast, AstNode};
use triomphe::Arc;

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
/// Each scanned file by id: its path and its line index.
type Files<'a> = BTreeMap<FileId, (&'a str, Arc<LineIndex>)>;

/// Every call and method call name of the scanned files, in file and offset order.
pub(super) fn answers(loaded: &Loaded) -> Result<Vec<Answer>, String> {
    let analysis = loaded.host.analysis();
    let files = indexed(loaded, &analysis)?;
    let sites = written_sites(loaded, &files)?;
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(1, MAX_THREADS)
        .min(sites.len().max(1));
    let size = sites.len().div_ceil(threads).max(1);
    if threads == 1 {
        return resolve(&analysis, &sites, &files);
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

/// The path and the line index of each scanned file, made once before any query thread starts.
fn indexed<'a>(loaded: &'a Loaded, analysis: &Analysis) -> Result<Files<'a>, String> {
    let mut files = Files::new();
    for (rel, id) in &loaded.local {
        let index = analysis.file_line_index(*id).map_err(cancelled)?;
        files.insert(*id, (rel.as_str(), index));
    }
    Ok(files)
}

/// The written calls of each file, parsed as `goto_definition` parses: with the edition of the
/// crate of the file, not the newest.
fn written_sites(loaded: &Loaded, files: &Files<'_>) -> Result<Vec<Site>, String> {
    let sema = Semantics::new(loaded.host.raw_database());
    let mut sites = Vec::new();
    for (id, (rel, _)) in files {
        let tree = sema.parse_guess_edition(*id);
        for node in tree.syntax().descendants() {
            if let Some((anchor, name)) = written(node.clone()) {
                sites.push((*id, anchor, name));
                continue;
            }
            let Some(call) = ast::MacroCall::cast(node) else {
                continue;
            };
            let name = call.path().and_then(|path| path.segment()?.name_ref());
            if name.is_some_and(|name| name.text() == "include")
                && sema
                    .expand_allowed_builtins(&call)
                    .is_none_or(|result| result.err.is_some())
            {
                return Err(format!("Cannot expand include! in {rel}"));
            }
        }
    }
    Ok(sites)
}

/// Ask rust-analyzer for the definitions of each site, in order.
fn resolve(analysis: &Analysis, sites: &[Site], files: &Files<'_>) -> Result<Vec<Answer>, String> {
    let config = GotoDefinitionConfig {
        ra_fixture: RaFixtureConfig::default(),
    };
    let mut found = Vec::with_capacity(sites.len());
    for &(id, anchor, name) in sites {
        let Some((rel, index)) = files.get(&id) else {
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
            site: place(rel, index, anchor)?,
            local: Vec::new(),
            outside: 0,
        };
        for target in targets {
            let start = target.focus_range.unwrap_or(target.full_range).start();
            match files.get(&target.file_id) {
                Some((file, index)) => answer
                    .local
                    .push((place(file, index, start)?, target.name.as_str().to_owned())),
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

/// The 1-based line and the 0-based column in characters of `offset`, from the line index of
/// rust-analyzer. An offset outside the file is a failure, never a guess.
fn place(rel: &str, index: &LineIndex, offset: TextSize) -> Result<Place, String> {
    let at = index
        .try_line_col(offset)
        .and_then(|at| index.to_wide(WideEncoding::Utf32, at))
        .ok_or_else(|| format!("rust-analyzer gave a position outside {rel}"))?;
    Ok((rel.to_owned(), i64::from(at.line) + 1, i64::from(at.col)))
}

fn cancelled(_: ra_ap_ide_db::base_db::salsa::Cancelled) -> String {
    "rust-analyzer cancelled a query".to_owned()
}

#[cfg(test)]
#[path = "../../tests/unit/analyzer_query_tests.rs"]
mod tests;
