// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The imports of a reply, split as the reference engine splits them (slice S2).
//! A covered import keeps its route for the audit without adding a second coverage failure.
//!
//! Admission accepts a reply only when each import has exactly one typed target, so each
//! import record has its target here.
//!
//! A macro body is not an import of the edges, the cycles or the ranks (AD-349). It stays as a
//! row of its own (`MacroBody`): the fan counts of the modules read it (`count_macro_bodies`).

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::profile_traits::TargetMarks;
use archkeel_facts::ImportFact;

#[path = "import_resolution.rs"]
mod resolution;
pub(crate) use resolution::covered;
use resolution::{evidence, records, resolution_sites};

mod observed;
mod publication;
pub(crate) use observed::{builtins, Naming};
pub use observed::{Import, ObservedName, Resolved};
pub(crate) use publication::Published;

/// An observed import and the unique owner at each end.
#[derive(Clone, Copy, Debug)]
pub struct OwnedImport<'m> {
    /// The observed import.
    pub import: &'m Import,
    /// The component of the importing module.
    pub source: &'m archkeel_contract::Component,
    /// The component of the imported module.
    pub target: &'m archkeel_contract::Component,
}

/// The source and target module of a resolved macro body (`split_imports` templates).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MacroBody {
    pub(crate) source_module: String,
    pub(crate) target_module: String,
}

impl MacroBody {
    /// The module that holds the macro body.
    pub(crate) fn source_module(&self) -> &str {
        &self.source_module
    }

    /// The module that the macro body names.
    pub(crate) fn target_module(&self) -> &str {
        &self.target_module
    }
}

/// The imports of a reply, split.
#[derive(Debug, Default)]
pub(crate) struct Split {
    /// The resolved imports that are not macro bodies, in the order of the reply.
    pub(crate) imports: Vec<Import>,
    pub(crate) fixed_runtime_loads: Vec<FixedRuntimeLoad>,
    /// The resolved macro bodies, in the order of the reply.
    pub(crate) macro_bodies: Vec<MacroBody>,
    /// The unresolved imports that no collector gap names (each is a coverage failure).
    pub(crate) unknown: Vec<UnresolvedImport>,
    pub(crate) covered: HashMap<String, Vec<UnresolvedImport>>,
    /// The names that the records of the reply bind or declare.
    pub(crate) names: Names,
}

/// One fixed runtime load, whether or not its target resolves to a graph edge.
#[derive(Clone, Debug)]
pub struct FixedRuntimeLoad {
    /// The import fact that records the fixed target.
    pub import_fact_id: String,
    /// The module with the call.
    pub source: String,
    /// The resolved module name or the literal specifier when no module resolves.
    pub target: String,
    /// The evidence of the call.
    pub evidence: Vec<String>,
}

/// The names of a reply that the `target_symbol` judgement reads.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names {
    /// Each name that a record binds under another name (`use a::Profile as Lang`), in any
    /// record of the reply: a macro body and an unresolved import too (AD-668).
    renamed: HashSet<String>,
    /// The module and name of each module-level symbol (AD-1048).
    pub(crate) declared: HashMap<String, HashMap<String, archkeel_contract::VisibilityKind>>,
}

impl Names {
    /// The names of another part of a joined system.
    pub(crate) fn extend(&mut self, other: Names) {
        self.renamed.extend(other.renamed);
        self.declared.extend(other.declared);
    }

    /// True when a record binds `symbol` under another name (AD-668).
    pub(crate) fn renamed(&self, symbol: &str) -> bool {
        self.renamed.contains(symbol)
    }
}

