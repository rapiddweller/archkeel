// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! In-process `ty` navigation adapter for the Layer T measuring spike (AD-4407).

use std::collections::{BTreeSet, HashMap, HashSet};

use archkeel_facts::envelope::{Evidence, SourceCallCandidate};
use archkeel_facts::ids::EvidenceId;
use archkeel_facts::nested::{NavigationBinding, NavigationTrust};
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::vocab::Status;
use archkeel_facts::{CallFact, FactData, Record, SymbolFact};
use ruff_db::files::system_path_to_file;
use ruff_db::system::{
    InMemorySystem, MemoryFileSystem, SystemPath, SystemPathBuf, WritableSystem,
};
use ruff_python_ast::helpers::any_over_body;
use ruff_python_ast::{Expr, ExprCall};
use ruff_text_size::Ranged;
use ty_ide::goto_definition;
use ty_project::{ProjectDatabase, ProjectMetadata, SemanticDb};
use ty_text_size::TextSize as TyTextSize;

use super::declared::found::CallIndex;
use crate::module::{EvidenceMap, Module};
use crate::requirement::Prepared;

/// Pinned `ty` producer identifier matching the `ruff` revision in `Cargo.toml`.
pub(crate) const PRODUCER: &str = "ty 650cd513d4cb3f50c2694b68a895e2a5e86854f1";

const VIRTUAL_ROOT: &str = "/repo";
const VIRTUAL_CONFIG: &str = "/repo/.archkeel-ty.toml";

/// Merge `ty` navigation candidates for calls not already resolved by lexical navigation.
pub(super) fn merge(
    prepared: &Prepared,
    modules: &[Module],
    index: &CallIndex<'_>,
    symbols: &[Record<SymbolFact>],
    evidence: &EvidenceMap,
    candidates: &mut Vec<SourceCallCandidate>,
) -> bool {
    if !prepared.navigation {
        return true;
    }
    let (ty_candidates, ty_complete) = collect(prepared, modules, index, symbols, evidence);
    #[cfg(test)]
    tests::maybe_record(&ty_candidates);
    let seen: HashSet<_> = candidates.iter().map(|c| c.call_id.clone()).collect();
    for candidate in ty_candidates {
        if !seen.contains(&candidate.call_id) {
            candidates.push(candidate);
        }
    }
    ty_complete
}

/// Collect navigation candidates from an isolated in-memory `ty` project database.
pub(super) fn collect(
    prepared: &Prepared,
    modules: &[Module],
    index: &CallIndex<'_>,
    symbols: &[Record<SymbolFact>],
    evidence: &EvidenceMap,
) -> (Vec<SourceCallCandidate>, bool) {
    if modules.is_empty() {
        return (Vec::new(), true);
    }
    let Some(db) = build_database(prepared, modules) else {
        return (Vec::new(), false);
    };
    let symbol_index = build_symbol_index(symbols, evidence);
    let module_by_rel: HashMap<&str, &Module> =
        modules.iter().map(|m| (m.rel.as_str(), m)).collect();
    let proven = proven_direct_calls(index);
    let ctx = CollectContext {
        db: &db,
        root: SystemPath::new(VIRTUAL_ROOT),
        module_by_rel: &module_by_rel,
        symbol_index: &symbol_index,
        index,
        proven: &proven,
    };
    let mut candidates = Vec::new();
    let mut complete = true;
    for module in modules {
        complete &= collect_module(&ctx, module, &mut candidates);
    }
    candidates
        .sort_by(|a, b| (&a.call_id, &a.declaration_id).cmp(&(&b.call_id, &b.declaration_id)));
    candidates.dedup_by(|a, b| a.call_id == b.call_id && a.declaration_id == b.declaration_id);
    (candidates, complete)
}

