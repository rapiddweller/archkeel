// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written call sites in nested Python bodies. Pyrefly supplies the navigation targets.

use archkeel_facts::data::{CallData, CallableData};
use archkeel_facts::ids::{FactId, ModuleName};
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, SymbolFact};
use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::{Parameters, Stmt, StmtClassDef, StmtFunctionDef};

use super::super::found::{written_name, CodeBodies, Source};
use super::super::reader::{header, Reader};
use super::super::scope::{Nested, Uses, DEAD_CALL};
use super::member_scope::record;
use crate::module::definition::Def;

impl CodeBodies {
    pub(in crate::survey::declared) fn compound_functions(
        &mut self,
        reader: &mut Reader<'_, '_>,
        owner: Option<(&str, &str)>,
        statement: &Stmt,
    ) {
        if !matches!(
            statement,
            Stmt::If(_)
                | Stmt::For(_)
                | Stmt::While(_)
                | Stmt::With(_)
                | Stmt::Try(_)
                | Stmt::Match(_)
        ) {
            return;
        }
        let mut scope = Uses::for_code(false);
        scope.visit_stmt(statement);
        for (child, _) in scope.nested.into_iter().flatten() {
            if let Nested::Function(node) = child {
                self.written_function(reader, node, owner);
            }
        }
    }

    pub(in crate::survey::declared) fn method_headers(
        &mut self,
        reader: &mut Reader<'_, '_>,
        owner: (&str, &str),
        class: &StmtClassDef,
    ) {
        let mut class_scope = Uses::for_code(false);
        class_scope.visit_body(&class.body);
        for (child, dead) in class_scope.nested.into_iter().flatten() {
            if let Nested::Function(method) = child {
                let mut header = Uses::for_code(dead);
                function_header(&mut header, method);
                self.calls(reader, owner, header);
            }
        }
    }

    pub(in crate::survey::declared) fn written_function(
        &mut self,
        reader: &mut Reader<'_, '_>,
        node: &StmtFunctionDef,
        owner: Option<(&str, &str)>,
    ) {
        let mut body = Uses::for_code(false);
        body.visit_body(&node.body);
        self.body(reader, owner, Def::Function(node), node.name.as_str(), body);
    }

    pub(super) fn collect<'a>(
        &mut self,
        reader: &mut Reader<'_, '_>,
        source: &Source<'a>,
    ) -> Uses<'a> {
        let mut outer = Uses::for_code(false);
        outer.visit_body(&source.node.body);
        self.children(reader, (&source.qualname, &source.id), &mut outer);
        outer
    }

    fn children(&mut self, reader: &mut Reader<'_, '_>, parent: (&str, &str), uses: &mut Uses<'_>) {
        let Some(children) = uses.nested.take() else {
            return;
        };
        for (child, dead) in children {
            let mut outer = Uses::for_code(dead);
            let mut body = Uses::for_code(dead);
            let (def, name) = split_scopes(reader, child, &mut outer, &mut body);
            // Python evaluates decorators and defaults before it enters the new body.
            self.calls(reader, parent, outer);
            self.body(reader, Some(parent), def, &name, body);
        }
    }

    fn body(
        &mut self,
        reader: &mut Reader<'_, '_>,
        owner: Option<(&str, &str)>,
        def: Def<'_>,
        name: &str,
        body: Uses<'_>,
    ) {
        let holder = owner.map_or(reader.module.name.as_str(), |(name, _)| name);
        let declaration = header(reader.module, (name, holder), None);
        let mut data = CallableData::declared(declaration, None);
        data.lexical_parent_id = owner.map(|(_, id)| FactId::new(id));
        // A written body does not prove a unique binding in its enclosing scope.
        data.source_binding_unique = None;
        let qualname = data.qualified_name.clone();
        let symbol = reader.record(def, (holder, name), SymbolFact::Function(data));
        self.calls(reader, (&qualname, symbol.fact_id().as_str()), body);
        self.symbols.push(symbol);
    }

    fn calls(
        &mut self,
        reader: &mut Reader<'_, '_>,
        (scope, id): (&str, &str),
        mut uses: Uses<'_>,
    ) {
        self.children(reader, (scope, id), &mut uses);
        for (call, dead) in uses.calls {
            let expression = reader.call_expression(call);
            let source = (ModuleName::new(&reader.module.name), scope.to_owned());
            let mut data =
                CallData::new(expression.clone(), source, Status::Unresolved, Vec::new());
            data.open_name = (!dead).then(|| written_name(call)).flatten();
            data.source_definition_id = Nullable::Value(FactId::new(id));
            data.reason = Some(
                if dead {
                    DEAD_CALL
                } else {
                    "nested or decorated scope needs a navigation binding"
                }
                .to_owned(),
            );
            let row = record(
                reader,
                (id, scope),
                call,
                (expression, CallFact::Calls(data)),
            );
            self.sites.record_call(&reader.module.rel, call, row, dead);
        }
    }
}

fn split_scopes<'a>(
    reader: &Reader<'_, '_>,
    child: Nested<'a>,
    outer: &mut Uses<'a>,
    body: &mut Uses<'a>,
) -> (Def<'a>, String) {
    match child {
        Nested::Function(node) => {
            function_header(outer, node);
            body.visit_body(&node.body);
            (Def::Function(node), node.name.to_string())
        }
        Nested::Lambda(node) => {
            if let Some(parameters) = node.parameters.as_deref() {
                defaults(outer, parameters);
            }
            body.visit_expr(&node.body);
            let location = reader.module.location(node);
            (
                Def::Lambda(node),
                format!("<lambda@{}:{}>", location.line, location.column),
            )
        }
    }
}

fn function_header<'a>(uses: &mut Uses<'a>, node: &'a StmtFunctionDef) {
    for decorator in &node.decorator_list {
        uses.visit_expr(&decorator.expression);
    }
    defaults(uses, &node.parameters);
}

fn defaults<'a>(uses: &mut Uses<'a>, parameters: &'a Parameters) {
    for parameter in parameters.iter_non_variadic_params() {
        if let Some(expr) = parameter.default.as_deref() {
            uses.visit_expr(expr);
        }
    }
}