fn record_unresolved(
    found: &mut Split,
    record: &archkeel_facts::Record<ImportFact>,
    sites: &[resolution::Site<'_>],
    named: &HashSet<(Option<&str>, Vec<&str>)>,
) {
    let data = record.payload().data();
    let source = data.source_module.as_str();
    let site = (Some(source), evidence(record));
    let covered = sites.iter().find(|gap| gap.covers(source, &site.1));
    let imports = match covered {
        Some(gap) => found.covered.entry(gap.id.to_owned()).or_default(),
        None if named.contains(&site) => return,
        None => &mut found.unknown,
    };
    imports.push(UnresolvedImport {
        id: record.fact_id().as_str().to_owned(),
        source: source.to_owned(),
        target: data.target_module.as_str().to_owned(),
        evidence: site.1.into_iter().map(str::to_owned).collect(),
    });
}

/// Classify unresolved imports before macro bodies. Only applied declarations exclude gaps.
pub(crate) fn split<'a>(
    facts: &Facts,
    marks: TargetMarks,
    declared: impl Iterator<Item = &'a str> + Clone,
) -> Split {
    let targets = resolution::targets(facts);
    let mut sites = resolution_sites(facts);
    sites.retain(|site| !declared.clone().any(|id| id == site.id));
    let named = resolution::named(&sites);
    // A profile without marks reads every resolved target by its module (AD-450).
    let typed = marks == TargetMarks::Typed;
    let analysis = facts.analysis_capabilities();
    let mut found = Split::default();
    for record in facts.sections.iter().flat_map(records) {
        let data = record.payload().data();
        if data.fixed_runtime_load {
            found.fixed_runtime_loads.push(FixedRuntimeLoad {
                import_fact_id: record.fact_id().as_str().to_owned(),
                source: data.source_module.as_str().to_owned(),
                target: data.target_module.as_str().to_owned(),
                evidence: sorted(evidence(record)),
            });
        }
        if let (Some(symbol), Some(binding)) = (&data.symbol, &data.binding) {
            if symbol != binding {
                found.names.renamed.insert(symbol.clone());
            }
        }
        let resolved = match targets.get(record.fact_id().as_str()) {
            Some(Target::Unresolved { .. }) => {
                record_unresolved(&mut found, record, &sites, &named);
                continue;
            }
            _ if matches!(record.payload(), ImportFact::MacroBody(_)) => {
                found.macro_bodies.push(MacroBody {
                    source_module: data.source_module.as_str().to_owned(),
                    target_module: data.target_module.as_str().to_owned(),
                });
                continue;
            }
            Some(Target::External { package, .. }) if typed => {
                Resolved::External(package.as_str().into())
            }
            Some(Target::Builtin { .. }) if typed => Resolved::Builtin,
            Some(Target::External { .. } | Target::Builtin { .. }) => Resolved::Local,
            Some(Target::Local { .. }) | None => Resolved::Local,
        };
        found.imports.push(Import {
            origin_part: None,
            id: record.fact_id().as_str().to_owned(),
            declared: false,
            source_module: data.source_module.as_str().to_owned(),
            target_module: data.target_module.as_str().to_owned(),
            source_package: data.source_package.as_str().to_owned(),
            target_package: data.target_package.as_str().to_owned(),
            under_type_checking: data.under_type_checking,
            symbol: data.symbol.clone(),
            symbols_known: data.symbols_known,
            inferred_receiver: data.inferred_receiver,
            call_form: matches!(record.payload(), ImportFact::DynamicImport(_)),
            call_by_name: matches!(record.payload(), ImportFact::DynamicImport(_))
                && data.specifier.is_none(),
            unbound_type: matches!(record.payload(), ImportFact::ImportType(_))
                && data.binding.is_none(),
            selected_impl: matches!(record.payload(), ImportFact::SelectedImpl(_)),
            reexport: matches!(record.payload(), ImportFact::Reexport(_)) || data.reexport,
            published: Published::of(record.payload(), analysis),
            relative: data.relative_level != 0,
            naming: Naming::of(
                data,
                targets.get(record.fact_id().as_str()).copied(),
                analysis,
            ),
            resolved,
            evidence: sorted(evidence(record)),
        });
    }
    found
}

/// The modules that can reach the name `binding` that the module `module` binds: those that
/// import the name or all names of the module, and the `exposed` modules that the collector
/// found (an attribute or a text of that name). Sorted and distinct (AD-664, AD-1052).
pub(crate) fn importers(
    facts: &Facts,
    (module, binding): (&str, &str),
    exposed: &[String],
) -> Vec<String> {
    let mut found: Vec<String> = exposed.to_vec();
    found.extend(
        facts
            .sections
            .iter()
            .flat_map(records)
            .map(|record| record.payload().data())
            .filter(|data| {
                data.source_module.as_str() != module
                    && data.target_module.as_str() == module
                    && matches!(data.symbol.as_deref(), Some(name) if name == binding || name == "*")
            })
            .map(|data| data.source_module.as_str().to_owned()),
    );
    found.sort_unstable();
    found.dedup();
    found
}

/// The evidence ids sorted, as `classified` sorts the `evidence_ids` of a row. The site of a
/// gap keeps the order of the reply, as `derived_unresolved_imports` compares it.
fn sorted(mut ids: Vec<&str>) -> Vec<String> {
    ids.sort_unstable();
    ids.into_iter().map(str::to_owned).collect()
}

/// The referring site of an unresolved import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnresolvedImport {
    /// The identity of the import record.
    pub id: String,
    /// The module that refers to the target.
    pub source: String,
    /// The target named by the import.
    pub target: String,
    /// The evidence IDs of the import.
    pub evidence: Vec<String>,
}

#[cfg(test)]
#[path = "../tests/unit/imports_effect_tests.rs"]
mod effect_tests;
