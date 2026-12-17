// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The facts of one request: a module for each file of a module tree, an import record for each
//! path that names another crate, and an UNKNOWN record for each place that the scan cannot read.
//!
//! Compiler receipts extend the module tree with written sites for each verified configuration.

use std::collections::{BTreeMap, BTreeSet};

use crate::type_reach::Announced;
use archkeel_facts::envelope::Provenance;
use archkeel_facts::request::RustRequest;
use archkeel_source::SourceTree;

use crate::builder::Builder;
use crate::crates::{discover, unproven_members, Workspace, WorkspaceMembers};
use crate::manifest::ident;
use crate::modules::index;
use crate::registry::Registry;
use crate::reply::Collected;
use crate::source::{read_text, walk as list_files};
use crate::test_scope::NO_PRODUCTION_SOURCE;
use crate::toml;
use crate::tree::{walk_sources, Module, Walked};
use archkeel_facts::type_reach::{CompilerReceipts, FactsRefusal};
use archkeel_facts::Record;
use archkeel_source::paths::{dirname, join, within};

/// Collect one request with the workspace and compiler evidence supplied by collect.
pub(crate) fn collect(
    request: &RustRequest,
    provenance: Provenance,
    receipts: Option<Result<&CompilerReceipts, &FactsRefusal>>,
    members: Option<Result<WorkspaceMembers, String>>,
    analysis: &[crate::type_reach::VerifiedAnalysis],
) -> Collected {
    collect_with(request, provenance, members, |source, files| {
        crate::type_reach::announced(
            receipts,
            analysis,
            (request.excludes_test_sources(), request.resolver.code_index),
            source,
            files,
        )
    })
}

struct Listed {
    source: SourceTree,
    builder: Builder,
    scope: Vec<String>,
    files: Vec<String>,
}

pub(crate) fn collect_with(
    request: &RustRequest,
    provenance: Provenance,
    mut members: Option<Result<WorkspaceMembers, String>>,
    announce: impl FnOnce(&mut SourceTree, &[String]) -> Announced,
) -> Collected {
    let Listed {
        mut source,
        mut builder,
        scope,
        files: mut listed,
    } = list(request);
    if request.resolver.code_index {
        if let Some(Ok(members)) = &mut members {
            crate::test_scope::include_code_manifests(&mut listed, members);
        }
    }
    let (files, foreign, mut test_features) =
        workspace_files(listed.clone(), &mut source, &mut builder, members);
    let overrides = crate::registry_overrides::configs(&mut source);
    let mut workspace = discover(&mut source, &files, &request.scope.namespace);
    for krate in &mut workspace.crates {
        Registry::withhold(&mut krate.registry, &overrides);
    }
    // AD-774: a proof that rests on the identity in `Cargo.lock` is stated with the verdict.
    builder.lock_premise = workspace
        .crates
        .iter()
        .any(|krate| krate.registry.has_packages());
    let (walked, announced) = walk_with_evidence(
        request,
        &mut source,
        &workspace,
        listed,
        &mut test_features,
        announce,
    );
    builder.facts_missing = missing_facts(&announced);
    let (unavailable, host_target) = load_facts(announced, &mut builder);
    hold_foreign_edges(&workspace, &walked.modules, &foreign, &mut builder);
    let modules: BTreeMap<&str, &str> = walked
        .modules
        .iter()
        .map(|module| (module.rel.as_str(), module.module.as_str()))
        .collect();
    for problem in source.problems.clone() {
        builder.gap(&problem, None, "");
    }
    for problem in &workspace.problems {
        builder.problem(problem, &modules);
    }
    let modules_index = index(&workspace, &walked.modules);
    let builder_ref: &mut Builder = &mut builder;
    // A source file in no module tree was not examined: no door rule over this scan can PASS.
    let orphans: Vec<String> = rust_sources(&files, &walked)
        .into_iter()
        .filter(|rel| !walked.is_excluded(rel) && !walked.claimed.contains(rel))
        .collect();
    for module in &walked.modules {
        builder_ref.module(&workspace, &modules_index, module, &walked.modules);
    }
    if request.resolver.code_index {
        builder_ref.code_index_calls(&walked.modules);
    }
    let (mut written_sites, mut platform) =
        builder_ref.written_sites(&modules_index, &walked.modules, &orphans, &test_features);
    written_sites.complete &= !workspace.unlisted_root;
    if !written_sites.complete {
        platform = crate::builder::PlatformSites::default();
    }
    for module in &walked.modules {
        builder_ref.concerns(
            &workspace,
            &modules_index,
            module,
            &walked.modules,
            &platform,
        );
    }
    if request.resolver.code_index {
        if let Some(inputs) =
            crate::analyzer::Inputs::selected(request, &workspace, &walked.modules)
        {
            builder_ref.analyzer_navigation(&inputs, &mut source);
        }
    }
    record_walk_problems(&walked, &platform.excluded, &modules, builder_ref);
    builder_ref.macro_calls(&workspace, &modules_index, &walked.modules, &written_sites);
    builder_ref.check_extracted(&walked.modules);
    if !request.resolver.code_index {
        builder_ref.calls(&workspace, &walked.modules);
    }
    let taken: BTreeSet<&str> = modules.values().copied().collect();
    builder_ref.declare_dependencies(&workspace, &request.scope.namespace, &taken, &mut source);
    let selected = selected_sources(&files, &walked, &mut builder);
    // Free index maps and workspace before `finish` drops `walked` and materializes gaps (#1942).
    drop(modules_index);
    drop(taken);
    drop(modules);
    drop(workspace);
    if let Some(why) = unavailable {
        let gap = Record::compiler_facts_refusal(&why);
        builder.gaps.insert(gap.fact_id().as_str().to_owned(), gap);
    }
    let mut collected = builder.finish(request, provenance, scope, selected, walked, source);
    collected.host_target = host_target.filter(|_| written_sites.complete);
    collected.written_sites = Some(written_sites);
    collected
}

