// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The call and reference sites of the functions that have a record (AD-520).
//!
//! A name resolves to a symbol only when no scope between the use and the module hides it
//! (`scope.rs`) and the module binds it once with a record (AD-518), or one plain import that is
//! the sole binder of its name brings it from a module that has the record. Any other call is an
//! unresolved site with no target: a receiver whose type is not proven (`self.m()`), an alias,
//! a call of a call, a decorated or conditional target.

use std::collections::{HashMap, HashSet};

use archkeel_facts::data::{CallData, ReferenceData};
use archkeel_facts::envelope::DirectCall;
use archkeel_facts::{
    ids::{FactId, ModuleName},
    nested::Construction,
    nullable::Nullable,
    vocab::{Area, ReferenceContext, Status, Use},
    CallFact, Record, ReferenceFact,
};
use ruff_python_ast::{Expr, ExprAttribute, ExprCall, ExprName};
use ruff_text_size::Ranged;

#[path = "member_index.rs"]
mod member_index;
#[path = "member_scope.rs"]
mod member_scope;
#[path = "member_sites.rs"]
mod member_sites;

use super::found::{Found, Source};
use super::reader::Reader;
use super::scope::{self, Stored, Uses};
use crate::module::{EvidenceMap, Module};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
pub(crate) use member_index::Sym;
use member_index::{is_unshadowed_non_local_call, result_binding};
pub(crate) use member_scope::Context;
use member_scope::{record, AttributeUses, LocalBindings};
use member_sites::{MemberResolver, ResolvedAttr};

pub(crate) struct Sites {
    pub calls: Vec<Record<CallFact>>,
    pub references: Vec<Record<ReferenceFact>>,
    pub dead: HashSet<String>,
    pub direct: Vec<DirectCall>,
}

/// The sites of the sources of one module.
pub(crate) fn site_records(
    (module, binders): (&Module, &Binders),
    found: &Found<'_>,
    context: &Context,
    stable_namespace: bool,
    evidence: &mut EvidenceMap,
) -> Sites {
    let mut reader = Reader {
        module,
        evidence_map: evidence,
        shadowed: Reader::shadowed(binders),
        writes: None,
    };
    let (mut calls, mut references, mut dead_sites) = (Vec::new(), Vec::new(), HashSet::new());
    let mut direct = Vec::new();
    for source in &found.sources {
        let params = scope::parameters(source.node);
        let mut hidden = Bound::of(&source.node.body).names();
        hidden.extend(params.iter().cloned());
        let attr_uses = AttributeUses::of(source.node);
        let local_bindings =
            LocalBindings::of(source.node, &params, source.class_names.is_some(), binders);
        let mut annotation_hidden = source.class_names.clone().unwrap_or_default();
        annotation_hidden.extend(scope::type_names(source.node));
        let reading = Reading {
            context,
            module: &module.name,
            source,
            hidden: &hidden,
            annotation_hidden: &annotation_hidden,
            local_bindings: &local_bindings,
            attr_uses: &attr_uses,
        };
        let uses = Uses::of(source.node);
        let stored = scope::stored(source.node, &reader, &params);
        for (call, dead) in &uses.calls {
            let has_local = matches!(&*call.func, Expr::Name(name) if reading.lookup(name.id.as_str(), reading.hidden).is_some());
            if is_unshadowed_non_local_call(
                (call, *dead),
                (reading.module, reading.hidden),
                binders,
                &context.members,
                &context.imports,
                has_local,
            ) {
                continue;
            }
            let Some(attr_resolved) = resolve_call_site(&reading, &call.func, *dead) else {
                continue;
            };
            let record = call_record(&mut reader, &reading, (call, *dead), &stored, attr_resolved);
            if *dead {
                dead_sites.extend(record.evidence_ids.iter().map(|id| id.as_str().to_owned()));
            } else if let (true, Expr::Name(name)) = (
                stable_namespace && !binders.accesses_namespace,
                call.func.as_ref(),
            ) {
                direct.extend(reading.direct_call(name.id.as_str(), &record.id));
            }
            calls.push(record);
        }
        for (name, _) in uses.names.iter().filter(|(_, dead)| !dead) {
            references.extend(reference(&mut reader, &reading, name));
        }
        for (attr, _) in attr_uses.attributes.iter().filter(|(_, dead)| !dead) {
            references.push(build_attribute_reference(
                &mut reader,
                &reading.member_resolver(),
                (reading.source.id.as_str(), reading.source.qualname.as_str()),
                reading.scope(),
                attr,
            ));
        }
        references.extend(annotations(&mut reader, &reading));
    }
    Sites {
        calls,
        references,
        dead: dead_sites,
        direct,
    }
}