struct CollectContext<'a> {
    db: &'a ProjectDatabase,
    root: &'a SystemPath,
    module_by_rel: &'a HashMap<&'a str, &'a Module>,
    symbol_index: &'a HashMap<(&'a str, i64), Vec<&'a Record<SymbolFact>>>,
    index: &'a CallIndex<'a>,
    proven: &'a HashSet<(&'a str, &'a str)>,
}

fn collect_module(
    ctx: &CollectContext<'_>,
    module: &Module,
    candidates: &mut Vec<SourceCallCandidate>,
) -> bool {
    let virtual_path = ctx.root.join(&module.rel);
    let Ok(file) = system_path_to_file(ctx.db, &virtual_path) else {
        return false;
    };
    let program_file = ctx.db.program_file(file);
    let sites = call_sites(module);
    for (call_ev, offset) in sites {
        if ctx.index.sites.dead.contains(call_ev.as_str()) {
            continue;
        }
        let Some(call_record) = ctx.index.by_evidence.get(call_ev.as_str()).copied() else {
            continue;
        };
        let CallFact::Calls(call_data) = call_record.payload() else {
            continue;
        };
        let Some(found) = goto_definition(ctx.db, program_file, TyTextSize::new(offset)) else {
            continue;
        };
        let Some(resolved) = match_targets(
            ctx.db,
            ctx.root,
            ctx.module_by_rel,
            ctx.symbol_index,
            &found.value,
        ) else {
            continue;
        };
        for target_sym in resolved {
            push_candidate(
                ctx,
                module,
                call_record,
                call_data,
                &call_ev,
                target_sym,
                candidates,
            );
        }
    }
    true
}

fn call_sites(module: &Module) -> Vec<(String, u32)> {
    let mut sites = Vec::new();
    any_over_body(&module.tree.body, |expr| {
        let Expr::Call(call) = expr else {
            return false;
        };
        if let Some(offset) = callee_offset(call) {
            sites.push((module.evidence_id(call), offset));
        }
        false
    });
    sites
}

fn push_candidate(
    ctx: &CollectContext<'_>,
    module: &Module,
    call_record: &Record<CallFact>,
    call_data: &archkeel_facts::data::CallData,
    call_ev: &str,
    target_sym: &Record<SymbolFact>,
    candidates: &mut Vec<SourceCallCandidate>,
) {
    let Some(fields_target) = target_sym.payload().fields().qualified_name else {
        return;
    };
    if ctx.proven.contains(&(call_ev, fields_target)) {
        return;
    }
    let Some(target_mod) = target_sym.payload().fields().module.flatten() else {
        return;
    };
    let Some(decl_ev) = target_sym.evidence_ids.first() else {
        return;
    };
    candidates.push(SourceCallCandidate {
        source_module: module.name.clone(),
        target_module: target_mod.to_owned(),
        target: fields_target.to_owned(),
        expression: call_data.expression.clone(),
        call_evidence: EvidenceId::new(call_ev.to_owned()),
        declaration_evidence: decl_ev.clone(),
        call_id: call_record.fact_id().clone(),
        declaration_id: target_sym.fact_id().clone(),
        binding: NavigationBinding::Analyzer {
            producer: PRODUCER.to_owned(),
        },
        trust: NavigationTrust::Linked,
    });
}

fn callee_offset(call: &ExprCall) -> Option<u32> {
    let pos = match &*call.func {
        Expr::Name(name) => name.start(),
        Expr::Attribute(attr) => attr.attr.start(),
        _ => return None,
    };
    u32::try_from(pos.to_usize()).ok()
}

