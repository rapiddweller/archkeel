// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written parameter and return type extraction for TypeScript callables and methods.

use tree_sitter::Node;

use crate::source::{Source, Span};
use crate::symbols_types::{ParamDecl, SignatureDecl};
use crate::tree::nodes::named_children;

/// Strip the leading `:` from a TypeScript `type_annotation` / `return_type` node.
pub(crate) fn type_annotation_text(node: Node, source: &Source) -> Option<String> {
    let raw = source.text(node);
    let trimmed = raw.trim().strip_prefix(':').unwrap_or(&raw).trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn type_inner_span(node: Node, source: &Source) -> Span {
    let inner = named_children(node).into_iter().next().unwrap_or(node);
    source.span(inner, None)
}

/// Extract written parameters and written return type from a function, arrow, or method node.
pub(crate) fn extract_signature(node: Node, source: &Source) -> SignatureDecl {
    let params_node = node.child_by_field_name("parameters");
    let params_span = params_node.map(|p| source.span(p, None));
    let (parameters, complete) = match params_node {
        Some(params) => collect_params(params, source),
        None => single_arrow_param(node, source),
    };
    let ret_node = node.child_by_field_name("return_type");
    let returns = ret_node.and_then(|ty| type_annotation_text(ty, source));
    let returns_span = ret_node.map(|ty| type_inner_span(ty, source));
    SignatureDecl {
        site: source.span(node, None),
        params_span,
        parameters,
        returns,
        returns_span,
        complete,
    }
}

fn collect_params(params: Node, source: &Source) -> (Vec<ParamDecl>, bool) {
    let mut out = Vec::new();
    let mut complete = true;
    for param in named_children(params) {
        let parsed = match param.kind() {
            "required_parameter" | "optional_parameter" => read_param(param, source, "positional"),
            "rest_parameter" => read_rest_param(param, source),
            "comment" => continue,
            _ => None,
        };
        if let Some(p) = parsed {
            out.push(p);
        } else {
            complete = false;
        }
    }
    (out, complete)
}

fn single_arrow_param(node: Node, source: &Source) -> (Vec<ParamDecl>, bool) {
    let Some(single) = node.child_by_field_name("parameter") else {
        return (Vec::new(), false);
    };
    let one = ParamDecl {
        name: source.text(single),
        kind: "positional",
        annotation: None,
        annotation_span: None,
        position_span: source.span(single, None),
        default: None,
    };
    (vec![one], true)
}

fn read_param(param: Node, source: &Source, default_kind: &'static str) -> Option<ParamDecl> {
    let pat = param.child_by_field_name("pattern")?;
    let (kind, name) = if pat.kind() == "rest_pattern" {
        let raw = source.text(pat);
        ("varargs", raw.trim_start_matches("...").trim().to_owned())
    } else {
        (default_kind, source.text(pat))
    };
    let ty_node = param.child_by_field_name("type");
    let annotation = ty_node.and_then(|ty| type_annotation_text(ty, source));
    let annotation_span = ty_node.map(|ty| type_inner_span(ty, source));
    // TS `param?: T` is an `optional_parameter` with no `= value`; record `"?"` so downstream
    // signature checks see `default.is_some()` (`omittable: true`) without altering `annotation`.
    let default = param
        .child_by_field_name("value")
        .map(|val| source.text(val).trim().to_owned())
        .or_else(|| (param.kind() == "optional_parameter").then(|| "?".to_owned()));
    Some(ParamDecl {
        name,
        kind,
        annotation,
        annotation_span,
        position_span: source.span(param, None),
        default,
    })
}

fn read_rest_param(param: Node, source: &Source) -> Option<ParamDecl> {
    let ty_node = param.child_by_field_name("type");
    let pat = named_children(param)
        .into_iter()
        .find(|c| Some(c.id()) != ty_node.map(|t| t.id()))?;
    let raw = source.text(pat);
    let name = raw.trim_start_matches("...").trim().to_owned();
    let annotation = ty_node.and_then(|ty| type_annotation_text(ty, source));
    let annotation_span = ty_node.map(|ty| type_inner_span(ty, source));
    Some(ParamDecl {
        name,
        kind: "varargs",
        annotation,
        annotation_span,
        position_span: source.span(param, None),
        default: None,
    })
}
