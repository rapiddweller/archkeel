// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Keep the written item names and expression used in runtime anchors.

use serde::Serialize;
use tsrs_ast::{Kind, Node, get_source_file_of_node};
use tsrs_core::P;
use tsrs_scanner::get_token_pos_of_node;

use crate::compiler::inputs::Result;
use crate::compiler::location::{Place, site_range, text};

#[derive(Serialize)]
pub(in crate::compiler) struct Operation {
    pub(in crate::compiler) place: Place,
    expression: String,
    items: Vec<(&'static str, String)>,
    pub(in crate::compiler) start: u32,
    pub(in crate::compiler) end: u32,
}

pub(in crate::compiler) fn describe_operation(node: P<Node>) -> Result<Operation> {
    let source = get_source_file_of_node(node).ok_or("runtime operation has no source")?;
    let mut items = Vec::new();
    let mut current = Some(node);
    while let Some(item) = current.filter(|at| *at != source.as_node()) {
        current = item.parent();
        let Some(kind) = item_kind(item) else {
            continue;
        };
        let name = item.name().or_else(|| {
            current
                .filter(|n| n.kind() == Kind::VariableDeclaration)
                .and_then(|n| n.name())
        });
        let name = match name {
            Some(name) => text(name)?,
            None if item.kind() == Kind::Constructor => "constructor".to_owned(),
            None => String::new(),
        };
        items.push((kind, name));
    }
    items.reverse();
    node.pos()
        .source_offset()
        .ok_or("runtime operation has synthetic start")?;
    let start = get_token_pos_of_node(node, source, false);
    let end = node
        .end()
        .source_offset()
        .ok_or("runtime operation has synthetic end")?;
    let place = site_range(source, start, end)?;
    let expression = source
        .text()
        .get(usize::try_from(start)?..usize::try_from(end)?)
        .ok_or("runtime operation has invalid compiler span")?
        .to_owned();
    Ok(Operation {
        place,
        expression,
        items,
        start,
        end,
    })
}

fn item_kind(node: P<Node>) -> Option<&'static str> {
    Some(match node.kind() {
        Kind::ClassDeclaration => "class_declaration",
        Kind::ClassExpression => "class",
        Kind::FunctionDeclaration if node.as_function_declaration().asterisk_token().is_some() => {
            "generator_function_declaration"
        }
        Kind::FunctionDeclaration => "function_declaration",
        Kind::FunctionExpression if node.as_function_expression().asterisk_token().is_some() => {
            "generator_function"
        }
        Kind::FunctionExpression => "function_expression",
        Kind::ArrowFunction => "arrow_function",
        Kind::MethodDeclaration | Kind::GetAccessor | Kind::SetAccessor | Kind::Constructor => {
            "method_definition"
        }
        Kind::ModuleDeclaration => "internal_module",
        _ => return None,
    })
}
