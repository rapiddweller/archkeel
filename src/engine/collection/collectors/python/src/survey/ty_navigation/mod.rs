// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! In-process `ty` call-navigation adapter isolated behind `EXTERNAL-TY-*` (AD-4408).

mod aliases;
mod checks;
mod decorators;
mod members;
mod sites;

use std::collections::{BTreeSet, HashMap, HashSet};

use archkeel_facts::envelope::SourceCallCandidate;
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, FactData, Record, SymbolFact};
use ruff_db::files::{system_path_to_file, File};
use ruff_db::system::{
    InMemorySystem, MemoryFileSystem, SystemPath, SystemPathBuf, WritableSystem,
};
use ty_ide::{goto_definition, goto_type_definition};
use ty_project::{ProjectDatabase, ProjectMetadata, SemanticDb};
use ty_text_size::TextSize as TyTextSize;

use super::declared::found::{CallIndex, NavigationSite};
use crate::module::{EvidenceMap, Module};
use crate::requirement::Prepared;
use checks::{ClassChecks, Decls, SelfParam, SpanKey};
use members::Questions;
use sites::{call_sites, ReceiverKind, ReceiverSite};

/// Pinned `ty` producer identifier (`ty` 1.5.0 / `ruff` `650cd513d4cb`).
pub(crate) const PRODUCER: &str = "ty 650cd513d4cb3f50c2694b68a895e2a5e86854f1";
const VIRTUAL_ROOT: &str = "/repo";
const VIRTUAL_CONFIG: &str = "/repo/.archkeel-ty.toml";

/// The Base declarations, and the bodies that only the Code index keeps.
pub(super) struct Declarations<'a> {
    pub(super) base: &'a [Record<SymbolFact>],
    pub(super) code: &'a [Record<SymbolFact>],
}

/// Collect call-navigation candidates from an isolated in-memory `ty` project database.
pub(super) fn collect(
    prepared: &Prepared,
    modules: &[Module],
    index: &CallIndex<'_>,
    symbols: &Declarations<'_>,
    evidence: &EvidenceMap,
    limits: &mut Vec<String>,
) -> (Vec<SourceCallCandidate>, bool) {
    if !prepared.navigation || modules.is_empty() {
        return (Vec::new(), true);
    }
    let questions = Questions::of(modules);
    let Some(db) = build_database(prepared, modules, &questions.text, limits) else {
        return (Vec::new(), false);
    };
    let decls = Decls::collect(modules);
    let mut symbol_index = build_symbol_index(symbols.base, evidence, &decls.name_spans);
    let decorated = build_symbol_index(symbols.code, evidence, &decls.name_spans);
    let root = SystemPath::new(VIRTUAL_ROOT);
    let written = decorators::written_bodies((&db, root), modules, &decorated);
    symbol_index.extend(
        decorated
            .into_iter()
            .filter(|(span, _)| written.contains(span)),
    );
    let class_checks = ClassChecks::build(
        symbols.base,
        &symbol_index,
        decls.class_nodes,
        decls.self_params,
    );
    let proven = proven_direct_calls(index);
    let ctx = CollectContext {
        db: &db,
        root,
        symbol_index: &symbol_index,
        decl_spans: &decls.decl_spans,
        class_checks: &class_checks,
        index,
        proven: &proven,
        questions: &questions,
    };
    let mut candidates = Vec::new();
    let mut complete = limits.is_empty();
    for module in modules {
        complete &= collect_module(&ctx, module, &mut candidates);
    }
    candidates
        .sort_by(|a, b| (&a.call_id, &a.declaration_id).cmp(&(&b.call_id, &b.declaration_id)));
    candidates.dedup_by(|a, b| a.call_id == b.call_id && a.declaration_id == b.declaration_id);
    #[cfg(test)]
    tests::maybe_record(&candidates);
    (candidates, complete)
}

struct CollectContext<'a> {
    db: &'a ProjectDatabase,
    root: &'a SystemPath,
    symbol_index: &'a HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
    decl_spans: &'a HashSet<SpanKey<'a>>,
    class_checks: &'a ClassChecks<'a>,
    index: &'a CallIndex<'a>,
    proven: &'a HashSet<(&'a str, &'a str)>,
    questions: &'a Questions<'a>,
}

