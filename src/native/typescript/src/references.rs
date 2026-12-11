// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The module references of one file: `import`, `export ... from`, `import()`, `require()`.
//!
//! One query finds the nodes. A reference inside a region that the parser had to repair is not
//! a fact, so it is dropped (`parse._in_error`).

use std::collections::HashMap;

use archkeel_facts::vocab::Kind;
use tree_sitter::Node;

use crate::scan::Scan;
use crate::source::{Source, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Form {
    Import,
    Reexport,
    ImportEquals,
    DynamicImport,
    ImportType,
    Require,
}

impl Form {
    /// The record kind of the form (archkeel-facts, AD-345).
    pub(crate) fn kind(self) -> Kind {
        match self {
            Form::Import => Kind::Import,
            Form::Reexport => Kind::Reexport,
            Form::ImportEquals => Kind::ImportEquals,
            Form::DynamicImport => Kind::DynamicImport,
            Form::ImportType => Kind::ImportType,
            Form::Require => Kind::Require,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        self.kind().as_str()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    pub form: Form,
    /// `None` when the argument is not a plain string, so no module can be named.
    pub specifier: Option<String>,
    pub type_only: bool,
    pub module_level: bool,
    /// A `resolution-mode` attribute replaces the mode that a resolver would derive.
    pub mode_override: bool,
    pub span: Span,
}

fn children<'t>(node: Option<Node<'t>>, kind: &str) -> Vec<Node<'t>> {
    node.map(|node| {
        crate::tree::nodes::children(node)
            .into_iter()
            .filter(|child| child.kind() == kind)
            .collect()
    })
    .unwrap_or_default()
}

fn has_type_keyword(node: Node) -> bool {
    crate::tree::nodes::children(node)
        .into_iter()
        .any(|child| child.kind() == "type")
}

/// `parse._literal`: the module text of a string without escapes or substitutions.
pub(crate) fn literal(node: Option<Node>, source: &Source) -> Option<String> {
    let node = node.filter(|node| matches!(node.kind(), "string" | "template_string"))?;
    let text = source.text(node);
    if text.contains('\\') {
        return None;
    }
    if node.kind() == "template_string" {
        let mut has_sub = false;
        crate::tree::nodes::each_child(node, |child| {
            if child.kind() == "template_substitution" {
                has_sub = true;
            }
        });
        if has_sub {
            return None;
        }
    }
    let mut chars = text.chars();
    chars.next();
    chars.next_back();
    Some(chars.as_str().to_owned())
}

/// `import type`, or every named specifier marked `type` with no default import.
fn type_only(statement: Node, specifiers: &[Node], default: bool) -> bool {
    let marked = !specifiers.is_empty() && specifiers.iter().all(|item| has_type_keyword(*item));
    has_type_keyword(statement) || (marked && !default)
}

fn mode_override(node: Node, source: &Source) -> bool {
    source.text(node).contains("resolution-mode")
}

fn import(node: Node, source: &Source, module_level: bool) -> Reference {
    let clause = children(Some(node), "import_clause").into_iter().next();
    let required = children(Some(node), "import_require_clause")
        .into_iter()
        .next();
    let named = children(
        children(clause, "named_imports").into_iter().next(),
        "import_specifier",
    );
    let holder = required.unwrap_or(node);
    let string = children(Some(holder), "string").into_iter().next();
    Reference {
        form: if required.is_none() {
            Form::Import
        } else {
            Form::ImportEquals
        },
        specifier: literal(string, source),
        type_only: type_only(node, &named, !children(clause, "identifier").is_empty()),
        module_level,
        mode_override: mode_override(node, source),
        span: source.span(node, None),
    }
}

fn export(node: Node, source: &Source, module_level: bool) -> Reference {
    let clause = children(Some(node), "export_clause").into_iter().next();
    let string = children(Some(node), "string").into_iter().next();
    Reference {
        form: Form::Reexport,
        specifier: literal(string, source),
        type_only: type_only(node, &children(clause, "export_specifier"), false),
        module_level,
        mode_override: mode_override(node, source),
        span: source.span(node, None),
    }
}

/// `parse._argument`: the first named child of the arguments, which can be a comment.
fn argument(call: Node) -> Option<Node> {
    let arguments = children(Some(call), "arguments").into_iter().next()?;
    arguments.named_child(0)
}

#[derive(Clone, Copy)]
struct ContextKinds {
    program: u16,
    import_statement: u16,
    export_statement: u16,
    call_expression: u16,
    as_expression: u16,
    satisfies_expression: u16,
    type_query: u16,
    member_expression: u16,
    subscript_expression: u16,
    type_annotation: u16,
    type_arguments: u16,
    type_alias_declaration: u16,
    type_parameter: u16,
    extends_type_clause: u16,
    implements_clause: u16,
}

impl ContextKinds {
    fn new(language: &tree_sitter::Language) -> Self {
        let named = |name: &str| language.id_for_node_kind(name, true);
        Self {
            program: named("program"),
            import_statement: named("import_statement"),
            export_statement: named("export_statement"),
            call_expression: named("call_expression"),
            as_expression: named("as_expression"),
            satisfies_expression: named("satisfies_expression"),
            type_query: named("type_query"),
            member_expression: named("member_expression"),
            subscript_expression: named("subscript_expression"),
            type_annotation: named("type_annotation"),
            type_arguments: named("type_arguments"),
            type_alias_declaration: named("type_alias_declaration"),
            type_parameter: named("type_parameter"),
            extends_type_clause: named("extends_type_clause"),
            implements_clause: named("implements_clause"),
        }
    }

    fn is_type_parent(self, id: u16) -> bool {
        id == self.type_annotation
            || id == self.type_arguments
            || id == self.type_query
            || id == self.type_alias_declaration
            || id == self.type_parameter
            || id == self.extends_type_clause
            || id == self.implements_clause
    }

    fn is_candidate(self, id: u16) -> bool {
        id == self.import_statement || id == self.export_statement || id == self.call_expression
    }
}

#[derive(Clone, Copy, Default)]
struct NodeContext<'t> {
    ancestor_in_error: bool,
    in_type: bool,
    top_level: bool,
    query_start: Option<Node<'t>>,
}