fn match_targets<'a>(
    db: &ProjectDatabase,
    root: &SystemPath,
    module_by_rel: &HashMap<&str, &Module>,
    symbol_index: &HashMap<(&'a str, i64), Vec<&'a Record<SymbolFact>>>,
    targets: &ty_ide::NavigationTargets,
) -> Option<Vec<&'a Record<SymbolFact>>> {
    let mut matched = Vec::new();
    let mut total = 0usize;
    for target in targets {
        total += 1;
        let sys_path = target.file().path(db).as_system_path()?;
        let rel_path = sys_path.strip_prefix(root).ok()?;
        let rel = rel_path.as_str();
        let target_module = module_by_rel.get(rel)?;
        let line = target_module.line_of(target.focus_range().start().to_usize());
        let rows = symbol_index.get(&(rel, line))?;
        matched.push(*rows.first()?);
    }
    (total > 0 && matched.len() == total).then_some(matched)
}

fn build_symbol_index<'a>(
    symbols: &'a [Record<SymbolFact>],
    evidence: &'a EvidenceMap,
) -> HashMap<(&'a str, i64), Vec<&'a Record<SymbolFact>>> {
    let mut index: HashMap<(&'a str, i64), Vec<&'a Record<SymbolFact>>> = HashMap::new();
    for row in symbols {
        if !matches!(
            row.payload(),
            SymbolFact::Class(_) | SymbolFact::Function(_) | SymbolFact::Method(_)
        ) {
            continue;
        }
        let Some(site): Option<&Evidence> = row
            .evidence_ids
            .first()
            .and_then(|id| evidence.get(id.as_str()))
        else {
            continue;
        };
        index
            .entry((site.file.as_str(), site.line))
            .or_default()
            .push(row);
    }
    index
}

fn proven_direct_calls<'a>(index: &'a CallIndex<'a>) -> HashSet<(&'a str, &'a str)> {
    let direct: HashSet<_> = index.sites.direct.iter().map(|(site, _, _)| site).collect();
    index
        .sites
        .calls
        .iter()
        .filter_map(|record| {
            if !direct.contains(record.fact_id()) {
                return None;
            }
            let CallFact::Calls(data) = record.payload() else {
                return None;
            };
            let [target] = &data.targets[..] else {
                return None;
            };
            (data.status == Status::Resolved)
                .then_some((record.evidence_ids.first()?.as_str(), target.as_str()))
        })
        .collect()
}

fn build_database(prepared: &Prepared, modules: &[Module]) -> Option<ProjectDatabase> {
    let root_path = SystemPathBuf::from(VIRTUAL_ROOT);
    let memory_fs = MemoryFileSystem::with_current_directory(&root_path);
    for module in modules {
        let path = root_path.join(&module.rel);
        if let Some(parent) = path.parent() {
            memory_fs.create_directory_all(parent).ok()?;
        }
        memory_fs.write_file(&path, module.text().as_bytes()).ok()?;
    }

    let import_roots = derive_import_roots(modules);
    let version = match prepared.interpreter.version.minor() {
        PyMinor::Py311 => "3.11",
        PyMinor::Py312 => "3.12",
        PyMinor::Py313 => "3.13",
        PyMinor::Py314 => "3.14",
    };
    let roots_toml: Vec<String> = import_roots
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

fn derive_import_roots(modules: &[Module]) -> BTreeSet<String> {
    let mut roots = BTreeSet::new();
    for module in modules {
        if let Some(root) = import_root_for(module) {
            roots.insert(root);
        }
    }
    if roots.is_empty() {
        roots.insert(".".to_owned());
    }
    roots
}

fn import_root_for(module: &Module) -> Option<String> {
    let ext = module
        .rel
        .rsplit('.')
        .next()
        .filter(|ext| matches!(*ext, "py" | "pyi"))?;
    let mut expected = module.name.replace('.', "/");
    if module.is_init() {
        expected.push_str("/__init__.");
    } else {
        expected.push('.');
    }
    expected.push_str(ext);
    let prefix = module.rel.strip_suffix(&expected)?;
    let trimmed = prefix.trim_end_matches('/');
    Some(if trimmed.is_empty() {
        ".".to_owned()
    } else {
        trimmed.to_owned()
    })
}

#[cfg(test)]
#[path = "../../tests/unit/survey/ty_navigation_tests.rs"]
mod tests;