fn collect_module(
    ctx: &CollectContext<'_>,
    module: &Module,
    candidates: &mut Vec<SourceCallCandidate>,
) -> bool {
    let Ok(file) = system_path_to_file(ctx.db, ctx.root.join(&module.rel)) else {
        return false;
    };
    let program_file = ctx.db.program_file(file);
    let mut complete = true;
    for ((start, end), callee, receiver) in call_sites(module) {
        let Some(site) = ctx
            .index
            .by_span
            .get(&(module.rel.as_str(), start, end))
            .copied()
        else {
            if unrecorded_local_target(ctx, file, callee) {
                complete = false;
            }
            continue;
        };
        let NavigationSite::Live(call_record) = site else {
            continue;
        };
        let (CallFact::Calls(call_data), Some(call_ev)) =
            (call_record.payload(), call_record.evidence_ids.first())
        else {
            continue;
        };
        let found = goto_definition(ctx.db, program_file, TyTextSize::new(callee))
            .map(|found| found.value)
            .filter(|found| found.into_iter().next().is_some())
            .or_else(|| {
                let recv = receiver.as_ref()?;
                let own = self_param(ctx, file, recv)?;
                ctx.questions.answer(ctx.db, (own, &recv.method), |class| {
                    target_span(ctx.db, ctx.root, class) == Some(own.class)
                })
            });
        let Some(found) = found else {
            continue;
        };
        let mut resolved = Vec::new();
        for target in found {
            if let Some(sym) = resolve_target(ctx.db, ctx.root, ctx.symbol_index, &target) {
                resolved.push(sym);
            } else if target_span(ctx.db, ctx.root, &target)
                .is_some_and(|span| ctx.decl_spans.contains(&span))
            {
                complete = false;
            }
        }
        let alone = resolved.len() == 1;
        resolved.retain(|target| !constructs(target, alone, receiver.as_ref()));
        // After `isinstance(self, Sub)`, `ty` gives the overridden method too.
        let own = receiver.as_ref().filter(|_| resolved.len() > 1);
        if own.is_some_and(|recv| self_param(ctx, file, recv).is_some()) {
            continue;
        }
        for &target_sym in &resolved {
            if receiver_permits(
                ctx,
                file,
                (module.rel.as_str(), start),
                receiver.as_ref(),
                target_sym,
            ) {
                let info = (call_record, call_data, call_ev.as_str());
                push_candidate(ctx, module, info, target_sym, candidates);
            }
        }
    }
    complete
}

fn unrecorded_local_target(ctx: &CollectContext<'_>, file: File, callee: u32) -> bool {
    let Some(found) = goto_definition(ctx.db, ctx.db.program_file(file), TyTextSize::new(callee))
    else {
        return false;
    };
    found.value.into_iter().any(|t| {
        resolve_target(ctx.db, ctx.root, ctx.symbol_index, &t).is_some()
            || target_span(ctx.db, ctx.root, &t).is_some_and(|span| ctx.decl_spans.contains(&span))
    })
}

/// True for a constructor that the call does not write and that is not all that runs.
fn constructs(target: &Record<SymbolFact>, alone: bool, receiver: Option<&ReceiverSite>) -> bool {
    let SymbolFact::Method(method) = target.payload() else {
        return false;
    };
    (method.name == "__new__" || method.name == "__init__" && !alone)
        && receiver.is_none_or(|written| written.method != method.name)
}

fn receiver_permits(
    ctx: &CollectContext<'_>,
    file: File,
    (rel, call_start): (&str, usize),
    receiver: Option<&ReceiverSite>,
    target_sym: &Record<SymbolFact>,
) -> bool {
    let member = match target_sym.payload() {
        SymbolFact::Method(method) => &method.qualified_name,
        // The Code index keeps a decorated method as a function.
        SymbolFact::Function(function)
            if receiver.is_some() && ctx.class_checks.owns(&function.qualified_name) =>
        {
            &function.qualified_name
        }
        // An object can replace a nested class (`self.Inner = other`). Its class keeps the own one.
        SymbolFact::Class(_) => {
            let own = receiver.and_then(|recv| Some((self_param(ctx, file, recv)?, recv)));
            return own.is_none_or(|(own, recv)| !own.is_object || own_permits(ctx, own, recv));
        }
        _ => return true,
    };
    receiver_method_permitted(ctx, file, (rel, call_start), receiver, member).is_some()
}

