// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT
//! The import survey of one request (`collect.collect`, phase `imports`).
//! The `stable_bindings` of a file fact are `source._stable_direct_module_bindings` (`stable`).
use crate::discover;
use crate::module::{EvidenceMap, Module};
use crate::requirement::Prepared;
use archkeel_facts::data::OperationAnchor;
use archkeel_facts::envelope::{
    CollectionState, Coverage, Evidence, ExcludedSource, FileFact, Input, Role, Target,
};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::pyminor::PyMinor;
use archkeel_facts::request::PythonRequest;
use archkeel_facts::sections::SignalFact;
use archkeel_facts::{ConstructFact, GapFact, ImportFact, Record, SymbolFact};
use archkeel_source::SourceTree;
use binders::Binders;
use bound::Bound;
use declared::project_annotations::annotations;
use excluded::Excluded;
use parse_files::parse_unshadowed;
use std::collections::{HashMap, HashSet};
#[path = "hazards_annotation_forms.rs"]
mod annotation_forms;
mod attribute_writer;
pub(crate) mod binders;
pub(crate) mod bound;
pub(crate) mod bound_kind;
mod call_count;
mod call_navigation;
mod class_writes;
mod console;
mod constructs;
mod declared;
mod effects;
mod excluded;
mod external_loader;
mod failures;
mod globals_locals;
#[cfg(test)]
#[path = "../../tests/unit/survey/globals_read_tests.rs"]
mod globals_read_tests;
mod guard;
mod hazards;
mod hazards_names;
mod hazards_split;
mod http_routes;
mod imports;
mod layout;
mod literal;
mod module_names;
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
#[path = "../../tests/unit/survey/syspath_tests.rs"]
mod syspath_tests;
mod targets;
pub(crate) mod ty_navigation;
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
    pub symbols: Vec<Record<SymbolFact>>,
    pub calls: Vec<Record<archkeel_facts::CallFact>>,
    pub references: Vec<Record<archkeel_facts::ReferenceFact>>,
    pub direct_calls: Vec<archkeel_facts::envelope::DirectCall>,
    pub source_call_candidates: Vec<archkeel_facts::envelope::SourceCallCandidate>,
    pub source_call_coverage: CollectionState,
    pub process_launches: Vec<archkeel_facts::envelope::ProcessLaunch>,
    pub http_get_routes: Vec<archkeel_facts::envelope::HttpGetRoute>,
    pub constructs: Vec<Record<ConstructFact>>,
    pub signals: Vec<Record<SignalFact>>,
    pub construct_capabilities: Vec<(&'static str, &'static str)>,
}

