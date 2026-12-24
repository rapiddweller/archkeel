// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Resolve names and track reassignment before classifying a runtime receiver.

use std::collections::HashSet;

use tsrs_ast::{
    Kind, Node, NodeFlags, OuterExpressionKinds, SourceFile, Symbol, get_source_file_of_node,
    is_declaration, skip_outer_expressions,
};
use tsrs_checker::Checker;
use tsrs_core::P;

use super::syntax::{identifier, member, of_kind, receiver, unwrap};

pub(super) enum Eval {
    Direct,
    Indirect,
}

pub(super) struct Bindings<'a> {
    checker: &'a mut Checker,
    source: P<SourceFile>,
    assigned: HashSet<P<Symbol>>,
}

impl<'a> Bindings<'a> {
    pub(super) fn new(checker: &'a mut Checker, source: P<SourceFile>) -> Self {
        Self {
            checker,
            source,
            assigned: HashSet::new(),
        }
    }

    pub(super) fn checker(&mut self) -> &mut Checker {
        self.checker
    }

    pub(super) fn symbol(&mut self, node: P<Node>) -> Option<P<Symbol>> {
        self.checker.get_symbol_at_location_exported(node)
    }

    pub(super) fn local(&mut self, node: P<Node>) -> bool {
        node.kind() == Kind::Identifier
            && self.symbol(node).is_some_and(|symbol| {
                declarations(symbol)
                    .any(|declaration| get_source_file_of_node(declaration) == Some(self.source))
            })
    }

    pub(super) fn free(&mut self, node: P<Node>) -> bool {
        node.kind() == Kind::Identifier && !self.local(node)
    }

    pub(super) fn eval(&mut self, call: P<Node>) -> Option<Eval> {
        let callee = unwrap(of_kind(Some(call), Kind::CallExpression)?.expression()?);
        let reference = skip_outer_expressions(
            callee,
            OuterExpressionKinds::Parentheses
                | OuterExpressionKinds::Assertions
                | OuterExpressionKinds::Comma,
        );
        if identifier(reference) != Some("eval") || self.local(reference) {
            return None;
        }
        Some(
            if callee == reference && call.question_dot_token().is_none() {
                Eval::Direct
            } else {
                Eval::Indirect
            },
        )
    }

    pub(super) fn window_chain(&mut self, mut node: P<Node>) -> bool {
        while let Some(next) = receiver(node).filter(|_| is_window_name(member(node))) {
            node = next;
        }
        is_window_name(identifier(node)) && self.free(node)
    }

    pub(super) fn creates_loader(&mut self, callee: P<Node>, object: Option<P<Node>>) -> bool {
        let namespace = object.filter(|_| member(callee) == Some("createRequire"));
        let binding = namespace.unwrap_or(callee);
        binding.kind() == Kind::Identifier
            && self.symbol(binding).is_some_and(|symbol| {
                declarations(symbol).any(|decl| {
                    matches!(
                        imported_from(decl, namespace.is_some(), "createRequire"),
                        Some("node:module" | "module")
                    )
                })
            })
    }

    pub(super) fn known_export_value(&mut self, node: P<Node>) -> bool {
        node.kind() == Kind::Identifier
            && self.symbol(node).is_some_and(|symbol| {
                declarations(symbol).any(|decl| {
                    get_source_file_of_node(decl) == Some(self.source)
                        && !matches!(
                            decl.kind(),
                            Kind::ImportSpecifier
                                | Kind::ImportClause
                                | Kind::NamespaceImport
                                | Kind::ImportEqualsDeclaration
                                | Kind::JSImportDeclaration
                        )
                })
            })
    }

    fn unique(&mut self, node: P<Node>) -> Option<P<Node>> {
        let binding = self
            .symbol(node)
            .filter(|symbol| !self.assigned.contains(symbol))?;
        let mut declarations = declarations(binding);
        let decl = declarations.next()?;
        (declarations.next().is_none() && get_source_file_of_node(decl) == Some(self.source))
            .then_some(decl)
    }

    pub(super) fn fresh(&mut self, node: P<Node>) -> bool {
        self.unique(node).is_some_and(|decl| {
            matches!(
                decl.kind(),
                Kind::FunctionDeclaration | Kind::ClassDeclaration
            ) || variable_value(decl).is_some_and(is_fresh)
        })
    }