fn walk_with_evidence(
    request: &RustRequest,
    source: &mut SourceTree,
    workspace: &Workspace,
    mut listed: Vec<String>,
    test_features: &mut BTreeMap<String, BTreeSet<String>>,
    announce: impl FnOnce(&mut SourceTree, &[String]) -> Announced,
) -> (Walked, Announced) {
    // Navigation needs the additional files claimed by the walk. It never narrows feature scope.
    if request.resolver.code_index {
        test_features.clear();
        let walked = walk_sources(source, workspace, false, true, &BTreeMap::new());
        listed.extend(walked.claimed.iter().cloned());
        listed.sort();
        listed.dedup();
        return (walked, announce(source, &listed));
    }
    // Only the debug receipts checked against this source tree can authorize syntax exclusions.
    let announced = announce(source, &listed);
    if !request.excludes_test_sources()
        || !matches!(&announced, Some(Ok((facts, _))) if !facts.is_empty())
    {
        test_features.clear();
    }
    let walked = walk_sources(
        source,
        workspace,
        request.excludes_test_sources(),
        false,
        test_features,
    );
    (walked, announced)
}

fn selected_sources(files: &[String], walked: &Walked, builder: &mut Builder) -> Vec<String> {
    let mut selected = rust_sources(files, walked);
    let listed_rust = !selected.is_empty();
    selected.retain(|rel| !walked.is_excluded(rel));
    if listed_rust && selected.is_empty() {
        builder.gap(NO_PRODUCTION_SOURCE, None, "");
    }
    for rel in selected.iter().filter(|rel| !walked.claimed.contains(*rel)) {
        let reason = format!("Source file is in no module tree: {rel}");
        builder.gap(&reason, None, "");
    }
    selected.extend(builder.manifests.iter().cloned());
    selected.sort();
    selected
}

/// Keep module load problems unless the exact declaration is outside the verified host scope.
fn record_walk_problems(
    walked: &Walked,
    excluded: &BTreeSet<(String, i64, i64)>,
    modules: &BTreeMap<&str, &str>,
    builder: &mut Builder,
) {
    for (at, problem) in walked.problems.iter().enumerate() {
        let outside = walked
            .missing_modules
            .get(&at)
            .is_some_and(|site| excluded.contains(&(problem.file.clone(), site.line, site.column)));
        if !outside {
            builder.problem(problem, modules);
        }
    }
}

/// The typed reason why a scan has no compiler facts: none were announced, or the check failed.
fn missing_facts(announced: &Announced) -> Option<archkeel_facts::door::Unavailability> {
    match announced {
        None => Some(archkeel_facts::door::Unavailability::NotConfigured),
        Some(Err(why)) => Some(archkeel_facts::door::Unavailability::of(why)),
        Some(Ok(_)) => None,
    }
}

