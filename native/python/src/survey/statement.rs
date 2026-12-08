// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The hash of the statement that holds a trojan horse site (AD-1480). A contract that states it
//! declares this code, not only a name in a scope: an edit of the code makes the declaration
//! unmatched, and an edit above it does not.

use std::collections::HashMap;

use archkeel_facts::data::{OperationAnchor, RuntimeSite, RuntimeSiteKind};
use archkeel_facts::identity::sha256_hex;
use ruff_python_ast::Stmt;
use ruff_text_size::{Ranged, TextRange};

use crate::module::Module;

#[derive(Default)]
pub(super) struct ItemPath(Vec<(String, TextRange)>);

impl ItemPath {
    pub(super) fn enter(&mut self, stmt: &Stmt) -> bool {
        let name = match stmt {
            Stmt::ClassDef(node) => &node.name,
            Stmt::FunctionDef(node) => &node.name,
            _ => return false,
        };
        self.0.push((name.to_string(), stmt.range()));
        true
    }

    pub(super) fn leave(&mut self) {
        self.0.pop();
    }

    pub(super) fn snapshot(&self) -> String {
        let names: Vec<&str> = self.0.iter().map(|(name, _)| name.as_str()).collect();
        names.join(".")
    }

    /// The source range of the innermost item that holds the place.
    fn range(&self) -> Option<TextRange> {
        self.0.last().map(|(_, range)| *range)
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

/// The digest of the normalised text of each item that holds a site, for one module.
#[derive(Default)]
pub(super) struct ItemDigests(HashMap<Option<TextRange>, String>);

impl ItemDigests {
    fn of(&mut self, module: &Module, item: Option<TextRange>) -> String {
        let whole = module.tree.range();
        self.0
            .entry(item)
            .or_insert_with(|| {
                let text = module.source_of(&item.unwrap_or(whole)).unwrap_or_default();
                hash(text)
            })
            .clone()
    }
}

/// The anchor binds the qualified name of the item, the digest of the whole item (the module for a
/// statement at the module level) and the normalised statement: no position. A change anywhere in
/// the item changes the anchor, so an approval of an operation ends with the item that it named; a
/// restored, byte-identical item holds it again. Two writes of one item that read the same share
/// the anchor: they are ambiguous, and no approval applies to either.
pub(super) fn anchored(
    module: &Module,
    item: &ItemPath,
    statement: &impl Ranged,
    digests: &mut ItemDigests,
) -> Option<AnchoredStatement> {
    let text = normalize(module.source_of(statement)?);
    let scope = format!(
        "{}\u{1f}{}",
        item.snapshot(),
        digests.of(module, item.range())
    );
    let anchor = OperationAnchor::of(&scope, &text)?;
    Some(AnchoredStatement {
        anchor,
        statement: text,
    })
}

/// The hashes of the statements of a scan, one for each module and range: a statement with many
/// sites is lexed once.
#[derive(Default)]
pub(super) struct Hashes(HashMap<(usize, usize, usize), String>);

impl Hashes {
    /// The hash of the statement when its range holds the site.
    /// Any other range is no proof of the code of the site: no hash, so no match.
    pub(super) fn of(
        &mut self,
        index: usize,
        module: &Module,
        statement: Option<TextRange>,
        site: TextRange,
    ) -> Option<String> {
        let range = statement.filter(|range| range.contains_range(site))?;
        let text = module.source_of(&range)?;
        let key = (index, range.start().to_usize(), range.end().to_usize());
        Some(self.0.entry(key).or_insert_with(|| hash(text)).clone())
    }
}

/// The runtime witness of a statement, built once for each module, statement, item and caller. A
/// statement with thousands of sites would otherwise be tokenised and hashed once for each site.
#[derive(Default)]
pub(super) struct Witnesses(
    HashMap<(usize, TextRange, String, String), Option<archkeel_facts::data::RuntimeSite>>,
);

impl Witnesses {
    pub(super) fn of(
        &mut self,
        index: usize,
        module: &Module,
        statement: TextRange,
        (item, caller): (&str, &str),
    ) -> Option<archkeel_facts::data::RuntimeSite> {
        let key = (index, statement, item.to_owned(), caller.to_owned());
        self.0
            .entry(key)
            .or_insert_with(|| {
                let operation = normalize(module.source_of(&statement)?);
                let anchor = OperationAnchor::of(item, &operation)?;
                archkeel_facts::data::RuntimeSite::exact(&module.rel, caller, anchor, &operation)
            })
            .clone()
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
    use super::{hash, normalize, Hashes};
    use ruff_text_size::{Ranged, TextRange, TextSize};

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

    #[test]
    fn statement_hash_requires_a_statement_that_contains_the_site() {
        let module = crate::test_module("eval('x')\n", 13);
        let statement = module.tree.body[0].range();
        let site = TextRange::new(TextSize::from(0), TextSize::from(4));
        let outside = TextRange::new(statement.end(), statement.end() + TextSize::from(1));
        let mut hashes = Hashes::default();
        assert_eq!(hashes.of(0, &module, None, site), None);
        assert_eq!(hashes.of(0, &module, Some(statement), outside), None);
        assert_eq!(
            hashes.of(0, &module, Some(statement), site),
            Some(hash("eval('x')"))
        );
    }
}
