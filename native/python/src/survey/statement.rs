// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The hash of the statement that holds a trojan horse site (AD-1480). A contract that states it
//! declares this code, not only a name in a scope: an edit of the code makes the declaration
//! unmatched, and an edit above it does not.

use std::collections::HashMap;

use archkeel_facts::data::{OperationAnchor, OperationAnchors, RuntimeSite, RuntimeSiteKind};
use archkeel_facts::identity::sha256_hex;
use ruff_python_ast::Stmt;
use ruff_text_size::Ranged;

use super::hazards::Site;
use crate::module::Module;

#[derive(Default)]
pub(super) struct ItemPath(Vec<(String, usize)>);

impl ItemPath {
    pub(super) fn enter(&mut self, stmt: &Stmt) -> bool {
        let name = match stmt {
            Stmt::ClassDef(node) => &node.name,
            Stmt::FunctionDef(node) => &node.name,
            _ => return false,
        };
        self.0.push((name.to_string(), stmt.start().to_usize() + 1));
        true
    }

    pub(super) fn leave(&mut self) {
        self.0.pop();
    }

    pub(super) fn snapshot(&self) -> (String, usize) {
        let item = self
            .0
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let instance = self.0.last().map_or(0, |(_, instance)| *instance);
        (item, instance)
    }
}

pub(super) struct AnchoredStatement {
    anchor: OperationAnchor,
    statement: String,
}

pub(super) fn namespace_site(
    writer: bool,
    path: &str,
    caller: &str,
    AnchoredStatement { anchor, statement }: AnchoredStatement,
    targets: &std::collections::BTreeSet<String>,
) -> (RuntimeSiteKind, Option<RuntimeSite>) {
    if writer {
        return (
            RuntimeSiteKind::PythonWriter,
            Some(RuntimeSite::writer(
                path,
                caller,
                anchor,
                statement,
                targets.iter().cloned().collect(),
            )),
        );
    }
    let effect = serde_json::to_string(&(statement, targets)).ok();
    (
        RuntimeSiteKind::PythonRuntime,
        effect.and_then(|effect| RuntimeSite::exact(path, caller, anchor, &effect)),
    )
}

pub(super) fn anchored(
    anchors: &mut OperationAnchors,
    module: &Module,
    item: &ItemPath,
    statement: &impl Ranged,
) -> Option<AnchoredStatement> {
    let statement = normalize(module.source_of(statement)?);
    let (item, instance) = item.snapshot();
    let anchor = anchors.next(&module.rel, (&item, instance), &statement)?;
    Some(AnchoredStatement { anchor, statement })
}

/// The hashes of the statements of a scan, one for each module and range: a statement with many
/// sites is lexed once.
#[derive(Default)]
pub(super) struct Hashes(HashMap<(usize, usize, usize), String>);

impl Hashes {
    /// The hash of the statement of `site`, when the walk states it and its range holds the site.
    /// Any other range is no proof of the code of the site: no hash, so no match.
    pub(super) fn of(&mut self, index: usize, module: &Module, site: &Site) -> Option<String> {
        let range = site
            .statement
            .filter(|range| range.contains_range(site.range))?;
        let text = module.source_of(&range)?;
        let key = (index, range.start().to_usize(), range.end().to_usize());
        Some(self.0.entry(key).or_insert_with(|| hash(text)).clone())
    }
}

/// The first 16 hex digits of the SHA-256 of the tokens of `text`, in one line: whitespace,
/// line breaks and comments do not change it, and each other token does.
pub(super) fn hash(text: &str) -> String {
    let mut digest = sha256_hex(normalize(text).as_bytes());
    digest.truncate(16);
    digest
}

/// Keep token boundaries without retaining comments or whitespace.
pub(super) fn normalize(text: &str) -> String {
    let mut joined = String::new();
    for range in crate::parse::code_tokens(text) {
        if let Some(token) = text.get(range) {
            joined.push_str(token);
            joined.push('\u{1f}');
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::{hash, normalize};

    #[test]
    fn whitespace_and_comments_do_not_change_it_and_code_does() {
        let site = hash("eval('1+1')");
        assert_eq!(site, hash("eval(  '1+1'  # a formula\n)"));
        assert_ne!(site, hash("eval(input())"));
        assert_ne!(site, hash("eval('1+2')"));
        assert_eq!(site.len(), 16);
        assert_eq!(
            normalize("eval('1+1')"),
            normalize("eval(  '1+1'  # formula\n)")
        );
    }
}