fn receiver_method_permitted(
    ctx: &CollectContext<'_>,
    file: File,
    (rel, call_start): (&str, usize),
    receiver: Option<&ReceiverSite>,
    method_qualname: &str,
) -> Option<()> {
    let recv = receiver?;
    let (owner_q, _) = method_qualname.rsplit_once('.')?;
    let &owner_id = ctx.class_checks.id_by_qualname.get(owner_q)?;
    ctx.class_checks
        .permits(owner_id, &recv.method)
        .then_some(())?;
    let program_file = ctx.db.program_file(file);
    if matches!(recv.kind, ReceiverKind::Super) {
        let found = goto_definition(ctx.db, program_file, TyTextSize::new(recv.offset))?;
        let mut targets = (&found.value).into_iter();
        let outside_repo = |t: &ty_ide::NavigationTarget| {
            !t.file()
                .path(ctx.db)
                .as_system_path()
                .is_some_and(|p| p.strip_prefix(ctx.root).is_ok())
        };
        targets
            .next()
            .filter(|t| outside_repo(t) && targets.all(outside_repo))?;
        let enclosing = ctx
            .class_checks
            .enclosing_class_id(ctx.symbol_index, rel, call_start)?;
        return ctx
            .class_checks
            .permits(enclosing, &recv.method)
            .then_some(());
    }
    let found = goto_type_definition(ctx.db, program_file, TyTextSize::new(recv.offset));
    let mut targets = found.iter().flat_map(|found| &found.value).peekable();
    let known = targets.peek().is_some();
    let check_target = |t: &ty_ide::NavigationTarget| {
        resolve_target(ctx.db, ctx.root, ctx.symbol_index, t).is_some_and(|sym| {
            let id = sym.fact_id().as_str();
            matches!(sym.payload(), SymbolFact::Class(_))
                && ctx.class_checks.permits(id, &recv.method)
                && !(matches!(recv.kind, ReceiverKind::Call) && ctx.class_checks.writes_new(id))
        })
    };
    if known && targets.all(check_target) {
        return Some(());
    }
    // `ty` gives no type for an unannotated `self`, and `Never` in a branch that it holds for dead.
    let own = self_param(ctx, file, recv).filter(|own| own.is_plain || !known)?;
    own_permits(ctx, own, recv).then_some(())
}

/// The method parameter that is the only declaration of the receiver name.
fn self_param<'a>(
    ctx: &CollectContext<'a>,
    file: File,
    recv: &ReceiverSite,
) -> Option<SelfParam<'a>> {
    if !matches!(recv.kind, ReceiverKind::Name) {
        return None;
    }
    let program_file = ctx.db.program_file(file);
    let found = goto_definition(ctx.db, program_file, TyTextSize::new(recv.offset))?;
    let mut defs = (&found.value).into_iter();
    let single = defs.next().filter(|_| defs.next().is_none())?;
    let span = target_span(ctx.db, ctx.root, single)?;
    ctx.class_checks.self_params.get(&span).copied()
}

fn own_permits(ctx: &CollectContext<'_>, own: SelfParam<'_>, recv: &ReceiverSite) -> bool {
    let class = ctx.symbol_index.get(&own.class);
    let id = class.map(|row| row.fact_id().as_str());
    id.is_some_and(|id| ctx.class_checks.permits(id, &recv.method))
}

fn push_candidate(
    ctx: &CollectContext<'_>,
    module: &Module,
    (call_record, call_data, call_ev): (&Record<CallFact>, &archkeel_facts::data::CallData, &str),
    target_sym: &Record<SymbolFact>,
    candidates: &mut Vec<SourceCallCandidate>,
) {
    let fields = target_sym.payload().fields();
    let (Some(target), Some(tmod), Some(dev)) = (
        fields.qualified_name,
        fields.module.flatten(),
        target_sym.evidence_ids.first(),
    ) else {
        return;
    };
    if ctx
        .proven
        .contains(&(call_record.fact_id().as_str(), target))
    {
        return;
    }
    candidates.push(SourceCallCandidate {
        source_module: module.name.clone(),
        target_module: tmod.to_owned(),
        target: target.to_owned(),
        expression: call_data.expression.clone(),
        call_evidence: EvidenceId::new(call_ev.to_owned()),
        declaration_evidence: dev.clone(),
        call_id: call_record.fact_id().clone(),
        declaration_id: target_sym.fact_id().clone(),
        binding: NavigationBinding::Analyzer {
            producer: PRODUCER.to_owned(),
        },
        trust: NavigationTrust::Linked,
    });
}

