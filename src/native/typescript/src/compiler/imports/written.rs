// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read written dependency forms from compiler syntax nodes.

use std::collections::HashSet;

use tsrs_ast::{Kind, Node, NodeFlags, SourceFile, is_string_literal_like};
use tsrs_core::P;

use super::loader;
use crate::imports::Form;

pub(super) struct Binding {
    pub symbol: Option<&'static str>,
    pub name: &'static str,
    pub type_only: bool,
}

pub(super) struct Reference {
    pub form: Form,
    pub node: P<Node>,
    pub literal: Option<P<Node>>,
    pub type_only: bool,
    pub inline_types: bool,
    pub bindings: Vec<Binding>,
}

impl Reference {
    pub(super) fn new(
        form: Form,
        node: P<Node>,
        literal: Option<P<Node>>,
        type_only: bool,
    ) -> Self {
        Self {
            form,
            node,
            literal: literal.filter(|&node| is_string_literal_like(node)),
            type_only,
            inline_types: false,
            bindings: Vec::new(),
        }
    }

    pub(super) fn attributes(&self) -> Option<P<Node>> {
        match self.node.kind() {
            Kind::ImportDeclaration => self.node.as_import_declaration().attributes(),
            Kind::ExportDeclaration => self.node.as_export_declaration().attributes(),
            Kind::ImportType => self.node.as_import_type_node().attributes(),
            Kind::JSDocImportTag => self.node.as_jsdoc_import_tag().attributes,
            _ => None,
        }
    }

    fn statement(
        form: Form,
        node: P<Node>,
        literal: P<Node>,
        clause_type_only: bool,
        bindings: Vec<Binding>,
    ) -> Self {
        let inline_types = !bindings.is_empty() && bindings.iter().all(|binding| binding.type_only);
        Self {
            bindings,
            inline_types: !clause_type_only && inline_types,
            ..Self::new(form, node, Some(literal), clause_type_only || inline_types)
        }
    }
}

pub(super) enum Observation {
    Reference(Reference),
    LoaderEscape(P<Node>),
}

pub(super) fn references(source: P<SourceFile>) -> Vec<Observation> {
    let mut result = Vec::new();
    let mut pending = vec![source.as_node()];
    let mut jsdoc_spans = HashSet::new();
    let js = tsrs_ast::is_source_file_js(source);
    let repaired = !source.diagnostics().is_empty() || js && !source.jsdoc_diagnostics().is_empty();
    while let Some(node) = pending.pop() {
        if let Some(reference) = reference(node, js).filter(|_| !repaired || intact(node)) {
            // Reparsed JSDoc nodes can share a span with the original annotation.
            if !js || reference.form != Form::ImportType || jsdoc_spans.insert(node.loc()) {
                result.push(Observation::Reference(reference));
            }
        }
        if let Some(binding) = loader::escape(node).filter(|_| !repaired || intact(node)) {
            result.push(Observation::LoaderEscape(binding));
        }
        let first = pending.len();
        if js {
            push_jsdoc(node, source, &mut pending);
        }
        node.for_each_child(&mut |child| {
            pending.push(child);
            false
        });
        pending[first..].reverse();
    }
    result
}

fn push_jsdoc(node: P<Node>, source: P<SourceFile>, pending: &mut Vec<P<Node>>) {
    let docs = node.jsdoc(Some(source.get()));
    let Some((&last, previous)) = docs.split_last() else {
        return;
    };
    // The checker reads tags from the last owner comment. Explicit @import
    // tags are declarations, including in an earlier comment.
    for tags in previous.iter().filter_map(|doc| doc.as_jsdoc().tags) {
        pending.extend(
            tags.nodes()
                .iter()
                .copied()
                .filter(|tag| tag.kind() == Kind::JSDocImportTag),
        );
    }
    pending.push(last);
}

fn intact(node: P<Node>) -> bool {
    let mut pending = vec![node];
    while let Some(next) = pending.pop() {
        if next.flags().contains(NodeFlags::ThisNodeHasError) {
            return false;
        }
        next.for_each_child(&mut |child| {
            pending.push(child);
            false
        });
    }
    true
}