#[derive(Clone, Copy)]
struct Frame<'t> {
    node: Node<'t>,
    kind_id: u16,
    ctx: NodeContext<'t>,
}

fn child_context<'t>(parent: &Frame<'t>, child: Node<'t>, kinds: ContextKinds) -> NodeContext<'t> {
    let p = parent.node;
    let p_id = parent.kind_id;
    // `value as T` and `value satisfies T` start with the value; only what follows is a type.
    let in_type = parent.ctx.in_type
        || kinds.is_type_parent(p_id)
        || ((p_id == kinds.as_expression || p_id == kinds.satisfies_expression)
            && child.start_byte() > p.start_byte());
    // The `typeof` query that an import type opens, which the compiler counts as part of it.
    let query_start = if p_id == kinds.type_query {
        Some(p)
    } else if (p_id == kinds.member_expression
        || p_id == kinds.call_expression
        || p_id == kinds.subscript_expression)
        && child.start_byte() == p.start_byte()
    {
        parent.ctx.query_start
    } else {
        None
    };
    NodeContext {
        ancestor_in_error: parent.ctx.ancestor_in_error || p.is_error(),
        in_type,
        top_level: p_id == kinds.program,
        query_start,
    }
}

/// Compute ancestor context for all candidate nodes in one iterative AST walk.
/// WHY: tree-sitter's `Node::parent()` descends from root on each call, turning repeated
/// ancestor walks (`in_error`, `in_type`, `query_start`) into O(depth^2) on deep call chains.
fn collect_contexts<'t>(root: Node<'t>, scan: &Scan<'t>) -> HashMap<usize, NodeContext<'t>> {
    let mut targets: HashMap<usize, Option<NodeContext<'t>>> = HashMap::new();
    for node in scan
        .imports
        .iter()
        .chain(&scan.exports)
        .chain(&scan.dynamic)
        .chain(&scan.requires)
    {
        targets.insert(node.id(), None);
    }
    let mut remaining = targets.len();
    if remaining == 0 {
        return HashMap::new();
    }
    let kinds = ContextKinds::new(&root.language());
    let mut cursor = root.walk();
    let mut stack: Vec<Frame<'t>> = Vec::new();
    let mut current_ctx = NodeContext::default();
    loop {
        let node = cursor.node();
        let kind_id = node.kind_id();
        if let Some(slot @ None) = kinds
            .is_candidate(kind_id)
            .then(|| targets.get_mut(&node.id()))
            .flatten()
        {
            *slot = Some(current_ctx);
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
        if node.is_named() && cursor.goto_first_child() {
            let parent = Frame {
                node,
                kind_id,
                ctx: current_ctx,
            };
            current_ctx = child_context(&parent, cursor.node(), kinds);
            stack.push(parent);
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return finalize_contexts(targets);
            }
            stack.pop();
        }
        let Some(parent) = stack.last() else {
            break;
        };
        current_ctx = child_context(parent, cursor.node(), kinds);
    }
    finalize_contexts(targets)
}