    pub(super) fn react_ref(&mut self, root: P<Node>) -> bool {
        let Some(decl) = self
            .unique(root)
            .filter(|n| n.kind() == Kind::VariableDeclaration)
        else {
            return false;
        };
        let constant = decl
            .parent()
            .is_some_and(|list| list.flags().contains(NodeFlags::Const));
        let callee = of_kind(variable_value(decl), Kind::CallExpression)
            .filter(|n| n.question_dot_token().is_none())
            .and_then(|n| n.expression())
            .map(unwrap);
        let Some(callee) = callee.filter(|_| constant) else {
            return false;
        };
        let namespace =
            callee.kind() == Kind::PropertyAccessExpression && member(callee) == Some("useRef");
        let binding = if namespace {
            callee.expression()
        } else {
            Some(callee)
        };
        binding
            .and_then(|n| self.unique(n))
            .and_then(|decl| imported_from(decl, namespace, "useRef"))
            == Some("react")
    }

    pub(super) fn is_function_value(&mut self, node: P<Node>) -> bool {
        is_inline_function(node)
            || node.kind() == Kind::Identifier
                && self.unique(node).is_some_and(|decl| {
                    (decl.kind() == Kind::FunctionDeclaration && decl.body().is_some())
                        || variable_value(decl).is_some_and(is_inline_function)
                })
    }

    pub(super) fn mark_assigned(&mut self, target: P<Node>) {
        let mut pending = vec![target];
        while let Some(next) = pending.pop() {
            let node = unwrap(next);
            let symbol = match node.kind() {
                Kind::Identifier => self.symbol(node),
                Kind::ShorthandPropertyAssignment => self
                    .checker
                    .get_shorthand_assignment_value_symbol(Some(node)),
                _ => None,
            };
            self.assigned.extend(symbol);
            extend_targets(&mut pending, node);
        }
    }
}

fn declarations(symbol: P<Symbol>) -> impl Iterator<Item = P<Node>> {
    // The checker represents implicit globals and CommonJS bindings without written declarations.
    symbol.declarations().iter().copied().filter(|&node| {
        is_declaration(node)
            && !matches!(
                node.kind(),
                Kind::SourceFile
                    | Kind::BinaryExpression
                    | Kind::CallExpression
                    | Kind::PropertyAccessExpression
                    | Kind::ElementAccessExpression
            )
    })
}

fn imported_from(decl: P<Node>, namespace: bool, named: &str) -> Option<&'static str> {
    let clause = match decl.kind() {
        Kind::NamespaceImport if namespace => decl.parent(),
        Kind::ImportClause if namespace => Some(decl),
        Kind::ImportSpecifier
            if !namespace
                && !decl.is_type_only()
                && decl
                    .property_name_or_name()
                    .is_some_and(|name| name.text() == named) =>
        {
            decl.parent().and_then(|n| n.parent())
        }
        _ => None,
    };
    let statement = of_kind(clause, Kind::ImportClause)
        .filter(|n| !n.is_type_only())?
        .parent();
    let literal = of_kind(statement, Kind::ImportDeclaration)?
        .as_import_declaration()
        .module_specifier();
    of_kind(Some(literal), Kind::StringLiteral).map(|name| name.text())
}

fn extend_targets(pending: &mut Vec<P<Node>>, node: P<Node>) {
    match node.kind() {
        Kind::ObjectLiteralExpression => pending.extend(
            node.as_object_literal_expression()
                .properties()
                .nodes()
                .iter()
                .copied()
                .filter(|value| {
                    matches!(
                        value.kind(),
                        Kind::ShorthandPropertyAssignment
                            | Kind::PropertyAssignment
                            | Kind::SpreadAssignment
                    )
                }),
        ),
        Kind::ArrayLiteralExpression => {
            pending.extend(node.as_array_literal_expression().elements().nodes())
        }
        Kind::PropertyAssignment => pending.extend(node.initializer()),
        Kind::SpreadAssignment | Kind::SpreadElement => pending.extend(node.expression()),
        Kind::BinaryExpression
            if node.as_binary_expression().operator_token.kind() == Kind::EqualsToken =>
        {
            pending.push(node.as_binary_expression().left);
        }
        _ => {}
    }
}

fn variable_value(node: P<Node>) -> Option<P<Node>> {
    of_kind(Some(node), Kind::VariableDeclaration)?
        .initializer()
        .map(unwrap)
}

pub(super) fn is_inline_function(node: P<Node>) -> bool {
    tsrs_ast::is_function_expression_or_arrow_function(node)
}

pub(super) fn is_fresh(node: P<Node>) -> bool {
    is_inline_function(node)
        || matches!(
            node.kind(),
            Kind::ObjectLiteralExpression | Kind::ArrayLiteralExpression | Kind::ClassExpression
        )
}

fn is_window_name(name: Option<&str>) -> bool {
    matches!(
        name,
        Some("window" | "globalThis" | "self" | "frames" | "top" | "parent" | "opener" | "global")
    )
}
