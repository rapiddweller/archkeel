// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Written call and reference sites (AD-520).

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallData, ReferenceData};
use archkeel_facts::envelope::DirectCall;
use archkeel_facts::{
    ids::{FactId, ModuleName},
    nested::Construction,
    nullable::Nullable,
    vocab::{ReferenceContext, Status, Use},
};
use ruff_python_ast::{Expr, ExprAttribute, ExprCall, ExprName};
use ruff_text_size::Ranged;

#[path = "bindings.rs"]
mod bindings;
#[path = "nested_calls.rs"]
mod nested_calls;
#[path = "open_calls.rs"]
mod open_calls;
#[path = "process_launch.rs"]
mod process_launch;
#[path = "site_record.rs"]
mod site_record;

use super::found::{written_name, CodeBodies, Site, Sites, Source};
use super::reader::Reader;
use super::scope::{self, Stored, Uses};
use crate::module::{EvidenceMap, Module};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
pub(super) use bindings::qualified_name;
pub(crate) use bindings::{Context, Sym};
use site_record::{result_binding, written_site};

/// The sites of the sources of one module.
pub(crate) fn site_records(
    (module, binders): (&Module, &Binders),
    sources: &[Source<'_>],
    mut code: Option<&mut CodeBodies>,
    context: &Context<'_>,
    stable_namespace: bool,
    evidence: &mut EvidenceMap,
) -> Sites {
    let mut reader = Reader {
        module,
        evidence_map: evidence,
        shadowed: Reader::shadowed(binders),
        writes: None,
    };
    let mut sites = Sites::default();
    let stable = stable_namespace && !binders.accesses_namespace;
    let launches = context.process_runs.get(&module.name).filter(|_| stable);
    let mut seen = HashSet::new();
    for source in sources.iter().map(Some).chain([None]) {
        let body = source.map_or(&module.tree.body, |source| &source.node.body);
        let params = source
            .map(|source| scope::parameters(source.node))
            .unwrap_or_default();
        let bound = Bound::of(body);
        let mut hidden = source.map_or_else(HashSet::new, |_| bound.names());
        hidden.extend(params.iter().cloned());
        let reading = Reading {
            context,
            module: &module.name,
            source,
            hidden: &hidden,
        };
        let uses = match (source, code.as_deref_mut()) {
            (Some(source), Some(code)) => code.collect(&mut reader, source),
            _ => Uses::in_body(body),
        };
        let stored = source
            .map(|s| scope::stored(s.node, &reader, &params))
            .unwrap_or_default();
        for (call, dead) in &uses.calls {
            seen.extend(super::found::callee_range(call));
            if let Some(runs) = launches.filter(|_| !dead) {
                sites.launches.extend(process_launch::observe(
                    &mut reader,
                    call,
                    runs,
                    source,
                    &hidden,
                ));
            }
            let direct = source.is_some() && stable && !dead;
            let record = call_record(&mut reader, &reading, (call, *dead), &stored);
            if let (true, Expr::Name(name)) = (direct, call.func.as_ref()) {
                sites
                    .direct
                    .extend(reading.direct_call(name.id.as_str(), &record.id));
            }
            let outside = reading.outside(&call.func).filter(|_| !dead);
            sites
                .outside
                .extend(outside.map(|name| (record.id.clone(), name)));
            sites.record_call(&module.rel, call, record, *dead);
        }
        if source.is_some() {
            for (name, _) in uses.names.iter().filter(|(_, dead)| !dead) {
                sites
                    .references
                    .extend(reference(&mut reader, &reading, name));
            }
        }
        for attr in uses.attributes {
            let record = attribute_reference(&mut reader, &reading, attr);
            sites.record_attribute(&module.rel, &attr.attr, record);
        }
        if let Some(source) = source {
            sites
                .references
                .extend(annotations(&mut reader, &reading, source));
        }
    }
    open_calls::collect(&mut reader, &mut sites, code.as_deref(), seen);
    sites
}

fn attribute_text(reader: &Reader<'_, '_>, attr: &ExprAttribute) -> String {
    let written = reader.module.source_of(attr).map(str::to_owned);
    written.unwrap_or_else(|| format!("<attr>.{}", attr.attr.as_str()))
}

fn attribute_reference(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    attr: &ExprAttribute,
) -> Site<ReferenceData> {
    let expression = attribute_text(reader, attr);
    let mut data = ReferenceData::new(
        expression.clone(),
        reading.scope(),
        (Status::Unresolved, Use::Attribute),
        Vec::new(),
    );
    data.source_definition_id = reading.definition();
    data.reference_context = Some(ReferenceContext::Value);
    written_site(reader, reading.identity(), attr, (expression, data))
}

/// What the sites of one source read.
struct Reading<'a> {
    context: &'a Context<'a>,
    module: &'a str,
    source: Option<&'a Source<'a>>,
    hidden: &'a HashSet<String>,
}

