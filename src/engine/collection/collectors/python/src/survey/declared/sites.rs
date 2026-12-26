// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Module member sites and the call and reference sites of recorded functions (AD-520).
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

#[path = "mapping_reads.rs"]
mod mapping_reads;
#[path = "member_annotations.rs"]
mod member_annotations;
#[path = "member_index.rs"]
mod member_index;
#[path = "member_scope.rs"]
mod member_scope;
#[path = "member_sites.rs"]
mod member_sites;
#[path = "nested_calls.rs"]
mod nested_calls;
#[path = "process_launch.rs"]
mod process_launch;

use super::found::{CodeBodies, Sites, Source};
use super::reader::Reader;
use super::scope::{self, Stored, Uses};
use crate::module::{EvidenceMap, Module};
use crate::survey::binders::Binders;
use crate::survey::bound::Bound;
pub(super) use member_annotations::{qualified_name, TypeRef};
pub(crate) use member_index::{Context, Sym};
use member_scope::result_binding;
use member_scope::{record, AttributeUses, LocalBindings};
use member_sites::{Access, MemberResolver, ResolvedAttr};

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
    // At module scope keep local members and uncertain accesses through module bindings. The inventory counts
    // other top-level calls. A module has no enclosing function or hidden module imports.
    let writers = context.writes.writer_aliases.get(&module.name);
    let module_uses = AttributeUses::of(&module.tree.body, writers);
    for source in sources.iter().map(Some).chain([None]) {
        let body = source.map_or(&module.tree.body, |source| &source.node.body);
        let params = source
            .map(|source| scope::parameters(source.node))
            .unwrap_or_default();
        let bound = Bound::of(body);
        let mut local_bindings = LocalBindings::of(body, &bound, &params);
        let mut hidden = HashSet::new();
        let empty = HashSet::new();
        if let Some(source) = source {
            hidden = bound.names();
            local_bindings.bind_parameters(source.node, &hidden, source.is_method, binders);
            hidden.extend(params.iter().cloned());
        }
        let local_uses = source.map(|_| AttributeUses::of(body, writers));
        let attr_uses = local_uses.as_ref().unwrap_or(&module_uses);
        let reading = Reading {
            context,
            module: &module.name,
            source,
            hidden: &hidden,
            annotation_hidden: source.map_or(&empty, |s| &s.annotation_hidden),
            local_bindings: &local_bindings,
            attr_uses,
            module_uses: &module_uses,
        };
        let uses = match (source, code.as_deref_mut()) {
            (Some(source), Some(code)) => code.collect(&mut reader, source),
            _ => Uses::in_body(body),
        };
        let stored = source
            .map(|s| scope::stored(s.node, &reader, &params))
            .unwrap_or_default();
        for (call, dead) in &uses.calls {
            if let Some(runs) = launches.filter(|_| !dead) {
                sites.launches.extend(process_launch::observe(
                    &mut reader,
                    call,
                    runs,
                    source,
                    &hidden,
                ));
            }
            let target = match reading.callee((call, *dead), binders, &bound, stable) {
                Some(target) => target,
                None if code.is_some() => Callee::NonLocal,
                None => continue,
            };
            // Only the Code index consumes non-local calls in function bodies.
            let sink = match (&target, code.as_deref_mut()) {
                (Callee::NonLocal, Some(extra)) => &mut extra.sites,
                (Callee::NonLocal, None) => continue,
                _ => &mut sites,
            };
            let direct = stable && !dead && matches!(target, Callee::Expression);
            let record = call_record(&mut reader, &reading, (call, *dead), &stored, target);
            if let (true, Expr::Name(name)) = (direct, call.func.as_ref()) {
                sink.direct
                    .extend(reading.direct_call(name.id.as_str(), record.fact_id()));
            }
            sink.record_call(&module.rel, call, record, *dead);
        }
        if source.is_some() {
            for (name, _) in uses.names.iter().filter(|(_, dead)| !dead) {
                sites
                    .references
                    .extend(reference(&mut reader, &reading, name));
            }
        }
        for (attr, _) in attr_uses.attributes.iter().filter(|(_, dead)| !dead) {
            sites.references.extend(build_attribute_reference(
                &mut reader,
                &reading,
                attr,
                stable,
                &bound,
            ));
        }
        if let Some(source) = source {
            sites
                .references
                .extend(annotations(&mut reader, &reading, source));
        }
    }
    sites
}