/// AD-1047: the type-reach facts of the producer, or the cause why a scan that asked for them has none.
/// A failed check keeps every gap and says why; it never falls back to the old reach in silence.
fn load_facts(
    announced: Announced,
    builder: &mut Builder,
) -> (Option<FactsRefusal>, Option<String>) {
    match announced {
        None => (None, None),
        Some(Ok((facts, host_target))) => {
            builder.type_reach = facts;
            (None, Some(host_target))
        }
        Some(Err(why)) => (Some(why), None),
    }
}

/// The Rust files that the scan reads. A `path` attribute can load a file that the walk did not
/// list (below its depth limit): it is still read, so the selection holds it.
fn rust_sources(files: &[String], walked: &Walked) -> Vec<String> {
    let mut selected: Vec<String> = files
        .iter()
        .chain(&walked.claimed)
        .filter(|f| f.ends_with(".rs"))
        .cloned()
        .collect();
    selected.sort();
    selected.dedup();
    selected
}

/// The scope labels and all the files below the roots.
fn list(request: &RustRequest) -> Listed {
    let mut source = SourceTree::new(&request.source.root);
    let mut builder = Builder::with_exclude_tests(
        request.excludes_test_sources() && !request.resolver.code_index,
    );
    let mut scope = Vec::new();
    let mut files = Vec::new();
    for root in &request.scope.roots {
        let root = root.trim_end_matches('/');
        if source.is_dir(root) {
            scope.push(format!("{root}/**"));
            let (listed, deep) = list_files(&mut source, root);
            files.extend(listed);
            for directory in deep {
                let reason = format!("Directory is deeper than the walk reads, so its files are not scanned: {directory}");
                builder.gap(&reason, None, "");
            }
        } else {
            scope.push(root.to_owned());
            builder.gap(&format!("Scan root is not a directory: {root}"), None, "");
        }
    }
    files.sort();
    files.dedup();
    Listed {
        source,
        builder,
        scope,
        files,
    }
}

/// What the scan does not read: the package names of the crates that it dropped, and the member crates (by directory)
/// that Cargo says have a path dependency on a crate that is no member.
struct Foreign {
    names: BTreeSet<String>,
    held: BTreeSet<String>,
}

impl Foreign {
    fn none() -> Foreign {
        Foreign {
            names: BTreeSet::new(),
            held: BTreeSet::new(),
        }
    }
}

/// A member that depends on a foreign crate may reach other members through it: the files of the foreign crate are
/// not read, so the edges of that member are unknown (#1989).
fn hold_foreign_edges(
    workspace: &Workspace,
    modules: &[Module],
    foreign: &Foreign,
    builder: &mut Builder,
) {
    for (index, krate) in workspace.crates.iter().enumerate() {
        // `declared` keeps each entry: `dependencies` joins two keys that differ only by `-` and `_`.
        let named = krate
            .manifest
            .scoped_dependencies(builder.exclude_tests)
            .map(|entry| ident(&entry.package))
            .find(|package| foreign.names.contains(package));
        // Cargo names a path dependency that is no member, also one outside every scan root.
        let outside = foreign
            .held
            .contains(&krate.dir)
            .then(|| "a path dependency".to_owned());
        let (Some(package), Some(root)) = (
            named.or(outside),
            krate.primary.as_ref().or(krate.roots.first()),
        ) else {
            continue;
        };
        let sources = modules
            .iter()
            .filter(|m| m.crate_index == index)
            .map(|m| m.module.as_str())
            .collect::<Vec<_>>();
        let reason = format!("The crate {} depends on {package}, a crate that is no workspace member: the edges that pass through it are not read", krate.ident);
        builder.edges_gap((&reason, &root.module), &sources, None);
    }
}

