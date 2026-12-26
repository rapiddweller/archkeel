// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The target of each import and the gaps of the import sites (AD-450).
//!
//! The first part of the target decides, as for a bare TypeScript specifier. The first part of
//! the namespace is the project: its target is a selected module, else the import is unresolved
//! and a gap names it. A standard name is builtin. Each other name is an external package.
//! A site whose edge the survey cannot know is a gap too: a star import of a project module,
//! a `from pkg import name` that can give an attribute or a module, and a relative import above
//! the top package. An ambiguous import also cites the writes that can change its package.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::GapData;
use archkeel_facts::envelope::{FileFact, Target};
use archkeel_facts::vocab::ResolutionDimension;
use archkeel_facts::{GapFact, ImportFact, Record};

use super::binders::first_part;
use super::effects::{self, AMBIGUOUS, AMBIGUOUS_ROOTS, BEYOND_TOP, NOT_FOUND, STAR, UNLISTED};
use crate::names::importable_path;

/// The prefix of the target of a relative import that `resolve_name` refuses (`imports.rs`).
const UNRESOLVED: &str = "<unresolved:";
/// The reason of an import that meets a link whose target the Git inventory does not list (D2).
const LINK_NOT_LISTED: &str = "no file in the Git inventory matches (missing, or ignored by Git)";

/// The typed targets, in the order of the imports, and the gaps of the sites, by id.
pub(super) struct Resolved {
    pub targets: Vec<Target>,
    pub gaps: BTreeMap<String, Record<GapFact>>,
}

/// A gap of one import site: the source module and the evidence of the import (AD-450).
pub(super) fn site_gap(
    kind: &str,
    detail: &str,
    module: &str,
    evidence: &str,
) -> (String, Record<GapFact>) {
    let reason = format!("{kind}: {detail}");
    let mut data = GapData::at(&reason, module);
    data.resolution_dimension = Some(ResolutionDimension::Imports);
    // AD-564: what the site leaves unknown. The id of the record does not read it.
    data.effect = effects::of(kind, module);
    let gap = GapFact::SourceResolutionGap(data);
    Record::unknown_gap(&reason, Some(evidence), module, gap)
}

/// The gap of a hazard site of `module` with the evidence `id`. Each site states its name, its
/// line, its scope and the name that it binds, so a contract can declare its reach by name
/// (AD-664, AD-1052). A site of a trojan horse form states the form too. `exposed` lists the modules
/// that can reach the bound name. The id of the gap does not read the trojan horse.
pub(super) fn hazard_gap(
    site: super::hazards::Site,
    (index, module): (usize, &crate::module::Module),
    (id, exposed, statement): (&str, Vec<String>, Option<String>),
    witnesses: &mut super::statement::Witnesses,
) -> (String, Record<GapFact>) {
    use archkeel_facts::data::{RuntimeSiteKind, TrojanHorseForm};

    let (key, mut gap) = site_gap(site.kind, &site.detail, &module.name, id);
    let (_, data) = gap.gap_site_mut();
    if site.kind == super::failures::UNREADABLE {
        data.file = Some(module.rel.clone());
        data.line = Some(module.location(&site.range).line);
        data.window_inventory_incomplete = true;
        return (key, gap);
    }
    data.runtime_hazard = true;
    data.namespace = site.namespace;
    data.import_system = site.kind == super::hazards_names::IMPORT_SYSTEM;
    let kind = if data.import_system {
        RuntimeSiteKind::PythonImportSystem
    } else if matches!(
        site.trojan_horse,
        Some(TrojanHorseForm::Loader | TrojanHorseForm::DunderImport)
    ) {
        RuntimeSiteKind::DynamicImport
    } else {
        RuntimeSiteKind::PythonRuntime
    };
    // Share the enclosing statement digest across sites. The witness also names the
    // observed effect so unrelated hazards in the statement do not share an identity.
    let witness = site
        .statement
        .filter(|range| range.contains_range(site.range))
        .and_then(|range| {
            let caller = site.scope.named().unwrap_or(&module.name);
            witnesses.of(
                index,
                module,
                range,
                (site.scope.item(), caller),
                (site.kind, &site.detail, site.binding.as_deref()),
                site.receiver_rebound,
            )
        });
    if let Some(runtime_site) = witness {
        data.runtime_site = Some(runtime_site);
        data.runtime_site_kind = Some(kind);
        data.file = Some(module.rel.clone());
        data.line = Some(module.location(&site.range).line);
    } else {
        data.runtime_hazard = false;
        data.window_inventory_incomplete = true;
    }
    data.trojan_horse = Some(archkeel_facts::data::TrojanHorseSite {
        form: site.trojan_horse,
        site_name: Some(site.detail),
        line: u32::try_from(module.location(&site.range).line).unwrap_or(0),
        // A site that the walk did not scope is named by its line only (AD-1480).
        line_only: site.scope.named().is_none(),
        scope: site
            .scope
            .named()
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned),
        statement,
        binding: site.binding,
        exposed_to: exposed,
    });
    (key, gap)
}

