// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The written callers of one name, from the syntax of one file. No program is checked and
//! nothing is resolved.

use std::sync::Arc;

use tsrs_ast::{Kind, Node, SourceFile, SourceFileParseOptions};
use tsrs_compiler::new_compiler_host;
use tsrs_core::P;
use tsrs_scanner::{get_ecma_line_of_position, get_token_pos_of_node};
use tsrs_vfs::vfstest;

use super::inputs::ROOT;

/// Line and function of each call, and true when the parser recovered from a syntax error, so
/// calls can be missing.
pub(crate) type Callers = (Vec<(i64, String)>, bool);

pub(crate) fn written(path: &str, text: &str, name: &str) -> Result<Callers, String> {
    let source = parse(path, text)?;
    let mut renamed = Vec::new();
    visit(source, |node, _| {
        // `import { name as other }`. An export specifier binds no local name.
        if node.kind() == Kind::ImportSpecifier
            && node.property_name().and_then(written_name) == Some(name)
        {
            renamed.extend(node.name().and_then(written_name));
        }
    });
    let mut calls = Vec::new();
    let mut failed = None;
    visit(source, |node, owner| {
        let callee = match node.kind() {
            Kind::CallExpression | Kind::NewExpression => node.expression(),
            Kind::TaggedTemplateExpression => Some(node.as_tagged_template_expression().tag),
            _ => None,
        };
        let Some((written, named, bare)) = callee.and_then(callee_name) else {
            return;
        };
        // An imported name is never a property, so `list.other()` is not the renamed function.
        if named != name && !(bare && renamed.contains(&named)) {
            return;
        }
        // A chain starts its call lines earlier than the name.
        let start = get_token_pos_of_node(written, source, false);
        match i64::try_from(get_ecma_line_of_position(&*source, start)) {
            Ok(line) => calls.push((line + 1, owner.to_owned())),
            Err(why) => failed = Some(why.to_string()),
        }
    });
    match failed {
        Some(why) => Err(why),
        None => Ok((calls, !source.diagnostics().is_empty())),
    }
}

fn parse(path: &str, text: &str) -> Result<P<SourceFile>, String> {
    // The script kind comes from the suffix, so only the file name reaches the compiler.
    let file = path.rsplit('/').next().unwrap_or(path);
    let name = format!("{ROOT}/{file}");
    let fs = vfstest::from_map([(name.as_str(), text.as_bytes().to_vec())], true);
    new_compiler_host(ROOT, Arc::new(fs), "", None, None, None)
        .get_source_file(SourceFileParseOptions {
            file_name: name,
            ..Default::default()
        })
        .ok_or_else(|| "the TypeScript parser returned no tree".to_owned())
}

/// The last written name of a callee, `name`, `a.name`, `a?.name`, `(name)` or `name!`: its node,
/// its text, and true when it has no receiver.
fn callee_name<'a>(mut callee: P<Node>) -> Option<(P<Node>, &'a str, bool)> {
    while matches!(
        callee.kind(),
        Kind::ParenthesizedExpression | Kind::NonNullExpression
    ) {
        callee = callee.expression()?;
    }
    if callee.kind() == Kind::PropertyAccessExpression {
        let name = callee.name()?;
        return Some((name, written_name(name)?, false));
    }
    Some((callee, written_name(callee)?, true))
}

/// `Node::text` panics on a node without a text, such as a computed name or a binding pattern.
fn written_name<'a>(node: P<Node>) -> Option<&'a str> {
    matches!(node.kind(), Kind::Identifier | Kind::StringLiteral).then(|| node.text())
}

/// Each node in source order with the name of its function. The walk keeps its own stack.
fn visit(source: P<SourceFile>, mut found: impl FnMut(P<Node>, &str)) {
    let mut open = vec![(source.as_node(), Arc::<str>::from("<module>"))];
    while let Some((node, mut owner)) = open.pop() {
        found(node, &owner);
        if let Some(name) = function_name(node) {
            owner = Arc::from(name);
        }
        let first = open.len();
        node.for_each_child(&mut |child| {
            open.push((child, owner.clone()));
            false
        });
        if let Some(children) = open.get_mut(first..) {
            children.reverse();
        }
    }
}

/// The name that a function declares, or the name that a function value is bound to.
fn function_name<'a>(node: P<Node>) -> Option<&'a str> {
    match node.kind() {
        Kind::FunctionDeclaration
        | Kind::MethodDeclaration
        | Kind::GetAccessor
        | Kind::SetAccessor => node.name().and_then(written_name),
        Kind::Constructor => Some("constructor"),
        Kind::ArrowFunction | Kind::FunctionExpression => {
            let bound = node.parent().filter(|parent| {
                matches!(
                    parent.kind(),
                    Kind::VariableDeclaration
                        | Kind::PropertyDeclaration
                        | Kind::PropertyAssignment
                )
            });
            bound
                .and_then(|parent| parent.name())
                .and_then(written_name)
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/compiler/callers_tests.rs"]
mod tests;