fn reference(node: P<Node>, js: bool) -> Option<Reference> {
    Some(match node.kind() {
        Kind::ImportDeclaration => import(node),
        Kind::ExportDeclaration => reexport(node)?,
        Kind::ImportEqualsDeclaration => {
            let declaration = node.as_import_equals_declaration();
            let module = declaration.module_reference();
            if module.kind() != Kind::ExternalModuleReference {
                return None;
            }
            Reference::new(
                Form::ImportEquals,
                node,
                module.expression(),
                declaration.is_type_only(),
            )
        }
        Kind::ImportType => {
            let argument = node.as_import_type_node().argument();
            let literal = (argument.kind() == Kind::LiteralType)
                .then(|| argument.as_literal_type_node().literal());
            Reference::new(Form::ImportType, node, literal, true)
        }
        Kind::JSDocImportTag if js => Reference::new(
            Form::ImportType,
            node,
            Some(node.as_jsdoc_import_tag().module_specifier()),
            true,
        ),
        Kind::CallExpression => {
            let call = node.as_call_expression();
            let callee = loader::unwrap(call.expression());
            let form = match callee.kind() {
                Kind::ImportKeyword => Form::DynamicImport,
                Kind::MetaProperty if tsrs_ast::is_source_phase_import_call(node) => {
                    Form::DynamicImport
                }
                _ if loader::root(callee).is_some() => Form::Require,
                _ => return None,
            };
            Reference::new(form, node, call.arguments().nodes().first().copied(), false)
        }
        _ => return None,
    })
}

fn named(node: P<Node>, type_only: bool) -> Binding {
    Binding {
        symbol: node.property_name_or_name().map(|name| name.text()),
        name: node.name().map_or("", |name| name.text()),
        type_only: type_only || node.is_type_only(),
    }
}

fn import(node: P<Node>) -> Reference {
    let import = node.as_import_declaration();
    let mut bindings = Vec::new();
    let clause = import.import_clause();
    let type_only = clause.is_some_and(|node| node.is_type_only());
    if let Some(clause) = clause {
        let clause = clause.as_import_clause();
        if let Some(name) = clause.name() {
            bindings.push(Binding {
                symbol: Some("default"),
                name: name.text(),
                type_only,
            });
        }
        if let Some(nested) = clause.named_bindings() {
            match nested.kind() {
                Kind::NamespaceImport => bindings.push(Binding {
                    symbol: None,
                    name: nested.as_namespace_import().name().text(),
                    type_only,
                }),
                Kind::NamedImports => bindings.extend(
                    nested
                        .elements()
                        .iter()
                        .map(|&element| named(element, type_only)),
                ),
                _ => {}
            }
        }
    }
    Reference::statement(
        Form::Import,
        node,
        import.module_specifier(),
        type_only,
        bindings,
    )
}

fn reexport(node: P<Node>) -> Option<Reference> {
    let export = node.as_export_declaration();
    let literal = export.module_specifier()?;
    let type_only = export.is_type_only();
    let bindings = match export.export_clause() {
        Some(clause) if clause.kind() == Kind::NamedExports => clause
            .elements()
            .iter()
            .map(|&element| named(element, type_only))
            .collect(),
        clause => vec![Binding {
            symbol: None,
            name: clause.map_or("*", |node| node.as_namespace_export().name().text()),
            type_only,
        }],
    };
    Some(Reference::statement(
        Form::Reexport,
        node,
        literal,
        type_only,
        bindings,
    ))
}

#[derive(Default)]
pub(super) struct LoaderBindings {
    named: HashSet<&'static str>,
    namespaces: HashSet<&'static str>,
}

impl LoaderBindings {
    pub(super) fn add(&mut self, specifier: &str, reference: &Reference) {
        if !matches!(specifier, "node:module" | "module") {
            return;
        }
        for binding in reference
            .bindings
            .iter()
            .filter(|binding| !binding.type_only)
        {
            match binding.symbol {
                Some("createRequire") => {
                    self.named.insert(binding.name);
                }
                None | Some("default") => {
                    self.namespaces.insert(binding.name);
                }
                _ => {}
            }
        }
    }

    pub(super) fn used(&self, source: P<SourceFile>) -> bool {
        if self.named.is_empty() && self.namespaces.is_empty() {
            return false;
        }
        let mut pending = vec![source.as_node()];
        while let Some(node) = pending.pop() {
            if node.kind() == Kind::CallExpression
                && self.callee(node.as_call_expression().expression())
            {
                return true;
            }
            node.for_each_child(&mut |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    fn callee(&self, node: P<Node>) -> bool {
        match node.kind() {
            Kind::Identifier => self.named.contains(node.text()),
            Kind::PropertyAccessExpression => {
                let access = node.as_property_access_expression();
                let object = access.expression();
                access.name().text() == "createRequire"
                    && object.kind() == Kind::Identifier
                    && self.namespaces.contains(object.text())
            }
            _ => false,
        }
    }
}
