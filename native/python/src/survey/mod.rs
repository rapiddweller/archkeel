// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT
//! The import survey of one request (`collect.collect`, phase `imports`).
//! The `stable_bindings` of a file fact are `source._stable_direct_module_bindings` (`stable`).
use crate::discover;
use crate::module::{EvidenceMap, Module};
use crate::parse::comments;
use crate::requirement::Prepared;
use archkeel_facts::data::OperationAnchors;
use archkeel_facts::envelope::{
    ConstructedCalls, Coverage, Evidence, ExcludedSource, FileFact, Input, Role, Target,
};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::request::PythonRequest;
use archkeel_facts::sections::SignalFact;
use archkeel_facts::{ConstructFact, GapFact, ImportFact, Record, SymbolFact};
use archkeel_snapshot::Snapshot;
use binders::Binders;
use bound::Bound;
use excluded::Excluded;
use parse_files::parse_unshadowed;
use std::collections::{HashMap, HashSet};
pub(crate) mod binders;
pub(crate) mod bound;
pub(crate) mod bound_kind;
mod call_count;
mod call_navigation;
mod class_writes;
mod constructs;
mod declared;
mod effects;
mod excluded;
mod external_loader;
mod failures;
mod globals_locals;
#[cfg(test)]
#[path = "globals_read_tests.rs"]
mod globals_read_tests;
mod guard;
mod hazards;
mod hazards_names;
mod hazards_split;
mod imports;
mod initialization;
mod layout;
mod literal;
mod module_scopes;
mod module_uses;
mod namespace;
mod outside;
mod package_body;
mod parse_files;
pub(crate) mod routes;
mod stable;
mod statement;
pub(crate) mod support;
#[cfg(test)]
#[path = "syspath_tests.rs"]
mod syspath_tests;
mod targets;
mod typing_count;
mod uses;
mod uses_scan;
mod value;
mod walks;
pub(crate) struct Survey {
    pub excluded_sources: Vec<ExcludedSource>,
    pub namespace_packages: Vec<String>,
    pub files: Vec<FileFact>,
    pub imports: Vec<Record<ImportFact>>,
    pub targets: Vec<Target>,
    pub unknowns: Vec<Record<GapFact>>,
    pub coverage: Coverage,
    pub evidence: Vec<Evidence>,
    /// Runtime checks cannot use these module namespaces as closed.
    #[cfg(test)]
    pub opaque_surface: HashSet<String>,
    /// Modules with a written but unreadable `__all__`.
    pub unread_all: HashSet<String>,
    pub sole_binders: HashSet<String>,
    /// The ids of each `from pkg import name` where `pkg` binds `name` or can give it (AD-450):
    /// the name may be the attribute or the submodule, so no route is written for it.
    pub ambiguous: HashSet<String>,
    pub parsed: Vec<Input>,
    pub standard: archkeel_facts::standard::StandardFacts,
    pub symbols: Vec<Record<SymbolFact>>,
    pub calls: Vec<Record<archkeel_facts::CallFact>>,
    pub references: Vec<Record<archkeel_facts::ReferenceFact>>,
    pub direct_calls: Vec<archkeel_facts::envelope::DirectCall>,
    pub constructed: ConstructedCalls,
    pub source_call_candidates: Vec<archkeel_facts::envelope::SourceCallCandidate>,
    pub constructs: Vec<Record<ConstructFact>>,
    pub signals: Vec<Record<SignalFact>>,
    pub construct_capabilities: Vec<(&'static str, &'static str)>,
    pub placeholder_under_premise: bool,
}