fn target_span<'a>(
    db: &'a ProjectDatabase,
    root: &SystemPath,
    target: &ty_ide::NavigationTarget,
) -> Option<(&'a str, usize, usize)> {
    let rel = target
        .file()
        .path(db)
        .as_system_path()?
        .strip_prefix(root)
        .ok()?
        .as_str();
    let range = target.focus_range();
    Some((rel, range.start().to_usize(), range.end().to_usize()))
}

fn resolve_target<'a>(
    db: &'a ProjectDatabase,
    root: &SystemPath,
    symbol_index: &HashMap<SpanKey<'a>, &'a Record<SymbolFact>>,
    target: &ty_ide::NavigationTarget,
) -> Option<&'a Record<SymbolFact>> {
    symbol_index.get(&target_span(db, root, target)?).copied()
}

fn build_symbol_index<'a>(
    symbols: &'a [Record<SymbolFact>],
    evidence: &'a EvidenceMap,
    name_spans: &HashMap<String, (usize, usize)>,
) -> HashMap<SpanKey<'a>, &'a Record<SymbolFact>> {
    symbols
        .iter()
        .filter(|row| {
            matches!(
                row.payload(),
                SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
            )
        })
        .filter_map(|row| {
            let site = row
                .evidence_ids
                .first()
                .and_then(|id| evidence.get(id.as_str()))?;
            let &(start, end) = name_spans.get(site.id.as_str())?;
            Some(((site.file.as_str(), start, end), row))
        })
        .collect()
}

fn proven_direct_calls<'a>(index: &'a CallIndex<'a>) -> HashSet<(&'a str, &'a str)> {
    let direct: HashSet<_> = index.sites.direct.iter().map(|(site, _, _)| site).collect();
    index
        .sites
        .calls
        .iter()
        .filter_map(|record| {
            let CallFact::Calls(data) = record.payload() else {
                return None;
            };
            let [target] = &data.targets[..] else {
                return None;
            };
            (direct.contains(record.fact_id()) && data.status == Status::Resolved)
                .then_some((record.fact_id().as_str(), target.as_str()))
        })
        .collect()
}

fn build_database(
    prepared: &Prepared,
    modules: &[Module],
    text: &str,
    limits: &mut Vec<String>,
) -> Option<ProjectDatabase> {
    let root_path = SystemPathBuf::from(VIRTUAL_ROOT);
    let memory_fs = MemoryFileSystem::with_current_directory(&root_path);
    for module in modules {
        let path = root_path.join(&module.rel);
        if let Some(parent) = path.parent() {
            memory_fs.create_directory_all(parent).ok()?;
        }
        let text = aliases::without_cycles(module, limits);
        memory_fs.write_file(&path, text).ok()?;
    }
    memory_fs
        .write_file_all(SystemPath::new(members::PATH), text.as_bytes())
        .ok()?;
    let version = match prepared.interpreter.version.minor() {
        PyMinor::Py311 => "3.11",
        PyMinor::Py312 => "3.12",
        PyMinor::Py313 => "3.13",
        PyMinor::Py314 => "3.14",
    };
    let mut roots: BTreeSet<String> = modules.iter().filter_map(import_root_for).collect();
    if roots.is_empty() {
        roots.insert(".".to_owned());
    }
    let roots_toml: Vec<String> = roots
        .iter()
        .map(|root| format!("\"{}\"", root.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    let config_toml = format!(
        "[environment]\nroot = [{}]\npython-version = \"{version}\"\npython-platform = \"linux\"\n",
        roots_toml.join(", ")
    );
    let system = InMemorySystem::from_memory_fs(memory_fs);
    system
        .write_file(SystemPath::new(VIRTUAL_CONFIG), &config_toml)
        .ok()?;
    let metadata =
        ProjectMetadata::from_config_file(SystemPathBuf::from(VIRTUAL_CONFIG), &root_path, &system)
            .ok()?;
    let mut db = ProjectDatabase::fallible(metadata, system).ok()?;
    db.freeze();
    Some(db)
}

fn import_root_for(module: &Module) -> Option<String> {
    let ext = module
        .rel
        .rsplit('.')
        .next()
        .filter(|e| matches!(*e, "py" | "pyi"))?;
    let mut expected = module.name.replace('.', "/");
    expected.push_str(if module.is_init() { "/__init__." } else { "." });
    expected.push_str(ext);
    let trimmed = module.rel.strip_suffix(&expected)?.trim_end_matches('/');
    Some(if trimmed.is_empty() { "." } else { trimmed }.to_owned())
}

#[cfg(test)]
#[path = "../../../tests/unit/survey/ty_navigation_tests.rs"]
mod tests;