/// Resolve an attribute callee when live; returns `None` to omit non-local stdlib/builtin calls
/// that `call_count.rs` tracks outside `calls_resolved`.
fn resolve_call_site(
    reading: &Reading<'_>,
    func: &Expr,
    dead: bool,
) -> Option<Option<Option<ResolvedAttr>>> {
    let Expr::Attribute(attr) = func else {
        return Some(None);
    };
    if dead {
        return Some(None);
    }
    let resolved = reading.member_resolver().resolve_attr(attr);
    if matches!(resolved, Some(ResolvedAttr::NonLocal(_))) {
        return None;
    }
    Some(Some(resolved))
}

fn build_attribute_reference(
    reader: &mut Reader<'_, '_>,
    resolver: &MemberResolver<'_>,
    source: (&str, &str),
    scope: (ModuleName, String),
    attr: &ExprAttribute,
) -> Record<ReferenceFact> {
    let expression = reader
        .module
        .source_of(attr)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("<attr>.{}", attr.attr.as_str()));
    let resolved = resolver.resolve_attr(attr).map(ResolvedAttr::into_target);
    let status = if resolved.is_some() {
        Status::Resolved
    } else {
        Status::Unresolved
    };
    let targets: Vec<String> = resolved.into_iter().collect();
    let mut data = ReferenceData::new(expression.clone(), scope, (status, Use::Attribute), targets);
    data.source_definition_id = Nullable::Value(FactId::new(source.0));
    data.reference_context = Some(ReferenceContext::Value);
    data.reason = Some(if status == Status::Resolved {
        "attribute access with a deterministic receiver type or binding".to_owned()
    } else {
        "attribute receiver type or binding is not proven".to_owned()
    });
    let mut built = record(
        reader,
        source,
        attr,
        (expression, ReferenceFact::References(data)),
    );
    built.area = Area::Source;
    built
}

/// What the sites of one source read.
struct Reading<'a> {
    context: &'a Context,
    module: &'a str,
    source: &'a Source<'a>,
    hidden: &'a HashSet<String>,
    annotation_hidden: &'a HashSet<String>,
    local_bindings: &'a LocalBindings<'a>,
    attr_uses: &'a AttributeUses<'a>,
}

impl Reading<'_> {
    fn member_resolver(&self) -> MemberResolver<'_> {
        let enclosing_class = self
            .source
            .class_names
            .as_ref()
            .and_then(|_| self.source.qualname.rsplit_once('.').map(|(cls, _)| cls));
        MemberResolver {
            context: self.context,
            module: self.module,
            enclosing_class,
            hidden: self.hidden,
            annotation_hidden: self.annotation_hidden,
            bindings: self.local_bindings,
            attr_uses: self.attr_uses,
        }
    }
    fn direct_call(&self, name: &str, site: &FactId) -> Option<DirectCall> {
        let (target, symbol) = self.lookup(name, self.hidden)?;
        let function = symbol.direct_function.as_ref()?;
        let import = if target == format!("{}.{name}", self.module) {
            None
        } else {
            let (_, import) = self.context.imports.get(self.module)?.get(name)?;
            Some(import.as_ref()?.clone())
        };
        Some((site.clone(), function.clone(), import))
    }

    /// The symbol that `name` means here. In a method a name that starts with `__` and does not
    /// end with it is mangled with the class name, so it is no symbol of the module.
    fn lookup(&self, name: &str, hidden: &HashSet<String>) -> Option<(String, &Sym)> {
        let mangled = name.starts_with("__") && !name.ends_with("__");
        if mangled && self.source.class_names.is_some() {
            return None;
        }
        self.context.resolve(name, self.module, hidden)
    }

    fn scope(&self) -> (ModuleName, String) {
        (ModuleName::new(self.module), self.source.qualname.clone())
    }
}

