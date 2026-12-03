// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the module references and the unprovable patterns of one file (`parse.parse`).

use crate::concerns::{self, Concern};
use crate::export_names::{local_exports, LocalExports};
use crate::import_bindings::{of_export, of_statement, ImportBinding};
use crate::kinds::K;
use crate::references::{self, Reference};
use crate::scan::scan;
use crate::source::Source;
use crate::source_input::{classify_file, Reach};
use crate::syntax::Parsers;
use crate::tree::cx::Cx;
use crate::tree::nodes::named_children;

/// What the import records read from the syntax of a file.
#[derive(Default)]
pub(crate) struct Syntax {
    /// The names that each import statement binds.
    pub import_bindings: Vec<ImportBinding>,
    /// The file has `import` or `export` syntax.
    pub module_syntax: bool,
    /// The names that its own `export` statements declare.
    pub exports: LocalExports,
}

pub(crate) struct Parsed {
    /// The composition must discard the run when the requested bracket-nesting limit was hit.
    pub depth_limited: bool,
    pub references: Vec<Reference>,
    /// The leading `types` directives that name a plain package (#686): type-only references.
    pub directives: Vec<Reference>,
    /// The number of import-bearing nodes of the tree, to check that each has an outcome.
    pub places: usize,
    pub concerns: Vec<Concern>,
    /// A `require` name that is not a plain call may be a local binding, not the loader.
    pub shadows_require: bool,
    /// The line of the first repair that the parser made.
    pub first_error: Option<i64>,
    pub syntax: Syntax,
    pub global_writes: Vec<crate::source::Span>,
    pub global_accesses: Vec<crate::source::Span>,
}

/// Parse one file of a project without `paths` and `baseUrl`; the tests read it.
#[cfg(test)]
pub(crate) fn parse(parsers: &mut Parsers, rel: &str, data: &[u8]) -> Parsed {
    let reach = Reach::default();
    parse_for(parsers, rel, data, reach, None)
}

/// Parse one file of a project; `reach` says which options can map a name to a project file.
pub(crate) fn parse_for(
    parsers: &mut Parsers,
    rel: &str,
    data: &[u8],
    reach: Reach,
    max_bracket_depth: Option<usize>,
) -> Parsed {
    // The filename test of the Python collector ignores one final newline.
    let suffix = classify_file(rel.strip_suffix('\n').unwrap_or(rel));
    // JSX and JavaScript need the TSX grammar; `<T>x` assertions exist only without it.
    let typescript = suffix.is_some_and(|suffix| suffix.parser_typescript());
    let parsed = parsers.parse_file(rel, typescript, data);
    let depth_limited = parsed.as_ref().is_some_and(|(tree, _)| {
        max_bracket_depth.is_some_and(|limit| brackets_too_deep(tree.root_node(), limit))
    });
    let parsed = parsed.filter(|_| !depth_limited);
    let Some((tree, grammar)) = parsed else {
        return Parsed {
            depth_limited,
            references: Vec::new(),
            directives: Vec::new(),
            places: 0,
            concerns: Vec::new(),
            shadows_require: false,
            first_error: Some(1),
            syntax: Syntax::default(),
            global_writes: Vec::new(),
            global_accesses: Vec::new(),
        };
    };
    let source = Source::new(data);
    let root = tree.root_node();
    let writes = crate::outside_forms::writes_of(root, data, false);
    let global_accesses = crate::outside_forms::global_accesses(root, data, |node| {
        writes.iter().any(|write| {
            node.start_byte() >= write.target.start && node.end_byte() <= write.target.end
        })
    });
    let global_writes = writes.into_iter().map(|write| write.span).collect();
    let cx = Cx {
        kinds: &grammar.map,
        source: &source,
    };
    let found_nodes = scan(&grammar.kinds, &source, root);
    let top = named_children(root);
    let syntax = Syntax {
        import_bindings: found_nodes
            .imports
            .iter()
            .flat_map(|statement| of_statement(&cx, *statement))
            .chain(
                found_nodes
                    .exports
                    .iter()
                    .flat_map(|statement| of_export(&cx, *statement)),
            )
            .collect(),
        exports: local_exports(root, &source),
        module_syntax: top.iter().any(|item| {
            matches!(
                cx.k(*item),
                K::ExportStatement | K::ImportStatement | K::ImportAlias
            )
        }),
    };
    let extracted = references::trusted(&source, root, &found_nodes);
    let references = extracted.trusted;
    let directives = concerns::type_directives(&source, root, &found_nodes, reach.type_roots);
    let found = concerns::read(
        &source,
        root,
        &found_nodes,
        &references,
        suffix,
        (syntax.module_syntax, reach),
    );
    let first_error = found_nodes
        .errors
        .iter()
        .min_by_key(|node| node.start_byte())
        .map(|node| source.span(*node, None).line);
    Parsed {
        depth_limited: false,
        references,
        directives,
        places: grammar.places.count(&source, root),
        concerns: found.list,
        shadows_require: found.shadows_require,
        first_error,
        syntax,
        global_writes,
        global_accesses,
    }
}

fn brackets_too_deep(root: tree_sitter::Node<'_>, limit: usize) -> bool {
    let (mut cursor, mut depth) = (root.walk(), 0);
    loop {
        depth += usize::from(bracketed(cursor.node()));
        if depth > limit {
            return true;
        }
        if cursor.goto_first_child() {
            continue;
        }
        loop {
            depth -= usize::from(bracketed(cursor.node()));
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return false;
            }
        }
    }
}

fn bracketed(node: tree_sitter::Node<'_>) -> bool {
    // Expression/statement chains deepen the AST without nesting source delimiters.
    matches!(
        node.kind(),
        "arguments"
            | "formal_parameters"
            | "parenthesized_expression"
            | "parenthesized_type"
            | "statement_block"
            | "class_body"
            | "object"
            | "object_pattern"
            | "object_type"
            | "array"
            | "array_pattern"
            | "tuple_type"
            | "type_arguments"
            | "type_parameters"
            | "jsx_element"
            | "jsx_fragment"
            | "jsx_expression"
    )
}

#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
