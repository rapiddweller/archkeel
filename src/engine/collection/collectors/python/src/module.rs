// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One parsed module and the evidence of its source locations (`source.ParsedModule`).
//!
//! A location is `source.location` of a statement: the line, the end line and the column in
//! UTF-8 bytes, as CPython counts them. The excerpt is `_excerpt`, and the evidence of the file
//! itself is `source_records.file_evidence`.

use std::collections::BTreeMap;

use archkeel_facts::envelope::Evidence;
use archkeel_facts::identity::evidence_id;
use ruff_python_ast::{Alias, Expr, ModModule, Stmt};
use ruff_python_parser::Parsed;
use ruff_text_size::{Ranged, TextRange};

#[path = "definition.rs"]
pub(crate) mod definition;

use crate::names::package_for;
use crate::source::Lines;

#[path = "builtin_roles.rs"]
pub(crate) mod builtin_roles;
#[path = "namespace_tables.rs"]
pub(crate) mod namespace_tables;

pub(crate) struct Module {
    pub rel: String,
    pub name: String,
    pub package: String,
    text: String,
    lines: Lines,
    pub tree: ModModule,
    pub comments: Vec<TextRange>,
}

/// The evidence of a scan by its id, sorted as the Python collector sorts it.
pub(crate) type EvidenceMap = BTreeMap<String, Evidence>;

/// `source._import_bindings`: the names that one import statement binds.
pub(crate) fn import_bindings(statement: &Stmt) -> Vec<String> {
    let (names, dotted) = match statement {
        Stmt::Import(node) => (&node.names, true),
        Stmt::ImportFrom(node) => (&node.names, false),
        _ => return Vec::new(),
    };
    names
        .iter()
        .filter(|alias| alias.name.as_str() != "*")
        .map(|alias| alias_binding(alias, dotted))
        .collect()
}

fn alias_binding(alias: &Alias, dotted: bool) -> String {
    match &alias.asname {
        Some(asname) => asname.id.to_string(),
        None if dotted => first_part(alias.name.as_str()).to_owned(),
        None => alias.name.id.to_string(),
    }
}

pub(crate) fn first_part(dotted: &str) -> &str {
    dotted.split('.').next().unwrap_or(dotted)
}

pub(crate) struct Location {
    pub line: i64,
    pub end_line: i64,
    pub column: i64,
}

impl Module {
    /// Byte offsets allow a reader to compare a use with an enclosing effect site.
    pub(crate) fn span(node: &impl Ranged) -> std::ops::Range<usize> {
        node.start().to_usize()..node.end().to_usize()
    }

    pub(crate) fn new(rel: String, name: String, text: String, parsed: Parsed<ModModule>) -> Self {
        let lines = Lines::new(&text);
        let package = package_for(&name);
        Self {
            rel,
            name,
            package,
            text,
            lines,
            comments: parsed
                .tokens()
                .iter()
                .filter(|token| token.kind().is_comment())
                .map(Ranged::range)
                .collect(),
            tree: parsed.into_syntax(),
        }
    }

    /// The source text of the module.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The source line and its offset for joining a SCIP occurrence.
    pub(crate) fn line(&self, zero_based: usize) -> Option<(&str, usize)> {
        let line = zero_based.checked_add(1)?;
        Some((
            self.lines.text(&self.text, line)?,
            self.lines.start_of_line(line)?,
        ))
    }

    /// The exact source of a parsed expression.
    pub(crate) fn source_of(&self, node: &impl Ranged) -> Option<&str> {
        self.text
            .get(node.start().to_usize()..node.end().to_usize())
    }

    /// `module.path.name == "__init__.py"`.
    pub(crate) fn is_init(&self) -> bool {
        self.rel.rsplit('/').next() == Some("__init__.py")
            && (self.name != "__init__" || self.rel.ends_with("__init__/__init__.py"))
    }

    /// The line, the end line and the column of a statement.
    pub(crate) fn location(&self, node: &impl Ranged) -> Location {
        let start = node.start().to_usize();
        let line = self.lines.line(start).max(1);
        let end_line = self.lines.line(node.end().to_usize());
        let column = start - self.lines.start_of(start);
        Location {
            line: to_i64(line),
            end_line: to_i64(end_line),
            column: to_i64(column),
        }
    }

    /// The stable identity of a location, without adding it to the evidence.
    pub(crate) fn evidence_id(&self, node: &impl Ranged) -> String {
        let Location {
            line,
            end_line,
            column,
        } = self.location(node);
        evidence_id(&self.rel, line, end_line, column)
    }

    /// `add_evidence`: file the location of a statement and return its id.
    pub(crate) fn evidence(&self, evidence: &mut EvidenceMap, node: &impl Ranged) -> String {
        let Location {
            line,
            end_line,
            column,
        } = self.location(node);
        let raw = usize::try_from(line)
            .ok()
            .and_then(|line| self.lines.text(&self.text, line))
            .map_or("", rstrip);
        // Bound single-line excerpts so a multi-thousand-site statement on one long line does not
        // allocate O(N^2) duplicate line copies in EvidenceMap.
        let excerpt = if raw.len() > 256 {
            let mut end = 256;
            while !raw.is_char_boundary(end) {
                end -= 1;
            }
            &raw[..end]
        } else {
            raw
        };
        file(
            evidence,
            Evidence::at(&self.rel, line, end_line, column, excerpt),
        )
    }

    /// `file_evidence`: line 1 when it holds text, else line 0 for the file itself.
    pub(crate) fn file_evidence(&self, evidence: &mut EvidenceMap) -> String {
        let first = rstrip(self.lines.text(&self.text, 1).unwrap_or(""));
        let item = if first.is_empty() {
            Evidence::at(&self.rel, 0, 0, 0, "")
        } else {
            Evidence::at(&self.rel, 1, 1, 0, first)
        };
        file(evidence, item)
    }
}

fn file(evidence: &mut EvidenceMap, item: Evidence) -> String {
    let id = item.id.as_str().to_owned();
    debug_assert_eq!(
        id,
        evidence_id(&item.file, item.line, item.end_line, item.column)
    );
    evidence.insert(id.clone(), item);
    id
}

fn to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// `str.rstrip()`: Python strips its `isspace` characters, which are the Unicode white space and
/// the four separators U+001C to U+001F.
pub(crate) use archkeel_text::rstrip;

#[cfg(test)]
#[path = "../tests/unit/survey/module_tests.rs"]
mod tests;

/// The identifier of an expression that is a plain name.
pub(crate) fn plain_name(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(name) => Some(name.id.as_str()),
        _ => None,
    }
}
