// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Read Python signatures one position at a time (AD-550).

use archkeel_facts::data::{CallableData, Declared};
use archkeel_facts::nested::Parameter;
use archkeel_facts::nullable::Nullable;
use archkeel_facts::vocab::MethodKind;
use archkeel_facts::SymbolFact;
use ruff_python_ast::{Expr, StmtFunctionDef};

use super::reader::Reader;
use super::shape_names::Hidden;
use super::shapes::Shaper;

impl Reader<'_, '_> {
    pub(super) fn callable(
        &self,
        shaper: &Shaper<'_>,
        node: &StmtFunctionDef,
        header: Declared,
        method: Option<MethodKind>,
        is_test: bool,
        hidden: &Hidden<'_>,
    ) -> SymbolFact {
        let params = &node.parameters;
        let mut complete = true;
        let mut parameters = Vec::with_capacity(params.len());
        let mut add = |param: &ruff_python_ast::Parameter,
                       kind: &str,
                       prefix: &str,
                       default: Option<&Expr>| {
            let annotation = self.written_text(param.annotation.as_deref());
            let default = self.written_text(default);
            complete &= annotation.is_ok() && default.is_ok();
            parameters.push(Parameter {
                name: format!("{prefix}{}", param.name.as_str()),
                annotation: annotation.ok().flatten(),
                annotation_evidence_id: None,
                position_evidence_id: None,
                kind: kind.to_owned(),
                default_known: default.is_ok(),
                default: default.ok().flatten(),
                shape: Some(shaper.position(param.annotation.as_deref(), hidden)),
            });
        };
        for item in &params.posonlyargs {
            add(
                &item.parameter,
                "positional_only",
                "",
                item.default.as_deref(),
            );
        }
        for item in &params.args {
            add(&item.parameter, "positional", "", item.default.as_deref());
        }
        if let Some(arg) = &params.vararg {
            add(arg, "varargs", "*", None);
        }
        for item in &params.kwonlyargs {
            add(&item.parameter, "keyword_only", "", item.default.as_deref());
        }
        if let Some(arg) = &params.kwarg {
            add(arg, "kwargs", "**", None);
        }
        let mut data = CallableData::declared(header, method);
        if matches!(
            method,
            Some(MethodKind::Instance | MethodKind::Class | MethodKind::Constructor)
        ) {
            if let Some(first) = params.posonlyargs.first().or_else(|| params.args.first()) {
                data.receiver_parameter = Nullable::Value(first.parameter.name.to_string());
            }
        }
        let returns = self.written_text(node.returns.as_deref());
        data.returns_shape = Some(shaper.position(node.returns.as_deref(), hidden));
        data.signature_complete = Some(complete && returns.is_ok());
        data.parameters = parameters;
        data.returns = returns.ok().flatten();
        data.is_async = node.is_async.then_some(true);
        data.is_test = is_test.then_some(true);
        if let Some(decorator) = node.decorator_list.first() {
            if let Expr::Name(name) = &decorator.expression {
                data.decorators = vec![name.id.to_string()];
            }
        }
        match method {
            Some(_) => SymbolFact::Method(data),
            None => SymbolFact::Function(data),
        }
    }
}
