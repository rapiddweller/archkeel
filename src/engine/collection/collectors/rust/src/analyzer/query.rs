// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Ask rust-analyzer for the definitions of each written call name of the scanned files.

use std::collections::BTreeMap;

use ra_ap_hir::Semantics;
use ra_ap_ide::{FilePosition, GotoDefinitionConfig, RaFixtureConfig, TextSize};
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

/// Every call and method call name of the scanned files, in file and offset order.
pub(super) fn answers(loaded: &Loaded) -> Result<Vec<Answer>, String> {
    let analysis = loaded.host.analysis();
    // Parse as `goto_definition` does: with the edition of the crate of the file, not the newest.
    let sema = Semantics::new(loaded.host.raw_database());
    let files: BTreeMap<FileId, (&str, &str)> = loaded
        .local
        .iter()
        .map(|(rel, id, text)| (*id, (rel.as_str(), text.as_str())))
        .collect();
    let config = GotoDefinitionConfig {
        ra_fixture: RaFixtureConfig::default(),
    };
    let mut found = Vec::new();
    for (id, (rel, text)) in &files {
        let tree = sema.parse_guess_edition(*id);
        for node in tree.syntax().descendants() {
            let Some((anchor, name)) = written(node) else {
                continue;
            };
            let position = FilePosition {
                file_id: *id,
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
