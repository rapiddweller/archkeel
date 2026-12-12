// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read the module references and the unprovable patterns of one file (`parse.parse`).

use crate::concerns::{self, Concern};
use crate::export_names::{local_exports, LocalExports};
use crate::import_bindings::{of_export, of_statement, ImportBinding};
use crate::kinds::K;
use std::collections::BTreeMap;

use archkeel_facts::data::RuntimeSite;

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
    pub dynamic_operations: Vec<crate::source::Span>,
    pub declarations: crate::symbols_types::FileDeclarations,
    pub http_gets: Vec<crate::http_get::Site>,
    pub(crate) direct_calls: Option<crate::direct_calls::Module>,
    runtime_sites: BTreeMap<(usize, usize), RuntimeSite>,
}

impl Parsed {
    fn unavailable(depth_limited: bool) -> Self {
        Self {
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
            dynamic_operations: Vec::new(),
            declarations: crate::symbols_types::FileDeclarations::default(),
            runtime_sites: BTreeMap::new(),
            http_gets: Vec::new(),
            direct_calls: None,
        }
    }

    pub(crate) fn runtime_site(
        &self,
        span: &crate::source::Span,
        module: &str,
    ) -> Option<RuntimeSite> {
        let mut site = self
            .runtime_sites
            .get(&(span.bytes.start, span.bytes.end))?
            .clone();
        site.caller = module.to_owned();
        Some(site)
    }
}

/// Parse one file of a project without `paths` and `baseUrl`; the tests read it.
#[cfg(test)]
pub(crate) fn parse(parsers: &mut Parsers, rel: &str, data: &[u8]) -> Parsed {
    let reach = Reach::default();
    parse_for(parsers, rel, data, reach, None, true, None)
}

/// Parse one file of a project; `reach` says which options can map a name to a project file.
pub(crate) fn parse_for(
    parsers: &mut Parsers,
    rel: &str,
    data: &[u8],
    reach: Reach,
    max_bracket_depth: Option<usize>,
    measure_runtime: bool,
    code_index_test_file: Option<bool>,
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
        return Parsed::unavailable(depth_limited);
    };
    let source = Source::new(data);
    let root = tree.root_node();
    let (global_writes, global_accesses, dynamic_operations) =
        runtime_effects(root, &source, measure_runtime);
    let cx = Cx {
        kinds: &grammar.map,
        source: &source,
    };
    let found_nodes = scan(&grammar.kinds, &source, root);
    let top = named_children(root);
    let mut syntax = Syntax {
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
    let runtime_sites = runtime_sites(
        root,
        data,
        rel,
        global_writes
            .iter()
            .chain(&dynamic_operations)
            .chain(&syntax.exports.runtime_exports),
        &references,
    );
    let directives = concerns::type_directives(&source, root, &found_nodes, reach.type_roots);
    let found = concerns::read(
        &source,
        root,
        &found_nodes,
        &references,
        suffix,
        (syntax.module_syntax, reach),
    );
    let (declarations, direct_calls) = code_declarations(
        root,
        &source,
        code_index_test_file,
        &mut syntax.import_bindings,
    );
    let first_error = found_nodes
        .errors
        .iter()
        .min_by_key(|node| node.start_byte())
        .map(|node| source.span(*node, None).line);
    let http_gets = if measure_runtime && first_error.is_none() {
        crate::http_get::sites(&top, &syntax.import_bindings, &source)
    } else {
        Vec::new()
    };
    Parsed {
        depth_limited: false,
        direct_calls,
        http_gets,
        references,
        directives,
        places: grammar.places.count(&source, root),
        concerns: found.list,
        shadows_require: found.shadows_require,
        first_error,
        syntax,
        global_writes,
        global_accesses,
        dynamic_operations,
        declarations,
        runtime_sites,
    }
}

fn code_declarations(
    root: tree_sitter::Node<'_>,
    source: &Source<'_>,
    test_file: Option<bool>,
    bindings: &mut [ImportBinding],
) -> (
    crate::symbols_types::FileDeclarations,
    Option<crate::direct_calls::Module>,
) {
    let mut declarations = crate::symbols_ast::extract(root, source);
    let Some(test_file) = test_file.filter(|_| !root.has_error()) else {
        return (declarations, None);
    };
    let registrations = if test_file {
        crate::test_callbacks::read(root, source)
    } else {
        Default::default()
    };
    let calls = crate::direct_calls::read(root, source, &registrations, bindings).or_else(|| {
        crate::immutable_calls::read(root, source, &registrations, &declarations, bindings)
    });
    declarations.test_callbacks = registrations
        .into_values()
        .map(|(callback, _)| callback)
        .collect();
    (declarations, calls)
}

fn runtime_effects(
    root: tree_sitter::Node<'_>,
    source: &Source<'_>,
    measure: bool,
) -> (
    Vec<crate::source::Span>,
    Vec<crate::source::Span>,
    Vec<crate::source::Span>,
) {
    if !measure {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let writes = crate::outside_forms::writes_of_with_source(root, source, false);
    let accesses = crate::outside_forms::global_accesses_with_source(root, source, |node| {
        writes.iter().any(|write| {
            node.start_byte() >= write.target.start && node.end_byte() <= write.target.end
        })
    });
    let mut globals = Vec::new();
    let mut dynamic = Vec::new();
    for write in writes {
        if write.dynamic || write.opaque {
            // An opaque write already opens a RuntimeExport site; duplicating it into `accesses`
            // emits an unapprovable MissingInput resolution gap for the same span.
            dynamic.push(write.span);
        } else {
            globals.push(write.span);
        }
    }
    (globals, accesses, dynamic)
}

fn runtime_sites<'a>(
    root: tree_sitter::Node<'_>,
    data: &[u8],
    rel: &str,
    writes: impl Iterator<Item = &'a crate::source::Span>,
    references: &'a [Reference],
) -> BTreeMap<(usize, usize), RuntimeSite> {
    let mut spans: Vec<_> = writes
        .chain(
            references
                .iter()
                .filter(|reference| {
                    reference.specifier.is_none() || reference.form == references::Form::Require
                })
                .map(|reference| &reference.span),
        )
        .collect();
    spans.sort_by_key(|span| (span.bytes.start, span.bytes.end));
    spans.dedup_by_key(|span| (span.bytes.start, span.bytes.end));
    crate::outside_forms::runtime_sites(root, &spans, data, rel)
}

pub(crate) fn brackets_too_deep(root: tree_sitter::Node<'_>, limit: usize) -> bool {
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