impl Reading<'_> {
    fn direct_call(&self, name: &str, site: &FactId) -> Option<DirectCall> {
        let (target, symbol) = self.lookup(name, self.hidden)?;
        let function = symbol.direct_function.as_ref()?;
        let import = if target == format!("{}.{name}", self.module) {
            None
        } else {
            let import = self.context.imports.get(self.module)?.get(name)?;
            Some(import.direct.clone()?)
        };
        Some((site.clone(), function.clone(), import))
    }

    /// The symbol that `name` means here. In a method a name that starts with `__` and does not
    /// end with it is mangled with the class name, so it is no symbol of the module.
    fn lookup(&self, name: &str, hidden: &HashSet<String>) -> Option<(String, &Sym)> {
        let mangled = name.starts_with("__") && !name.ends_with("__");
        if mangled && self.source.is_some_and(|s| s.is_method) {
            return None;
        }
        self.context.resolve(name, self.module, hidden)
    }

    /// The definition that a written name or a path through a module binding means here.
    fn written(&self, callee: &Expr) -> Option<(String, &Sym)> {
        let name = qualified_name(callee)?;
        let Some((head, _)) = name.split_once('.') else {
            return self.lookup(&name, self.hidden);
        };
        let shown = !self.hidden.contains(head);
        let target = shown.then(|| self.context.alias_operand(&name, self.module).ok())??;
        let symbol = self.context.symbols.get(&target)?;
        Some((target, symbol))
    }

    /// The member outside the project that the written import of a callee names.
    fn outside(&self, callee: &Expr) -> Option<String> {
        let name = qualified_name(callee)?;
        let head = name.split('.').next()?;
        let shown = !self.hidden.contains(head);
        shown
            .then(|| self.context.outside(&name, self.module))
            .flatten()
    }

    fn identity(&self) -> (&str, &str) {
        self.source.map_or((self.module, self.module), |s| {
            (s.id.as_str(), s.qualname.as_str())
        })
    }

    fn definition(&self) -> Nullable<FactId> {
        self.source.map_or(Nullable::Absent, |s| {
            Nullable::Value(FactId::new(s.id.as_str()))
        })
    }

    fn scope(&self) -> (ModuleName, String) {
        (ModuleName::new(self.module), self.identity().1.to_owned())
    }
}

fn call_record(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    (call, dead): (&ExprCall, bool),
    stored: &HashMap<ruff_text_size::TextSize, Stored<'_>>,
) -> Site<CallData> {
    let expression = reader.call_expression(call);
    let written = (!dead)
        .then(|| reading.written(&call.func))
        .flatten()
        .filter(|(_, symbol)| symbol.class || symbol.direct_function.is_some());
    let mut data = CallData::new(
        expression.clone(),
        reading.scope(),
        Status::of_candidates(usize::from(written.is_some()), true),
        written.iter().map(|(target, _)| target.clone()).collect(),
    );
    data.open_name = (!dead).then(|| written_name(call)).flatten();
    data.source_definition_id = reading.definition();
    if dead {
        data.reason = Some(scope::DEAD_CALL.to_owned());
    }
    if let Some((name, _)) = written.filter(|(_, symbol)| symbol.class) {
        data.construction = Nullable::Value(Construction {
            candidates_truncated: false,
            reason: "written class name; the result of the call is not known".to_owned(),
            status: Status::PartiallyResolved,
            targets: vec![name],
        });
        data.result_bindings = stored
            .get(&call.range().start())
            .map(|item| vec![result_binding(reader, reading.identity().0, item)]);
    }
    written_site(reader, reading.identity(), call, (expression, data))
}

/// A read of a name that resolves to a symbol; a name that does not is no site.
fn reference(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    name: &ExprName,
) -> Option<Site<ReferenceData>> {
    let (target, _) = reading
        .context
        .resolve(name.id.as_str(), reading.module, reading.hidden)?;
    Some(site(
        reader,
        reading,
        name,
        (Use::Value, ReferenceContext::Value),
        target,
    ))
}

fn site(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    name: &ExprName,
    (use_, context): (Use, ReferenceContext),
    target: String,
) -> Site<ReferenceData> {
    let expression = name.id.to_string();
    let mut data = ReferenceData::new(
        expression.clone(),
        reading.scope(),
        (Status::Resolved, use_),
        vec![target],
    );
    data.source_definition_id = reading.definition();
    data.reference_context = Some(context);
    data.reason = Some("plain name with a stable direct binding".to_owned());
    written_site(reader, reading.identity(), name, (expression, data))
}

/// The names of the annotations of a def: read in the scope that holds the def, which is the
/// class body for a method and the module for a function.
fn annotations(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    source: &Source<'_>,
) -> Vec<Site<ReferenceData>> {
    let node = source.node;
    let params = &node.parameters;
    let all = params
        .posonlyargs
        .iter()
        .chain(&params.args)
        .chain(&params.kwonlyargs)
        .map(|item| &item.parameter)
        .chain(params.vararg.as_deref())
        .chain(params.kwarg.as_deref());
    let written = all
        .filter_map(|parameter| parameter.annotation.as_deref())
        .chain(node.returns.as_deref());
    let mut found = Vec::new();
    for expression in written {
        let Expr::Name(name) = expression else {
            continue;
        };
        let Some((target, _)) = reading.lookup(name.id.as_str(), &source.annotation_hidden) else {
            continue;
        };
        let context = (Use::Type, ReferenceContext::Annotation);
        found.push(site(reader, reading, name, context, target));
    }
    found
}
