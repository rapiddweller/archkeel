// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Check the shape and definition references of Rust signature types.

use std::collections::HashMap;

use archkeel_facts::ids::FactId;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::type_shape::{Binding, TypeShape};
use archkeel_facts::{FactData, Record, SymbolFact};

pub(super) type Symbols<'a> = HashMap<&'a FactId, &'a Record<SymbolFact>>;

pub(super) fn check(symbol: &SymbolFact, symbols: &Symbols<'_>) -> bool {
    let matches = |shape: &Option<TypeShape>, text: Option<&str>| {
        shape
            .as_ref()
            .is_none_or(|shape| text == Some(shape.text()) && shape_links(shape, symbols))
    };
    let call = match symbol {
        SymbolFact::Constant(value) | SymbolFact::StaticConstant(value) => {
            let text = match &value.annotation {
                Nullable::Value(text) => Some(text.as_str()),
                _ => None,
            };
            return matches(&value.annotation_shape, text);
        }
        SymbolFact::Function(call) | SymbolFact::Method(call) => call,
        _ => return true,
    };
    call.parameters
        .iter()
        .all(|parameter| matches(&parameter.shape, parameter.annotation.as_deref()))
        && (matches(&call.returns_shape, call.returns.as_deref())
            || call.returns.is_none()
                && call.signature_complete == Some(true)
                && matches!(&call.returns_shape, Some(TypeShape::Primitive { text, name }) if text == "()" && name == "unit"))
        && match (call.returns_error_index, &call.returns_shape) {
            (None, _) => true,
            (Some(1), Some(TypeShape::Applied { args, .. })) => args.len() == 2,
            _ => false,
        }
}

fn shape_links(shape: &TypeShape, symbols: &Symbols<'_>) -> bool {
    match shape {
        TypeShape::Named {
            binding:
                Binding::Defined {
                    target,
                    definition_id,
                },
            ..
        } => definition_id
            .as_ref()
            .and_then(|id| symbols.get(id))
            .is_some_and(|row| {
                matches!(
                    row.payload(),
                    SymbolFact::Class(_) | SymbolFact::TypeAlias(_)
                ) && row.payload().fields().qualified_name == Some(target.as_str())
                    && !row.evidence_ids.is_empty()
            }),
        TypeShape::Named { .. } | TypeShape::Primitive { .. } => true,
        TypeShape::Annotated { inner, .. } => shape_links(inner, symbols),
        TypeShape::Collection { args, .. } => args.iter().all(|arg| shape_links(arg, symbols)),
        TypeShape::Applied { head, args, .. } => {
            matches!(head.as_ref(), TypeShape::Named { .. })
                && shape_links(head, symbols)
                && args.iter().all(|arg| shape_links(arg, symbols))
        }
        _ => false,
    }
}
