// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co. Ltd.
// SPDX-License-Identifier: MIT

//! Statically bounded FastAPI GET registration. An unrecognized registration leaves coverage open.

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{HttpGetRoute, Target};
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::{ImportFact, Record, SymbolFact};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};

use crate::module::{EvidenceMap, Module};

pub(super) fn collect(
    modules: &[Module],
    (imports, targets): (&[Record<ImportFact>], &[Target]),
    symbols: &[Record<SymbolFact>],
    written: &HashSet<String>,
    evidence: &mut EvidenceMap,
) -> Vec<HttpGetRoute> {
    let external: HashSet<_> = targets
        .iter()
        .filter_map(|target| match target {
            Target::External { import_id, package } if package.as_str() == "fastapi" => {
                Some(import_id)
            }
            _ => None,
        })
        .collect();
    let imports: HashMap<_, _> = imports
        .iter()
        .filter_map(|record| {
            let ImportFact::Import(data) = record.payload() else {
                return None;
            };
            (external.contains(record.fact_id())
                && data.target_module.as_str() == "fastapi"
                && data.symbol.as_deref() == Some("FastAPI")
                && data.module_level_import
                && data.source_binding_unique == Some(true))
            .then(|| (data.source_module.as_str(), record.evidence_ids.first()))
        })
        .collect();
    let symbols: HashMap<_, _> = symbols
        .iter()
        .filter_map(|symbol| {
            let SymbolFact::Binding(data) = symbol.payload() else {
                return None;
            };
            (data.parent.is_none() && data.source_binding_unique)
                .then_some(((data.module.as_str(), data.name.as_str()), symbol))
        })
        .collect();
    let mut routes = Vec::new();
    for module in modules {
        if written.contains(&module.name) {
            continue;
        }
        let Some(Some(import)) = imports.get(module.name.as_str()) else {
            continue;
        };
        let Some((app, ctor, entries)) = application(&module.tree.body) else {
            continue;
        };
        let constructor = EvidenceId::new(module.evidence(evidence, ctor));
        for (handler, decorator, path) in entries {
            let Some(symbol) = symbols.get(&(module.name.as_str(), handler.name.as_str())) else {
                continue;
            };
            let Some(definition) = symbol.evidence_ids.first() else {
                continue;
            };
            if definition.as_str() != module.evidence_id(handler) {
                continue;
            }
            routes.push(HttpGetRoute {
                app: app.to_owned(),
                route: path.to_owned(),
                handler: symbol.fact_id().clone(),
                decorator: EvidenceId::new(module.evidence(evidence, decorator)),
                definition: definition.clone(),
                registration: [(*import).clone(), constructor.clone()],
            });
        }
    }
    routes
}

type Handler<'a> = (&'a StmtFunctionDef, &'a Expr, &'a str);

fn application(body: &[Stmt]) -> Option<(&str, &Expr, Vec<Handler<'_>>)> {
    let [Stmt::ImportFrom(import), Stmt::Assign(assign), handlers @ ..] = body else {
        return None;
    };
    let [constructor] = import.names.as_slice() else {
        return None;
    };
    let [Expr::Name(app)] = assign.targets.as_slice() else {
        return None;
    };
    let Expr::Call(call) = assign.value.as_ref() else {
        return None;
    };
    if constructor.asname.is_some()
        || constructor.name.as_str() != "FastAPI"
        || app.id.as_str() == "FastAPI"
        || !call.arguments.args.is_empty()
        || !call.arguments.keywords.is_empty()
        || !matches!(&*call.func, Expr::Name(name) if name.id.as_str() == "FastAPI")
    {
        return None;
    }
    let app = app.id.as_str();
    let mut names = HashSet::new();
    let mut entries = Vec::new();
    for node in handlers {
        let Stmt::FunctionDef(function) = node else {
            return None;
        };
        let name = function.name.as_str();
        if name == app || name == "FastAPI" || !names.insert(name) {
            return None;
        }
        let (decorator, path) = route(function, app)?;
        entries.push((function, decorator, path));
    }
    Some((app, &assign.value, entries))
}

fn route<'a>(function: &'a StmtFunctionDef, app: &str) -> Option<(&'a Expr, &'a str)> {
    let [decorator] = function.decorator_list.as_slice() else {
        return None;
    };
    let Expr::Call(call) = &decorator.expression else {
        return None;
    };
    let Expr::Attribute(method) = call.func.as_ref() else {
        return None;
    };
    let [Expr::StringLiteral(path)] = call.arguments.args.as_ref() else {
        return None;
    };
    let path = path.value.to_str();
    // Reject the whole application inventory when it can register a competing pattern route.
    (method.attr.as_str() == "get"
        && matches!(&*method.value, Expr::Name(receiver) if receiver.id.as_str() == app)
        && call.arguments.keywords.is_empty()
        && function.type_params.is_none()
        && function.returns.is_none()
        && function.parameters.is_empty()
        && !any_over_body(
            &function.body,
            |expr| matches!(expr, Expr::Name(name) if name.id.as_str() == app),
        )
        && path.starts_with('/')
        && !path.contains(['{', '}'])
        && !matches!(
            path,
            "/docs" | "/redoc" | "/openapi.json" | "/docs/oauth2-redirect"
        ))
    .then_some((&decorator.expression, path))
}