#[expect(
    clippy::too_many_lines,
    reason = "the survey is one pipeline of passes; AD-520 adds the site pass to it"
)]
pub(crate) fn survey(prepared: &Prepared) -> Result<Survey, String> {
    let request: &PythonRequest = &prepared.request;
    let interpreter = &prepared.interpreter;
    let minor: PyMinor = interpreter.version.minor();
    let mut source_tree = SourceTree::new(&request.source.root);
    let namespace = &request.scope.namespace;
    let roots = &request.scope.roots;
    let exclude = request.excludes_test_sources();
    let excluded_paths = &prepared.excluded;
    let scope = discover::scope(
        &mut source_tree,
        roots,
        exclude,
        excluded_paths,
        request.resolver.code_index,
    );
    let naming = (namespace.as_str(), roots.as_slice());
    let mut parsed = parse_unshadowed(&mut source_tree, &scope, naming, minor);
    let project = layout::project_names(&scope.selected, namespace, roots, minor);
    let uncertain = request.resolver.import_roots_ambiguous;
    let found = layout::gaps(
        &mut parsed.modules,
        (&scope.selected, &scope.foreign, &scope.linked),
        naming,
        uncertain.then_some(prepared.manifest.as_str()),
    );
    let (module_names, directories) = module_uses::module_names(&parsed.modules);
    let mut namespace_packages: Vec<String> = directories
        .difference(&module_names)
        .map(|name| (*name).to_owned())
        .collect();
    namespace_packages.sort();
    let mut outside = outside::inspect(&mut source_tree, (roots, &scope.selected), excluded_paths);
    let settings = &request.resolver;
    let lazy_314 = crate::requirement::lazy_annotations(
        &mut source_tree,
        settings,
        minor.number(),
        &prepared.manifest,
    );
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
    let read = parsed.gaps.is_empty() && found.is_empty() && outside.unread.is_empty();
    let mut collected = imports::collect_all(input, &lookup, namespace, &mut evidence);
    let (literals, hazards) = hazards_split::split(input, &mut collected.written, &outside.shadows);
    let mut outside_imports = imports::collect_all(
        (&outside.modules, &outside.binders, &outside.bounds),
        &lookup,
        namespace,
        &mut EvidenceMap::new(),
    );
    let mut writes = class_writes::ClassWrites::scan(
        modules.iter().zip(&binders).zip(&collected.guards).chain(
            outside
                .modules
                .iter()
                .zip(&outside.binders)
                .zip(&outside_imports.guards),
        ),
        collected.records.iter().chain(&outside_imports.records),
        read && !uncertain,
    );
    outside.add_hazards(modules, &mut outside_imports.written);
    let (escapes, outside_escapes) = uses::escaped(
        (modules, &binders, &collected),
        (&outside.modules, &outside.binders, &outside_imports),
        &bounds,
        &lookup,
        read,
    );
    let outside_gaps = outside.escape_gaps(outside_escapes, &mut evidence);
    let mut written = outside.written;
    written.extend(escapes.modules.iter().cloned());
    let uses = module_uses::find(
        modules,
        lookup.scope_names(),
        &collected.guards,
        collected.whole_modules(),
    );
    collected.add_uses(
        input,
        &lookup,
        namespace,
        &mut evidence,
        &written,
        &uses.uses,
    );
    module_uses::unread_names(&mut collected.records, &uses);
    let calls = imports::literal_records(
        modules,
        &binders,
        namespace,
        &mut evidence,
        &literals,
        &lookup,
    );
    let imports = &mut collected.records;
    imports.extend(calls);
    imports.sort_by(|a, b| a.fact_id().as_str().cmp(b.fact_id().as_str()));
    routes::written(imports, input, &uses.overload_writes);
    let stdlib: HashSet<&str> = interpreter
        .stdlib_module_names
        .iter()
        .map(String::as_str)
        .collect();
    let unread_all = binders::unread_all(modules, &binders);
    let manifest = (read && !uncertain).then_some(prepared.manifest.as_str());
    let mut scripts = console::Bindings::read(&mut source_tree, manifest);
    let mut files = Vec::with_capacity(modules.len());
    for ((module, names), imports) in modules.iter().zip(&binders).zip(&collected.aliases) {
        let stable = stable::bindings(module, names, imports, minor);
        if !written.contains(&module.name) {
            scripts.bind(module, &stable);
        }
        files.push(stable::file_fact(module, names, stable, &mut evidence));
    }
    source_tree.measure_files(&mut files);
    let mut unknowns = parsed.gaps;
    if exclude {
        let excluded = Excluded::find(&mut source_tree, roots, namespace, minor, excluded_paths);
        unknowns.extend(excluded.gaps(imports, &lookup.bindings, scope.selected.is_empty()));
    }
    let resolved = targets::resolve(
        imports,
        &files,
        &stdlib,
        (&project, namespace.is_empty(), uncertain),
        &collected.ambiguous,
        ((modules, &bounds), &written, &mut evidence),
    );
    let coverage = (&outside.shadows, &mut writes, read && !uncertain);
    let files_read = (input, &written);
    let targets = &resolved.targets;
    let (plain, proof) = annotations(minor, targets, coverage, &collected, files_read);
    let mut symbols = declarations(
        input,
        plain,
        &collected,
        (targets, &written),
        (&writes, lazy_314, request.resolver.code_index),
        &mut evidence,
    );
    scripts.attach(&mut symbols.records);
    let imports = &collected.records;
    let mut sites = resolved.gaps;
    let mut covered = HashMap::<_, Vec<_>>::new();
    let mut hashes = statement::Hashes::default();
    let mut witnesses = statement::Witnesses::default();
    let local = (read && !outside.shadows.shadows("importlib") && !hazards.is_empty())
        .then(|| hazards_split::local_bindings(imports, targets, &outside_imports.records));
    for (index, site) in hazards {
        let module = &modules[index];
        if local.as_ref().is_some_and(|bindings| {
            hazards_split::local_binding(&site, module, &bounds[index], bindings)
        }) {
            continue;
        }
        let span = Module::span(
            site.statement
                .as_ref()
                .filter(|_| site.scope.named().is_some())
                .unwrap_or(&site.range),
        );
        let id = module.evidence(&mut evidence, &site.range);
        let exposed = hazards::exposed(modules, imports, (&module.name, &site.binding));
        let stated = hashes.of(index, module, site.statement, site.range);
        let (key, gap) = targets::hazard_gap(
            site,
            (index, module),
            (&id, exposed, stated),
            &mut witnesses,
        );
        if matches!(gap.payload(), archkeel_facts::GapFact::SourceResolutionGap(data)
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
        let (_, data) = gap.gap_site_mut();
        use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind};

        data.runtime_site = module.source_of(&range).and_then(|text| {
            let operation = statement::normalize(text);
            let anchor = OperationAnchor::of(&item, &operation)?;
            let effect = serde_json::to_string(&(operation, target)).ok()?;
            RuntimeSite::exact(&module.rel, &module.name, anchor, &effect)
        });
        data.runtime_hazard = data.runtime_site.is_some();
        data.runtime_site_kind = data
            .runtime_site
            .as_ref()
            .map(|_| RuntimeSiteKind::PythonRuntime);
        data.window_inventory_incomplete = data.runtime_site.is_none();
        sites.insert(key, gap);
    }
    unknowns.extend(found.into_iter().chain(outside::gaps(&outside.withheld)));
    unknowns.extend(outside.unread);
    unknowns.extend(outside_gaps);
    unknowns.extend(escapes.gaps(&covered, &mut evidence, None));
    unknowns.extend(sites.into_values());
    unknowns.extend(layout::problems(&source_tree.problems));
    let selected: HashSet<&str> = scope.selected.iter().map(String::as_str).collect();
    let mut resolution: HashSet<&str> = outside.modules.iter().map(|m| m.rel.as_str()).collect();
    resolution.insert(&prepared.manifest);
    let index = symbols.sites.index(&symbols.code);
    let count_context = call_count::Context::new(
        imports,
        targets,
        &collected.sole,
        &collected.ambiguous,
        &symbols.records,
        &index,
    );
    let mut coverage = Coverage::of(
        (parsed.files_read as usize, modules.len()),
        scope.selected.clone(),
        unknowns.clone(),
    );
    coverage.measures = Some(
        modules
            .iter()
            .zip(&binders)
            .map(|(module, binders)| {
                let mut row = call_count::count(module, binders, &count_context);
                (row.typing_positions, row.untyped_private_accesses) =
                    typing_count::count(module, binders);
                row
            })
            .collect(),
    );
    let constructs = constructs::collect(
        input,
        (&symbols.context, &proof),
        &collected,
        read,
        &outside.shadows,
        &mut evidence,
    );
    let (mut source_call_candidates, mut navigation_complete) = if prepared.navigation {
        call_navigation::collect(modules, &index, &symbols.records, &mut evidence)
    } else {
        (Vec::new(), false)
    };
    navigation_complete &= ty_navigation::merge(
        prepared,
        modules,
        &index,
        &symbols.records,
        &evidence,
        &mut source_call_candidates,
    );
    let http_get_routes = if prepared.navigation && read {
        http_routes::collect(
            modules,
            (imports, targets),
            &symbols.records,
            &written,
            &mut evidence,
        )
    } else {
        Vec::new()
    };
    let source_call_coverage = if !prepared.navigation {
        CollectionState::NotRequested
    } else if read && !uncertain && selected.len() == modules.len() && navigation_complete {
        CollectionState::Complete
    } else {
        CollectionState::Partial
    };
    symbols.records.extend(symbols.code.symbols);
    symbols.sites.calls.extend(symbols.code.sites.calls);
    Ok(Survey {
        source_call_candidates,
        source_call_coverage,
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
        imports: collected.records,
        unknowns,
        coverage,
        evidence: evidence.into_values().collect(),
        #[cfg(test)]
        opaque_surface: unread_all.union(&written).cloned().collect(),
        unread_all,
        sole_binders: collected.sole,
        ambiguous: collected.ambiguous,
        parsed: source_tree
            .inputs(|path, digest, source| {
                (selected.contains(path) || resolution.contains(path)).then(|| Input {
                    path: path.to_owned(),
                    digest: digest.to_owned(),
                    role: Role::of_read(source),
                })
            })
            .into_iter()
            .flatten()
            .collect(),
        symbols: symbols.records,
        calls: symbols.sites.calls,
        process_launches: symbols.sites.launches,
        http_get_routes,
        references: symbols.sites.references,
        direct_calls: symbols.sites.direct,
        signals: constructs.signals,
        construct_capabilities: constructs.support.reply(),
        constructs: constructs.records,
    })
}