fn finalize_contexts<'t>(
    targets: HashMap<usize, Option<NodeContext<'t>>>,
) -> HashMap<usize, NodeContext<'t>> {
    targets
        .into_iter()
        .filter_map(|(id, ctx)| ctx.map(|ctx| (id, ctx)))
        .collect()
}

fn dynamic<'t>(node: Node<'t>, source: &Source, ctx: NodeContext<'t>) -> Reference {
    let typed = ctx.in_type;
    Reference {
        form: if typed {
            Form::ImportType
        } else {
            Form::DynamicImport
        },
        specifier: literal(argument(node), source),
        type_only: typed,
        module_level: false,
        mode_override: mode_override(node, source),
        span: source.span(node, typed.then_some(ctx.query_start).flatten()),
    }
}

fn require(node: Node, source: &Source) -> Reference {
    Reference {
        form: Form::Require,
        specifier: literal(argument(node), source),
        type_only: false,
        module_level: false,
        mode_override: false,
        span: source.span(node, None),
    }
}

/// The references of a file that the collector trusts, in the order of their position.
pub(crate) struct Extracted {
    pub trusted: Vec<Reference>,
}

/// The trusted references of a file, in the order of their position.
pub(crate) fn trusted(source: &Source, root: Node, scan: &Scan) -> Extracted {
    if scan.imports.is_empty()
        && scan.exports.is_empty()
        && scan.dynamic.is_empty()
        && scan.requires.is_empty()
    {
        return Extracted {
            trusted: Vec::new(),
        };
    }
    let contexts = collect_contexts(root, scan);
    let ctx_of = |node: Node<'_>| contexts.get(&node.id()).copied().unwrap_or_default();
    let mut candidates: Vec<(Node, NodeContext, Reference)> = Vec::new();
    candidates.extend(scan.imports.iter().map(|n| {
        let ctx = ctx_of(*n);
        (*n, ctx, import(*n, source, ctx.top_level))
    }));
    candidates.extend(scan.exports.iter().map(|n| {
        let ctx = ctx_of(*n);
        (*n, ctx, export(*n, source, ctx.top_level))
    }));
    candidates.extend(scan.dynamic.iter().map(|n| {
        let ctx = ctx_of(*n);
        (*n, ctx, dynamic(*n, source, ctx))
    }));
    candidates.extend(
        scan.requires
            .iter()
            .map(|n| (*n, ctx_of(*n), require(*n, source))),
    );
    let broken = root.has_error();
    let mut kept: Vec<Reference> = candidates
        .into_iter()
        .filter(|(node, ctx, _)| !(broken && (node.has_error() || ctx.ancestor_in_error)))
        .map(|(_, _, reference)| reference)
        .collect();
    kept.sort_by(|left, right| {
        let key = |item: &Reference| (item.span.line, item.span.column, item.form.as_str());
        key(left).cmp(&key(right))
    });
    Extracted { trusted: kept }
}

#[cfg(test)]
#[path = "references_tests.rs"]
mod tests;