/// `files` without the files below a crate that is no workspace member. A crate whose membership is not decided
/// stays in the list and adds a gap.
fn workspace_files(
    files: Vec<String>,
    source: &mut SourceTree,
    builder: &mut Builder,
    members: Option<Result<WorkspaceMembers, String>>,
) -> (Vec<String>, Foreign, BTreeMap<String, BTreeSet<String>>) {
    let WorkspaceMembers {
        roots,
        dirs,
        names,
        held,
        test_features,
        ..
    } = match members {
        None => return (files, Foreign::none(), BTreeMap::new()),
        Some(Err(why)) => {
            // Without `cargo metadata` the manifests prove a membership only for the plain layouts.
            let dirs = package_dirs(&files, source);
            let unproven =
                unproven_members(source, &dirs.iter().map(String::as_str).collect::<Vec<_>>());
            if !unproven.is_empty() {
                let reason = format!("The Cargo workspace members are unavailable: {why}. The manifests do not prove that {} is a member: every crate below the scan roots is read as workspace code.", unproven.join(", "));
                builder.gap(&reason, None, "");
            }
            return (files, Foreign::none(), BTreeMap::new());
        }
        Some(Ok(listed)) => listed,
    };
    let mut foreign: BTreeMap<&str, String> = BTreeMap::new();
    // The member names come from Cargo: a path that the scan lists differently (a symlinked scan root) cannot hide one.
    let mut member_names: BTreeSet<String> = names.iter().map(|n| ident(n)).collect();
    let mut kept: BTreeSet<&str> = BTreeSet::new();
    for file in files
        .iter()
        .filter(|f| *f == "Cargo.toml" || f.ends_with("/Cargo.toml"))
    {
        let Some(name) = package_name(source, file) else {
            continue;
        };
        let dir = dirname(file);
        if name.is_empty() {
            // The manifest cannot be read: `discover` names the reason, and the crate stays in the scan.
            kept.insert(dir);
            continue;
        }
        if !roots.iter().any(|root| within(root, dir)) {
            let reason = format!("Whether the crate {file} is a workspace member is not decided: its scan root has no Cargo.toml");
            builder.gap(&reason, None, "");
            kept.insert(dir);
        } else if dirs.contains(dir) {
            member_names.insert(ident(&name));
            kept.insert(dir);
        } else {
            foreign.insert(dir, name);
        }
    }
    // A dependency is read by its normalized package name, so a foreign crate with the name of a member would be
    // read as the member.
    for (dir, name) in foreign
        .iter()
        .filter(|(_, n)| member_names.contains(&ident(n)))
    {
        let reason = format!("The crate {dir} is no workspace member and has the package name {name} of a member: a dependency on that name is read as the member");
        builder.gap(&reason, None, "");
    }
    // A file belongs to its nearest crate: a member below a foreign crate stays. A foreign crate inside the directory
    // of a member loses only its manifest: Cargo can still build the member targets there, and the files that no module
    // tree claims add their own gap.
    let nested: BTreeSet<&str> = foreign
        .keys()
        .copied()
        .filter(|dir| inside_member(dir, &kept))
        .collect();
    let names: BTreeSet<String> = foreign.values().map(|name| ident(name)).collect();
    let kept_files = files
        .iter()
        .filter(|file| {
            let mut dir = dirname(file);
            loop {
                if foreign.contains_key(dir) {
                    return nested.contains(dir) && join(dir, "Cargo.toml") != **file;
                }
                if kept.contains(dir) || dir.is_empty() {
                    return true;
                }
                dir = dirname(dir);
            }
        })
        .cloned()
        .collect();
    (kept_files, Foreign { names, held }, test_features)
}

/// Whether a directory above `dir` is a member crate.
fn inside_member(dir: &str, kept: &BTreeSet<&str>) -> bool {
    let mut up = dir;
    while !up.is_empty() {
        up = dirname(up);
        if kept.contains(up) {
            return true;
        }
    }
    false
}

/// The package name of a manifest. `None` for a virtual workspace manifest, which is no crate. A manifest that
/// cannot be read counts as a crate with no name: the discovery of the crates says why it cannot be read.
fn package_name(source: &mut SourceTree, file: &str) -> Option<String> {
    let table = read_text(source, file)
        .ok()
        .and_then(|text| toml::parse(&text).ok());
    let Some(table) = table else {
        return Some(String::new());
    };
    let package: &toml::Value = table.get("package")?;
    let fields: &toml::Table = package.table()?;
    let name: &toml::Value = fields.get("name")?;
    Some(name.text()?.to_owned())
}

/// The directory of each package manifest in `files`.
fn package_dirs(files: &[String], source: &mut SourceTree) -> Vec<String> {
    let manifests = files
        .iter()
        .filter(|f| *f == "Cargo.toml" || f.ends_with("/Cargo.toml"));
    manifests
        .filter(|file| package_name(source, file).is_some())
        .map(|file| dirname(file).to_owned())
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/collect_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "../tests/unit/collect_reach_tests.rs"]
mod reach_tests;
