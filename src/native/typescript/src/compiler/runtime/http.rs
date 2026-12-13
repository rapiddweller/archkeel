// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Measure bounded GET calls through one compiler-proven Node import.

use serde::Serialize;
use tsrs_ast::{Kind, Node, SourceFile, Symbol};
use tsrs_checker::Checker;
use tsrs_core::P;

use crate::compiler::inputs::Result;
use crate::compiler::location::{Place, site};

use super::syntax::of_kind;

#[derive(Serialize)]
pub(super) struct HttpGet {
    caller: &'static str,
    call: Place,
    import: Place,
    url: Option<&'static str>,
}

pub(super) fn collect(checker: &mut Checker, source: P<SourceFile>) -> Result<Vec<HttpGet>> {
    let [statement, functions @ ..] = source.statements().nodes() else {
        return Ok(Vec::new());
    };
    let Some((binding, scheme)) = get_import(*statement) else {
        return Ok(Vec::new());
    };
    let Some(symbol) = binding
        .name()
        .and_then(|name| checker.get_symbol_at_location_exported(name))
        .filter(|symbol| symbol.declarations() == [binding])
    else {
        return Ok(Vec::new());
    };
    let mut observations = Vec::new();
    for &function in functions {
        let Some((caller, call)) = request(checker, function, symbol) else {
            return Ok(Vec::new());
        };
        let url = match call.arguments() {
            [arg] if arg.kind() == Kind::StringLiteral && arg.text().starts_with(scheme) => {
                Some(arg.text())
            }
            _ => None,
        };
        observations.push(HttpGet {
            caller,
            call: site(call)?,
            import: site(*statement)?,
            url,
        });
    }
    Ok(observations)
}

fn get_import(statement: P<Node>) -> Option<(P<Node>, &'static str)> {
    let import = of_kind(Some(statement), Kind::ImportDeclaration)?.as_import_declaration();
    let scheme = match of_kind(Some(import.module_specifier()), Kind::StringLiteral)?.text() {
        "node:http" => "http://",
        "node:https" => "https://",
        _ => return None,
    };
    let clause = import.import_clause()?;
    if clause.is_type_only() || clause.name().is_some() {
        return None;
    }
    let bindings = of_kind(
        clause.as_import_clause().named_bindings(),
        Kind::NamedImports,
    )?;
    let [binding] = bindings.as_named_imports().elements().nodes() else {
        return None;
    };
    if binding.is_type_only() || binding.property_name_or_name()?.text() != "get" {
        return None;
    }
    Some((*binding, scheme))
}

fn request(
    checker: &mut Checker,
    function: P<Node>,
    symbol: P<Symbol>,
) -> Option<(&'static str, P<Node>)> {
    let function = of_kind(Some(function), Kind::FunctionDeclaration)?;
    let name = of_kind(function.name(), Kind::Identifier)?.text();
    if !function.parameters().is_empty() {
        return None;
    }
    let [ret] = function.body()?.statements() else {
        return None;
    };
    let call = of_kind(
        of_kind(Some(*ret), Kind::ReturnStatement)?.expression(),
        Kind::CallExpression,
    )?;
    let callee = of_kind(call.expression(), Kind::Identifier)?;
    (call.question_dot_token().is_none()
        && checker.get_symbol_at_location_exported(callee) == Some(symbol))
    .then_some((name, call))
}