/// The trojan horse of a site that has a name and no line. It states no scope, and has no line to
/// name it by: no declaration applies (AD-1480).
fn unlocated(name: &str) -> archkeel_facts::data::TrojanHorseSite {
    archkeel_facts::data::TrojanHorseSite {
        form: None,
        site_name: Some(name.to_owned()),
        line: 0,
        line_only: true,
        scope: None,
        statement: None,
        binding: None,
        exposed_to: Vec::new(),
    }
}

/// Attribute writes in the package and modules that its written imports reach.
fn write_evidence<'a>(
    anchor: Option<&'a str>,
    modules: &HashMap<&str, (&crate::module::Module, &super::bound::Bound)>,
    reached: &HashMap<&str, Vec<&'a str>>,
    written: &HashSet<String>,
    evidence: &mut crate::module::EvidenceMap,
) -> Vec<archkeel_facts::ids::EvidenceId> {
    let Some(anchor) = anchor.filter(|name| written.contains(*name)) else {
        return Vec::new();
    };
    let mut pending = vec![anchor];
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name) {
            continue;
        }
        if let Some((module, bound)) = modules.get(name) {
            for range in &bound.foreign_writes {
                let site = module.evidence(evidence, range);
                found.push(archkeel_facts::ids::EvidenceId::new(site));
            }
            pending.extend(reached.get(name).into_iter().flatten());
        }
    }
    found
}

/// The top-level names of the links whose target the Git inventory does not list (case B,
/// #3013), each with its link. Only a link in the repository root or in a scan root counts: the
/// directories of `RootShadows`. A name counts up to its first dot, so a link to a package, a
/// source or a compiled module is each found.
pub(super) fn unlisted_names(
    unlisted: &BTreeSet<String>,
    roots: &[String],
) -> BTreeMap<String, String> {
    let roots: HashSet<&str> = roots
        .iter()
        .map(|root| root.trim_start_matches("./").trim_end_matches('/'))
        .collect();
    unlisted
        .iter()
        .filter_map(|link| {
            let (directory, name) = link.rsplit_once('/').unwrap_or(("", link));
            let top = directory.is_empty() || roots.contains(directory);
            let name = name.split_once('.').map_or(name, |(module, _)| module);
            (top && !name.is_empty()).then(|| (name.to_owned(), link.clone()))
        })
        .collect()
}