#[expect(
    clippy::too_many_lines,
    reason = "the survey is one pipeline of passes; AD-520 adds the site pass to it"
)]
pub(crate) fn survey(prepared: &Prepared) -> Result<Survey, String> {
    let request: &PythonRequest = &prepared.request;
    let interpreter = &prepared.interpreter;
    let minor: PyMinor = interpreter.version.minor();
    let mut snapshot = Snapshot::new(&request.snapshot.root);
    let namespace = &request.scope.namespace;
    let roots = &request.scope.roots;
    let exclude = request.excludes_test_sources();
    let scope = discover::scope(&mut snapshot, roots, exclude);
    let naming = (namespace.as_str(), roots.as_slice());
    let mut parsed = parse_unshadowed(&mut snapshot, &scope, naming, minor);
    let project = layout::project_names(&scope.selected, namespace, roots, minor);
    let uncertain = request.resolver.import_roots_ambiguous;
    let found = layout::gaps(
        &mut parsed.modules,
        (&scope.selected, &scope.foreign, &scope.linked),
        naming,
        uncertain.then_some(crate::inputs::PYPROJECT),
    );
    let (module_names, directories) = module_uses::module_names(&parsed.modules);
    let mut namespace_packages: Vec<String> = directories
        .difference(&module_names)
        .map(|name| (*name).to_owned())
        .collect();
    namespace_packages.sort();
    let mut writes = class_writes::ClassWrites::default();
    let mut outside = outside::inspect(
        &mut snapshot,
        (&parsed.modules, &scope.selected),
        &mut writes,
    );
    let settings = &request.resolver;
    let lazy_314 = crate::requirement::lazy_annotations(&mut snapshot, settings, minor.number());
    for module in &parsed.modules {
        writes.add(&module.tree);
    }
    let modules = &parsed.modules;
    let binders: Vec<Binders> = modules
        .iter()
        .map(|module| Binders::of(&module.tree))
        .collect();
    let bounds: Vec<_> = modules
        .iter()
        .map(|module| Bound::of(&module.tree.body))
        .collect();
    let lookup = package_body::Lookup::of(modules, &bounds, (module_names, directories));
    let input = (modules.as_slice(), binders.as_slice(), bounds.as_slice());
    let mut evidence = EvidenceMap::new();
    let replaced = module_uses::replaced_loaders(modules, &binders, |name| writes.shadows(name));
    let read = parsed.gaps.is_empty() && found.is_empty() && outside.unread.is_empty();
    let mut collected = imports::collect_all(input, &lookup, namespace, &mut evidence);
    let (literals, hazards) = hazards_split::split(input, &mut collected.written, &replaced);
    let mut outside_imports = imports::collect_all(
        (&outside.modules, &outside.binders, &outside.bounds),
        &lookup,
        namespace,
        &mut EvidenceMap::new(),
    );
    outside.add_hazards(modules, &mut outside_imports.written);
    let (escapes, outside_escapes) = uses::escaped(
        (modules, &binders, &collected),
        (&outside.modules, &outside.binders, &outside_imports),
        &bounds,
    );
    let outside_gaps = outside.escape_gaps(outside_escapes, &mut evidence);
    let mut written = outside.written;
    written.extend(escapes.modules.iter().cloned());
    let uses = module_uses::find(modules, &collected.guards, &collected.records, |record| {
        collected.bound_modules(record)
    });
    collected.add_uses(
        input,
        &lookup,
        namespace,
        &mut evidence,
        &written,
        &uses.uses,
    );
    module_uses::unread_names(&mut collected.records, &uses);
    let imports::Collected {
        records: mut imports,
        aliases,
        sole: sole_binders,
        ambiguous,
        written: written_imports,
        ..
    } = collected;
    let calls = imports::literal_records(modules, &binders, namespace, &mut evidence, &literals);
    imports.extend(calls);
    imports.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
    routes::written(&mut imports, input);
    let stdlib: HashSet<&str> = interpreter
        .stdlib_module_names
        .iter()
        .map(String::as_str)
        .collect();
    let closed_initialization = hazards.is_empty()
        && read
        && scope.selected.len() == modules.len()
        && modules
            .iter()
            .zip(&binders)
            .all(|(module, binders)| initialization::closed(module, binders, &writes));
    let protocol_if_declared =
        read && declared::placeholder::standard_protocol(modules, &imports, &stdlib, &writes);
    let unread_all = binders::unread_all(modules, &binders);
    let mut opaque_surface = unread_all.clone();
    opaque_surface.extend(written.iter().cloned());
    let symbols = declarations(
        input,
        &imports,
        (&sole_binders, &ambiguous),
        (
            &writes,
            lazy_314,
            closed_initialization && opaque_surface.is_empty(),
        ),
        &mut evidence,
    );
    let files: Vec<FileFact> = modules
        .iter()
        .zip(&binders)
        .zip(&aliases)
        .zip(written_imports)
        .map(|(((module, binders), aliases), imports)| {
            let stable = stable::bindings(module, binders, aliases, minor);
            stable::file_fact(module, binders, &imports.proof, stable, &mut evidence)
        })
        .collect();
    let mut unknowns = parsed.gaps;
    if exclude {
        let excluded = Excluded::find(&mut snapshot, roots, namespace, minor);
        unknowns.extend(excluded.gaps(&imports, &lookup.bindings, scope.selected.is_empty()));
    }
    let resolved = targets::resolve(
        &imports,
        &files,
        &stdlib,
        (&project, namespace.is_empty(), uncertain),
        &ambiguous,
        ((modules, &bounds), &written, &mut evidence),
    );
    let mut sites = resolved.gaps;
    let mut covered = HashMap::<_, Vec<_>>::new();
    let mut hashes = statement::Hashes::default();
    let mut anchors = OperationAnchors::default();
    for (index, site) in hazards {
        let module = &modules[index];
        let span = Module::span(
            site.statement
                .as_ref()
                .filter(|_| site.scope.named().is_some())
                .unwrap_or(&site.range),
        );
        let id = module.evidence(&mut evidence, &site.range);
        let exposed = hazards::exposed(modules, &imports, (&module.name, &site.binding));
        let stated = hashes.of(index, module, &site);
        let (key, gap) = targets::hazard_gap(site, module, (&id, exposed, stated), &mut anchors);
        if matches!(&gap.data, archkeel_facts::GapFact::SourceResolutionGap(data)
            if matches!(data.effect, Some(archkeel_facts::data::GapEffect::EveryModule)))
        {
            covered.entry(module.name.as_str()).or_default().push(span);
        }
        sites.insert(key, gap);
    }
    for (index, range, item, target) in external_loader::find(modules, &stdlib, &project) {
        let module = &modules[index];
        let id = module.evidence(&mut evidence, &range);
        let kind = external_loader::EXTERNAL_LOADER;
        let (key, mut gap) = targets::site_gap(kind, &target, &module.name, &id);
        if let archkeel_facts::GapFact::SourceResolutionGap(data) = &mut gap.data {
            use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};

            data.runtime_site = module.source_of(&range).and_then(|text| {
                let operation = statement::normalize(text);
                let anchor = anchors.next(&module.rel, (&item.0, item.1), &operation)?;
                let effect = serde_json::to_string(&(operation, target)).ok()?;
                RuntimeSite::exact(&module.rel, &module.name, anchor, &effect)
            });
            data.runtime_hazard = data.runtime_site.is_some();
            data.runtime_site_kind = data
                .runtime_site
                .as_ref()
                .map(|_| RuntimeSiteKind::PythonRuntime);
            data.window_inventory_incomplete = data.runtime_site.is_none();
        }
        sites.insert(key, gap);
    }
    let unambiguous_layout = found.is_empty();
    unknowns.extend(found.into_iter().chain(outside::gaps(&outside.withheld)));
    unknowns.extend(outside.unread);
    unknowns.extend(outside_gaps);
    unknowns.extend(escapes.gaps(&covered, &mut evidence, None));
    unknowns.extend(sites.into_values());
    unknowns.extend(layout::problems(&snapshot.problems));
    let selected: HashSet<&str> = scope.selected.iter().map(String::as_str).collect();
    let inspected_outside: HashSet<&str> = outside.modules.iter().map(|m| m.rel.as_str()).collect();
    let count_context = call_count::Context::new(
        &imports,
        &resolved.targets,
        &sole_binders,
        &ambiguous,
        &symbols.records,
        &symbols.sites.dead,
    );
    let mut coverage = Coverage::of(
        (parsed.files_read as usize, modules.len()),
        scope.selected.clone(),
        unknowns.clone(),
    );
    coverage.full_scope =
        Coverage::is_full(unknowns.len(), scope.selected.len().abs_diff(modules.len()));
    coverage.measures = Some(
        modules
            .iter()
            .zip(&binders)
            .map(|(module, binders)| {
                let mut row =
                    call_count::count(module, binders, &symbols.sites.calls, &count_context);
                (row.typing_positions, row.untyped_private_accesses) =
                    typing_count::count(module, binders);
                row
            })
            .collect(),
    );
    let any_scope_read = protocol_if_declared && coverage.full_scope && opaque_surface.is_empty();
    let any_complete = if any_scope_read {
        typing_count::complete_any_modules((modules, &binders), &writes, comments)
    } else {
        HashSet::new()
    };
    let any_annotation_under_premise = any_scope_read && any_complete.len() == modules.len();
    let no_proven_modules = HashSet::new();
    let constructs = constructs::collect(
        input,
        &imports,
        (&sole_binders, &ambiguous),
        (closed_initialization && protocol_if_declared, read),
        (
            writes.shadows("typing") || writes.shadows("typing_extensions"),
            if closed_initialization {
                &any_complete
            } else {
                &no_proven_modules
            },
        ),
        &mut evidence,
    );
    let source_call_candidates = if prepared.navigation && !uncertain && unambiguous_layout {
        call_navigation::collect(
            modules,
            &binders,
            &imports,
            (&resolved.targets, &ambiguous),
            &symbols.sites.calls,
            &mut evidence,
        )
    } else {
        Vec::new()
    };
    let placeholder_under_premise = constructs.support.placeholder_under_premise();
    let construct_capabilities = constructs.support.reply();
    Ok(Survey {
        source_call_candidates,
        excluded_sources: scope
            .excluded
            .into_iter()
            .map(|path| ExcludedSource {
                module: crate::names::scoped(&path, namespace, roots, minor).map(ModuleName::new),
                path,
            })
            .collect(),
        namespace_packages,
        targets: resolved.targets,
        files,
        imports,
        unknowns,
        coverage,
        evidence: evidence.into_values().collect(),
        #[cfg(test)]
        opaque_surface,
        unread_all,
        sole_binders,
        ambiguous,
        parsed: snapshot
            .inputs(|path, digest, selected| Input {
                path: path.to_owned(),
                digest: digest.to_owned(),
                role: Role::of_read(selected),
            })
            .into_iter()
            .filter(|input| {
                selected.contains(input.path.as_str())
                    || inspected_outside.contains(input.path.as_str())
            })
            .collect(),
        standard: archkeel_facts::standard::StandardFacts {
            any_annotation_under_premise,
            placeholder_under_premise: false,
        },
        symbols: symbols.records,
        calls: symbols.sites.calls,
        references: symbols.sites.references,
        direct_calls: symbols.sites.direct,
        constructed: symbols.constructed,
        signals: constructs.signals,
        construct_capabilities,
        placeholder_under_premise,
        constructs: constructs.records,
    })
}