struct Symbols<'a> {
    context: declared::Context<'a>,
    records: Vec<Record<SymbolFact>>,
    sites: declared::found::Sites,
    code: declared::found::CodeBodies,
}

/// Build declarations and sites only for admitted modules (AD-518, AD-520).
fn declarations<'a>(
    (modules, binders, bounds): (&'a [Module], &'a [Binders], &[Bound]),
    kinds: declared::Project,
    imports: &imports::Collected,
    (targets, written): (&[Target], &HashSet<String>),
    (writes, lazy_314, code_index): (&'a class_writes::ClassWrites, bool, bool),
    evidence: &mut EvidenceMap,
) -> Symbols<'a> {
    let pytest = code_index.then(|| declared::pytest::Imports::of(&imports.records, targets));
    let mut found = Vec::new();
    for (index, ((module, binders), bound)) in modules.iter().zip(binders).zip(bounds).enumerate() {
        let scan = (&mut *evidence, &kinds, pytest.as_ref());
        let mut item = declared::records(module, binders, bound, Some((writes, lazy_314)), scan);
        item.index = index;
        found.push(item);
    }
    let context = declared::Context::collect(
        (modules, binders),
        (&found, &kinds),
        imports,
        (targets, written),
        writes,
    );
    declared::classify_aliases(&mut found, &context, modules, bounds);
    let lazy = lazy_314.then_some(writes);
    declared::attach_shapes(&mut found, (modules, binders, bounds), imports, lazy);
    let mut sites = declared::found::Sites::default();
    let mut code = declared::found::CodeBodies::default();
    for item in &mut found {
        sites.extend(declared::site_records(
            (&modules[item.index], &binders[item.index]),
            &item.sources,
            item.code.as_mut(),
            &context,
            !written.contains(&modules[item.index].name),
            evidence,
        ));
        if let Some(bodies) = item.code.take() {
            code.sites.extend(bodies.sites);
            code.symbols.extend(bodies.symbols);
        }
    }
    Symbols {
        records: found.into_iter().flat_map(|item| item.records).collect(),
        sites,
        code,
        context,
    }
}