/// `collect._import_targets` with the classification of AD-450, and the gaps of the sites.
pub(super) fn resolve(
    imports: &[Record<ImportFact>],
    files: &[FileFact],
    stdlib: &HashSet<&str>,
    (project, unlisted, root_relative, uncertain): (
        &HashSet<String>,
        &BTreeMap<String, String>,
        bool,
        bool,
    ),
    ambiguous: &HashSet<String>,
    ((modules, bounds), written, evidence_map): (
        (&[crate::module::Module], &[super::bound::Bound]),
        &HashSet<String>,
        &mut crate::module::EvidenceMap,
    ),
) -> Resolved {
    let by_module: HashMap<&str, &str> = files
        .iter()
        .filter(|file| {
            !root_relative || importable_path(String::as_str(&file.rel_path), file.module.as_str())
        })
        .map(|file| (file.module.as_str(), String::as_str(&file.rel_path)))
        .collect();
    // Of two modules with one name, the first one counts.
    let mut sources = HashMap::new();
    for (module, bound) in modules.iter().zip(bounds) {
        sources
            .entry(module.name.as_str())
            .or_insert((module, bound));
    }
    let mut reached: HashMap<&str, Vec<&str>> = HashMap::new();
    for import in imports {
        let data = import.payload().data();
        let targets = reached.entry(data.source_module.as_str()).or_default();
        targets.push(data.target_module.as_str());
    }
    let mut found = Resolved {
        targets: Vec::with_capacity(imports.len()),
        gaps: BTreeMap::new(),
    };
    for import in imports {
        let data = import.payload().data();
        let import_id = import.fact_id().clone();
        let module = data.target_module.as_str();
        let source = data.source_module.as_str();
        let evidence = import.evidence_ids.first().map_or("", |id| id.as_str());
        let symbol = data.symbol.as_deref();
        let anchor = if symbol.is_some() {
            Some(module)
        } else {
            module.rsplit_once('.').map(|(parent, _)| parent)
        };
        let mut gap = |kind: &str, detail: &str| {
            let (id, mut record) = site_gap(kind, detail, source, evidence);
            if kind == AMBIGUOUS {
                let (_, data) = record.gap_site_mut();
                // No line: the name of the submodule is the key of the site (AD-1052).
                data.trojan_horse = Some(unlocated(detail));
                let mut writes = write_evidence(anchor, &sources, &reached, written, evidence_map);
                writes.append(&mut record.evidence_ids);
                record.evidence_ids = writes;
            }
            found.gaps.insert(id, record);
        };
        if ambiguous.contains(import.fact_id().as_str()) {
            // The record names the package and the symbol, or the submodule (`imports.rs`).
            let name = symbol.map_or_else(|| module.to_owned(), |name| format!("{module}.{name}"));
            gap(AMBIGUOUS, &name);
        }
        let in_project = project.contains(first_part(module));
        if in_project && symbol == Some("*") {
            gap(STAR, module);
        }
        let unresolved = |reason: &str| Target::Unresolved {
            import_id: import_id.clone(),
            specifier: module.to_owned(),
            reason: reason.to_owned(),
        };
        let target = if module.starts_with(UNRESOLVED) {
            gap(BEYOND_TOP, module);
            unresolved("relative import above the top package")
        } else if let Some(link) = unlisted.get(first_part(module)) {
            // Python can find the target first, so the lookup stops here: no later root decides.
            gap(UNLISTED, &format!("{module}: {link}: {LINK_NOT_LISTED}"));
            unresolved(LINK_NOT_LISTED)
        } else if uncertain && (in_project || !stdlib.contains(first_part(module))) {
            gap(AMBIGUOUS_ROOTS, module);
            unresolved("runtime Python import roots are ambiguous")
        } else if in_project {
            match by_module.get(module) {
                Some(file) => Target::Local {
                    import_id,
                    module: data.target_module.clone(),
                    file: (*file).to_owned(),
                    runtime_file: None,
                    declaration_file: None,
                },
                None => {
                    gap(NOT_FOUND, module);
                    unresolved("module source not found")
                }
            }
        } else if stdlib.contains(first_part(module)) {
            Target::Builtin {
                import_id,
                name: module.to_owned(),
            }
        } else {
            Target::External {
                import_id,
                package: data.target_package.clone(),
            }
        };
        found.targets.push(target);
    }
    found
}

#[cfg(test)]
#[path = "../../tests/unit/survey/targets_tests.rs"]
pub(crate) mod tests;