struct Symbols {
    records: Vec<Record<SymbolFact>>,
    sites: declared::Sites,
    constructed: ConstructedCalls,
}

/// Build declarations and sites only for admitted modules (AD-518, AD-520).
fn declarations(
    (modules, binders, bounds): (&[Module], &[Binders], &[Bound]),
    imports: &[Record<ImportFact>],
    sets: (&HashSet<String>, &HashSet<String>),
    (writes, lazy_314, closed_namespace): (&class_writes::ClassWrites, bool, bool),
    evidence: &mut EvidenceMap,
) -> Symbols {
    let kinds = declared::project(modules, binders, bounds, |_, _| true);
    let mut found = Vec::new();
    let escapes = declared::scan_escapes(modules, imports);
    for (index, ((module, binders), bound)) in modules.iter().zip(binders).zip(bounds).enumerate() {
        // #1714: a class annotation reads the class namespace on 3.14, and `get_type_hints`
        // reads it for a string annotation on every version (AD-802).
        let late = lazy_314 || class_writes::future_annotations(&module.tree);
        let lazy = late.then_some(writes);
        let mut item = declared::records(module, binders, bound, lazy, (evidence, &kinds));
        item.index = index;
        found.push(item);
    }
    let context = declared::Context::collect(&found, imports, sets);
    let lazy = lazy_314.then_some(writes);
    declared::attach_shapes(&mut found, (modules, binders, bounds), imports, sets, lazy);
    let methods = declared::DirectMethods::for_survey(
        &found,
        (modules, &escapes),
        writes,
        imports,
        closed_namespace,
    );
    let mut sites = declared::Sites {
        calls: Vec::new(),
        references: Vec::new(),
        dead: HashSet::new(),
        direct: Vec::new(),
        constructed: Vec::new(),
    };
    for item in &found {
        let more = declared::site_records(
            (&modules[item.index], &binders[item.index]),
            item,
            (&context, &methods),
            evidence,
        );
        sites.calls.extend(more.calls);
        sites.references.extend(more.references);
        sites.dead.extend(more.dead);
        sites.direct.extend(more.direct);
        sites.constructed.extend(more.constructed);
    }
    let records = found.into_iter().flat_map(|item| item.records).collect();
    let constructed = ConstructedCalls {
        targets: declared::DirectMethods::targets(&methods),
        calls: std::mem::take(&mut sites.constructed),
    };
    Symbols {
        constructed,
        records,
        sites,
    }
}