fn build_attribute_reference(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    attr: &ExprAttribute,
    stable: bool,
    bound: &Bound,
) -> Option<Record<ReferenceFact>> {
    let resolved = reading.resolve_member(attr, stable, Access::Read);
    if reading.source.is_none() {
        match resolved {
            Ok(ResolvedAttr::NonLocal(_)) => return None,
            Err(_) if !reading.keeps_unknown(attr, bound) => return None,
            _ => {}
        }
    }
    let expression = reader
        .module
        .source_of(attr)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("<attr>.{}", attr.attr.as_str()));
    let (status, reason) = match &resolved {
        Ok(_) => (
            Status::Resolved,
            "attribute access with a deterministic receiver type or binding",
        ),
        Err(why) => (Status::Unresolved, *why),
    };
    let targets = resolved
        .into_iter()
        .map(ResolvedAttr::into_target)
        .collect();
    let mut data = ReferenceData::new(
        expression.clone(),
        reading.scope(),
        (status, Use::Attribute),
        targets,
    );
    data.source_definition_id = reading.definition();
    data.reference_context = Some(ReferenceContext::Value);
    data.reason = Some(reason.to_owned());
    let mut built = record(
        reader,
        reading.identity(),
        attr,
        (expression, ReferenceFact::References(data)),
    );
    built.area = Area::Source;
    Some(built)
}

/// What the sites of one source read.
struct Reading<'a> {
    context: &'a Context<'a>,
    module: &'a str,
    source: Option<&'a Source<'a>>,
    hidden: &'a HashSet<String>,
    annotation_hidden: &'a HashSet<String>,
    local_bindings: &'a LocalBindings<'a>,
    attr_uses: &'a AttributeUses<'a>,
    module_uses: &'a AttributeUses<'a>,
}

impl Reading<'_> {
    fn callee(
        &self,
        (call, dead): (&ExprCall, bool),
        binders: &Binders,
        bound: &Bound,
        stable: bool,
    ) -> Option<Callee> {
        match &*call.func {
            Expr::Attribute(attr) if !dead => match self.resolve_member(attr, stable, Access::Call)
            {
                Ok(ResolvedAttr::Local(target)) => Some(Callee::Member(target)),
                Ok(ResolvedAttr::NonLocal(_)) => self.source.map(|_| Callee::NonLocal),
                Err(why) if self.keeps_unknown(attr, bound) => Some(Callee::Unknown(why)),
                Err(_) => None,
            },
            _ if self.source.is_none() => None,
            Expr::Name(name) if !dead => {
                let id = name.id.as_str();
                if !self.hidden.contains(id)
                    && self.lookup(id, self.hidden).is_none()
                    && self.context.non_local_name(self.module, id, binders)
                {
                    Some(Callee::NonLocal)
                } else {
                    Some(Callee::Expression)
                }
            }
            _ => Some(Callee::Expression),
        }
    }

    fn keeps_unknown(&self, attr: &ExprAttribute, bound: &Bound) -> bool {
        if self.source.is_some() {
            return true;
        }
        let mut receiver = &*attr.value;
        loop {
            receiver = match receiver {
                Expr::Attribute(inner) => &inner.value,
                Expr::Call(call) => &call.func,
                Expr::Subscript(item) => &item.value,
                Expr::Name(name) => return !bound.unbound(name.id.as_str()),
                _ => return false,
            };
        }
    }

    fn resolve_member(
        &self,
        attr: &ExprAttribute,
        stable: bool,
        usage: Access,
    ) -> Result<ResolvedAttr, &'static str> {
        if self.source.is_none() && !stable {
            return Err("module bindings are not stable");
        }
        let enclosing_class = self.source.and_then(|source| {
            source.is_method.then_some(())?;
            source.qualname.rsplit_once('.').map(|(cls, _)| cls)
        });
        MemberResolver {
            context: self.context,
            module: self.module,
            enclosing_class,
            hidden: self.hidden,
            annotation_hidden: self.annotation_hidden,
            bindings: self.local_bindings,
            attr_uses: self.attr_uses,
            module_uses: self.module_uses,
        }
        .resolve_attr(attr, usage)
    }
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