fn call_record(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    (call, dead): (&ExprCall, bool),
    stored: &HashMap<ruff_text_size::TextSize, Stored<'_>>,
    attr_resolved: Option<Option<ResolvedAttr>>,
) -> Record<CallFact> {
    let expression = reader
        .text(Some(&call.func))
        .ok()
        .flatten()
        .unwrap_or_else(|| "<call>".to_owned());
    // A call that Python never runs is no met edge (AD-520).
    let (targets, attr_target, callee_reason) = match &*call.func {
        Expr::Name(name) if !dead => {
            let found = reading
                .lookup(name.id.as_str(), reading.hidden)
                .filter(|(_, sym)| sym.class || sym.function);
            let is_class = found.as_ref().is_some_and(|(_, sym)| sym.class);
            let names: Vec<String> = found.into_iter().map(|(target, _)| target).collect();
            (names, is_class, None)
        }
        Expr::Attribute(_) if !dead => {
            let local = attr_resolved.flatten().and_then(|res| match res {
                ResolvedAttr::Local(target) => Some(target),
                ResolvedAttr::NonLocal(_) => None,
            });
            let reason = if local.is_some() {
                "member call with a deterministic receiver type or binding"
            } else {
                "callee receiver type or binding is not proven"
            };
            (local.into_iter().collect(), false, Some(reason))
        }
        _ => (Vec::new(), false, None),
    };
    let local_function = match &*call.func {
        Expr::Name(name) if !dead => {
            let unhidden = HashSet::new();
            reading
                .context
                .resolve(name.id.as_str(), reading.module, &unhidden)
                .is_some_and(|(_, symbol)| symbol.class || symbol.function)
                && scope::direct_local_function(reading.source.node, name.id.as_str())
        }
        _ => false,
    };
    let status = if local_function {
        Status::Decided
    } else {
        Status::of_candidates(targets.len(), true)
    };
    let mut data = CallData::new(expression.clone(), reading.scope(), status, targets.clone());
    data.source_definition_id = Nullable::Value(FactId::new(reading.source.id.as_str()));
    data.reason = Some(if let Some(reason) = callee_reason {
        reason.to_owned()
    } else if !targets.is_empty() {
        "plain name with a stable direct binding".to_owned()
    } else if dead {
        "the call is under a constant-false test or after a statement that leaves".to_owned()
    } else if local_function {
        "callee is the sole direct local function binding".to_owned()
    } else {
        "callee is not a plain name of one symbol with a record".to_owned()
    });
    if attr_target {
        if let Some(name) = targets.first() {
            data.construction = Nullable::Value(Construction {
                candidates_truncated: false,
                reason: "written class name; the result of the call is not known".to_owned(),
                status: Status::PartiallyResolved,
                targets: vec![name.clone()],
            });
            data.result_bindings = stored
                .get(&call.range().start())
                .map(|item| vec![result_binding(reader, reading.source.id.as_str(), item)]);
        }
    }
    record(
        reader,
        (reading.source.id.as_str(), reading.source.qualname.as_str()),
        call,
        (expression, CallFact::Calls(data)),
    )
}

/// A read of a name that resolves to a symbol; a name that does not is no site.
fn reference(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    name: &ExprName,
) -> Option<Record<ReferenceFact>> {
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
) -> Record<ReferenceFact> {
    let expression = name.id.to_string();
    let mut data = ReferenceData::new(
        expression.clone(),
        reading.scope(),
        (Status::Resolved, use_),
        vec![target],
    );
    data.source_definition_id = Nullable::Value(FactId::new(reading.source.id.as_str()));
    data.reference_context = Some(context);
    data.reason = Some("plain name with a stable direct binding".to_owned());
    record(
        reader,
        (reading.source.id.as_str(), reading.source.qualname.as_str()),
        name,
        (expression, ReferenceFact::References(data)),
    )
}

/// The names of the annotations of a def: read in the scope that holds the def, which is the
/// class body for a method and the module for a function.
fn annotations(reader: &mut Reader<'_, '_>, reading: &Reading<'_>) -> Vec<Record<ReferenceFact>> {
    let node = reading.source.node;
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
    let mut held = reading.source.class_names.clone().unwrap_or_default();
    held.extend(scope::type_names(node));
    let mut found = Vec::new();
    for expression in written {
        let Expr::Name(name) = expression else {
            continue;
        };
        let Some((target, _)) = reading.lookup(name.id.as_str(), &held) else {
            continue;
        };
        let context = (Use::Type, ReferenceContext::Annotation);
        found.push(site(reader, reading, name, context, target));
    }
    found
}
