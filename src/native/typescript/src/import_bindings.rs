// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The local names that one import statement binds (`_import_bindings`).

use tree_sitter::Node;

use crate::kinds::{F, K};
use crate::source::Span;
use crate::tree::cx::Cx;
use crate::tree::nodes::children;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImportBinding {
    pub span: Span,
    pub imported: String,
    pub local: String,
    pub namespace: bool,
    pub type_only: bool,
    pub source_unique: bool,
    pub declared_test_runner: bool,
    pub aliased: bool,
}

fn binding(span: &Span, imported: String, local: String, type_only: bool) -> ImportBinding {
    ImportBinding {
        span: span.clone(),
        imported,
        local,
        namespace: false,
        type_only,
        source_unique: false,
        declared_test_runner: false,
        aliased: false,
    }
}

/// The names that one `export ... from` statement publishes, as bindings: `imported` is the name
/// in the source module (`*` for a whole module), `local` is the exported name.
pub(crate) fn of_export(cx: &Cx, statement: Node) -> Vec<ImportBinding> {
    let parts = children(statement);
    let span = cx.span(statement);
    let statement_type = parts.iter().any(|part| cx.k(*part) == K::Type);
    let mut result = Vec::new();
    if let Some(clause) = parts.iter().find(|part| cx.k(**part) == K::ExportClause) {
        for item in children(*clause) {
            if cx.k(item) != K::ExportSpecifier {
                continue;
            }
            let imported = cx.field(item, F::Name);
            let exported = cx.field(item, F::Alias).or(imported);
            if let (Some(imported), Some(exported)) = (imported, exported) {
                let type_only = statement_type || cx.has_child(item, K::Type);
                let mut found = binding(&span, cx.text(imported), cx.text(exported), type_only);
                found.aliased = cx.field(item, F::Alias).is_some();
                result.push(found);
            }
        }
    } else if let Some(named) = parts.iter().find(|part| cx.k(**part) == K::NamespaceExport) {
        let exported = named
            .named_child(0)
            .map_or_else(String::new, |name| cx.text(name));
        let mut item = binding(&span, "*".to_owned(), exported, statement_type);
        item.namespace = true;
        result.push(item);
    } else {
        let mut item = binding(&span, "*".to_owned(), "*".to_owned(), statement_type);
        item.namespace = true;
        result.push(item);
    }
    result
}

/// The bindings of one `import_statement`, in the order of the default, named and namespace names.
pub(crate) fn of_statement(cx: &Cx, statement: Node) -> Vec<ImportBinding> {
    let parts = children(statement);
    let Some(clause) = parts.iter().find(|part| cx.k(**part) == K::ImportClause) else {
        return Vec::new();
    };
    let span = cx.span(statement);
    let statement_type = parts.iter().any(|part| cx.k(*part) == K::Type);
    let inner = children(*clause);
    let mut result = Vec::new();
    if let Some(default) = inner.iter().find(|part| cx.k(**part) == K::Identifier) {
        result.push(binding(
            &span,
            "default".to_owned(),
            cx.text(*default),
            statement_type,
        ));
    }
    if let Some(named) = inner.iter().find(|part| cx.k(**part) == K::NamedImports) {
        for item in children(*named) {
            if cx.k(item) != K::ImportSpecifier {
                continue;
            }
            let imported = cx.field(item, F::Name);
            let local = cx.field(item, F::Alias).or(imported);
            if let (Some(imported), Some(local)) = (imported, local) {
                let type_only = statement_type || cx.has_child(item, K::Type);
                let mut found = binding(&span, cx.text(imported), cx.text(local), type_only);
                found.aliased = cx.field(item, F::Alias).is_some();
                result.push(found);
            }
        }
    }
    if let Some(namespace) = inner.iter().find(|part| cx.k(**part) == K::NamespaceImport) {
        if let Some(local) = namespace.named_child(0) {
            let mut item = binding(&span, "*".to_owned(), cx.text(local), statement_type);
            item.namespace = true;
            result.push(item);
        }
    }
    result
}