enum Callee {
    Expression,
    Member(String),
    Unknown(&'static str),
    NonLocal,
}

fn call_record(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    (call, dead): (&ExprCall, bool),
    stored: &HashMap<ruff_text_size::TextSize, Stored<'_>>,
    callee: Callee,
) -> Record<CallFact> {
    let expression = reader.call_expression(call);
    let local_function = match (&callee, &*call.func) {
        (Callee::Expression, Expr::Name(name)) if !dead => {
            let unhidden = HashSet::new();
            reading
                .context
                .resolve(name.id.as_str(), reading.module, &unhidden)
                .is_some_and(|(_, symbol)| symbol.class || symbol.function)
                && reading
                    .source
                    .is_some_and(|s| scope::direct_local_function(s.node, name.id.as_str()))
        }
        _ => false,
    };
    // A call that Python never runs is no met edge (AD-520).
    let (targets, attr_target, callee_reason) = match (callee, &*call.func) {
        (Callee::Member(target), _) => (
            vec![target],
            false,
            Some("member call with a deterministic receiver type or binding"),
        ),
        (Callee::Unknown(why), _) => (Vec::new(), false, Some(why)),
        (Callee::NonLocal, _) => (Vec::new(), false, Some("no verified local target")),
        (Callee::Expression, Expr::Name(name)) if !dead => {
            let found = reading
                .lookup(name.id.as_str(), reading.hidden)
                .filter(|(_, sym)| sym.class || sym.function);
            let is_class = found.as_ref().is_some_and(|(_, sym)| sym.class);
            let names: Vec<String> = found.into_iter().map(|(target, _)| target).collect();
            (names, is_class, None)
        }
        _ => (Vec::new(), false, None),
    };
    let status = if local_function {
        Status::Decided
    } else {
        Status::of_candidates(targets.len(), true)
    };
    let mut data = CallData::new(expression.clone(), reading.scope(), status, targets.clone());
    data.source_definition_id = reading.definition();
    let reason = match (callee_reason, &*call.func) {
        (Some(reason), _) => reason,
        _ if !targets.is_empty() => "plain name with a stable direct binding",
        _ if dead => scope::DEAD_CALL,
        _ if local_function => "callee is the sole direct local function binding",
        (_, Expr::Name(name)) if reading.hidden.contains(name.id.as_str()) => {
            "callee is a local binding"
        }
        (_, Expr::Name(_)) => "name has no unique indexed function or class",
        _ => "computed callee has no direct binding",
    };
    data.reason = Some(reason.to_owned());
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
                .map(|item| vec![result_binding(reader, reading.identity().0, item)]);
        }
    }
    record(
        reader,
        reading.identity(),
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
    data.source_definition_id = reading.definition();
    data.reference_context = Some(context);
    data.reason = Some("plain name with a stable direct binding".to_owned());
    record(
        reader,
        reading.identity(),
        name,
        (expression, ReferenceFact::References(data)),
    )
}

/// The names of the annotations of a def: read in the scope that holds the def, which is the
/// class body for a method and the module for a function.
fn annotations(
    reader: &mut Reader<'_, '_>,
    reading: &Reading<'_>,
    source: &Source<'_>,
) -> Vec<Record<ReferenceFact>> {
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
