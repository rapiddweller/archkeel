// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! A direct call through the Node HTTP binding in a bounded TypeScript module.

use archkeel_facts::envelope::HttpGet;
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::{Record, SymbolFact};
use tree_sitter::Node;

use crate::import_bindings::ImportBinding;
use crate::source::{Source, Span};
use crate::tree::nodes::named_children;

pub(crate) struct Site {
    pub(crate) builtin: String,
    pub(crate) import: Span,
    pub(crate) call: Span,
    pub(crate) caller: String,
    pub(crate) url: Option<String>,
}

/// A written HTTP request whose enclosing function still needs a compiler identity.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HttpGetObservation {
    pub(crate) module: String,
    pub(crate) caller: String,
    pub(crate) call: EvidenceId,
    pub(crate) import: EvidenceId,
    pub(crate) url: Option<String>,
}

pub(crate) fn sites(top: &[Node<'_>], bindings: &[ImportBinding], source: &Source) -> Vec<Site> {
    let ([import, functions @ ..], [binding]) = (top, bindings) else {
        return Vec::new();
    };
    if import.kind() != "import_statement" || binding.type_only || binding.imported != "get" {
        return Vec::new();
    }
    let Some(specifier) = import
        .child_by_field_name("source")
        .and_then(|node| string(node, source))
    else {
        return Vec::new();
    };
    if !matches!(specifier.as_str(), "node:http" | "node:https") {
        return Vec::new();
    }
    let Some(sites) = functions
        .iter()
        .map(|f| site(*f, binding, &specifier, source))
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    sites
}

fn site(node: Node<'_>, binding: &ImportBinding, builtin: &str, source: &Source) -> Option<Site> {
    let function = if node.kind() == "export_statement" {
        node.child_by_field_name("declaration")?
    } else {
        node
    };
    if function.kind() != "function_declaration" {
        return None;
    }
    let caller = source.text(function.child_by_field_name("name")?);
    let params = function.child_by_field_name("parameters")?;
    let body = function.child_by_field_name("body")?;
    let [ret] = named_children(body)[..] else {
        return None;
    };
    let [call] = named_children(ret)[..] else {
        return None;
    };
    let callee = call.child_by_field_name("function")?;
    if params.named_child_count() != 0
        || caller == binding.local
        || ret.kind() != "return_statement"
        || call.kind() != "call_expression"
        || callee.kind() != "identifier"
        || source.text(callee) != binding.local
    {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    let scheme = if builtin == "node:http" {
        "http://"
    } else {
        "https://"
    };
    let url = match named_children(args).as_slice() {
        [arg] => string(*arg, source).filter(|url| url.starts_with(scheme)),
        _ => None,
    };
    Some(Site {
        builtin: builtin.to_owned(),
        import: binding.span.clone(),
        call: source.span(call, None),
        caller,
        url,
    })
}

fn string(node: Node<'_>, source: &Source) -> Option<String> {
    let [text] = named_children(node)[..] else {
        return None;
    };
    (node.kind() == "string" && text.kind() == "string_fragment").then(|| source.text(text))
}

/// Bind HTTP observations to the compiler definitions, if each binding is unique.
pub(crate) fn bind_http_gets(
    sites: Vec<HttpGetObservation>,
    symbols: &[Record<SymbolFact>],
) -> Vec<HttpGet> {
    let mut ids = std::collections::HashMap::new();
    for row in symbols {
        let SymbolFact::Function(data) = &row.data else {
            continue;
        };
        if data.parent.is_none() && data.source_binding_unique == Some(true) {
            ids.entry((data.module.as_str(), data.name.as_str()))
                .and_modify(|id| *id = None)
                .or_insert(Some(&row.id));
        }
    }
    sites
        .into_iter()
        .filter_map(|site| {
            let source = ids
                .get(&(site.module.as_str(), site.caller.as_str()))?
                .as_ref()?;
            Some(HttpGet {
                source: (**source).clone(),
                call: site.call,
                import: site.import,
                url: site.url,
            })
        })
        .collect()
}
