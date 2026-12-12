// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The imports of a reply, split as the reference engine splits them (slice S2).
//!
//! Reference engine: `check/evaluation/imports.py` `split_imports` (an unresolved import and a
//! macro body leave the imports), `check/evaluation/evaluate.py` `evaluate_source` (the external
//! package and the builtin mark of a resolved import) and `ir/import_gaps.py`
//! `derived_unresolved_imports` (an unresolved import whose site no collector gap names).
//!
//! The store accepts a reply only when each import has exactly one typed target, so each
//! import record has its target here.
//!
//! A macro body is not an import of the edges, the cycles or the ranks (AD-349). It stays as a
//! row of its own (`MacroBody`): the fan counts of the modules read it (`count_macro_bodies`).

use std::collections::{HashMap, HashSet};

use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::profile_traits::TargetMarks;
use archkeel_facts::vocab::RouteWithheld;
use archkeel_facts::ImportFact;

use crate::causes_interface::{HeldImport, InterfaceGap};

#[path = "import_resolution.rs"]
mod resolution;
pub(crate) use resolution::covered;
use resolution::{evidence, records, resolution_sites};

/// What the typed target of a resolved import is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// A module of the scanned tree.
    Local,
    /// An external package: its name.
    External(String),
    /// A part of the platform of the language.
    Builtin,
}

mod publication;
pub(crate) use publication::Published;

/// One resolved import that is not a macro body: the input of the edges and the rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub(crate) id: String,
    pub(crate) origin_part: Option<String>,
    pub(crate) declared: bool,
    pub(crate) source_module: String,
    pub(crate) target_module: String,
    pub(crate) source_package: String,
    pub(crate) target_package: String,
    pub(crate) under_type_checking: bool,
    pub(crate) symbol: Option<String>,
    pub(crate) symbols_known: bool,
    pub(crate) inferred_receiver: bool,
    pub(crate) call_form: bool,
    pub(crate) published: Published,
    pub(crate) relative: bool,
    pub(crate) resolved: Resolved,
    pub(crate) evidence: Vec<String>,
    pub(crate) call_by_name: bool,
    pub(crate) unbound_type: bool,
    pub(crate) selected_impl: bool,
    /// A re-export (`pub use`): the module publishes the names of its target (AD-1136).
    pub(crate) reexport: bool,
}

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

impl Import {
    /// Whether the written binding was resolved, when the producer reports it.
    pub fn written_binding(&self) -> Option<bool> {
        self.published.written_binding
    }

    /// Whether the written binding is exposed, when the producer reports it.
    pub fn written_exposure(&self) -> Option<bool> {
        self.published.written_exposure
    }

    /// Whether a unique binding is called, indexed or used as a receiver.
    pub fn binding_operation(&self) -> Option<bool> {
        self.published.binding_operation
    }
    /// The original import and evidence for a held binding.
    pub fn held_binding(&self, gap: InterfaceGap, name: Option<&str>) -> HeldImport {
        HeldImport {
            gap,
            source: self.source_module().to_owned(),
            target: self.target_module().to_owned(),
            name: name.map(str::to_owned),
            cause: self.route_withheld().0.cloned(),
            written_cause: None,
            site_id: None,
            evidence: self.evidence().to_vec(),
        }
    }

    /// The explicit part that supplied this import, when known.
    pub fn origin_part(&self) -> Option<&str> {
        self.origin_part.as_deref()
    }

    /// The id of the import record.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The module that imports.
    pub fn source_module(&self) -> &str {
        &self.source_module
    }

    /// The module that the import names.
    pub fn target_module(&self) -> &str {
        &self.target_module
    }

    /// The package of the source module.
    pub fn source_package(&self) -> &str {
        &self.source_package
    }

    /// The package of the target module.
    pub fn target_package(&self) -> &str {
        &self.target_package
    }

    /// True when only a type check reads the import.
    pub fn under_type_checking(&self) -> bool {
        self.under_type_checking
    }

    /// True for a relative import: it resolves inside the scanned tree.
    /// The imported name, or `None` for a whole-module import.
    pub fn symbol(&self) -> Option<&str> {
        self.symbol.as_deref()
    }

    /// True when the collector knows each name that the import uses.
    /// A call-form import is a call, not a statement (`importlib.import_module("m")`, `import("m")`):
    /// it may run, or not, and it proves no use of a name of the target (AD-514, AD-536).
    pub fn call_form(&self) -> bool {
        self.call_form
    }

    /// True when a TypeScript import call names a module namespace.
    pub fn module_namespace(&self) -> bool {
        self.published.module_namespace
    }

    /// True for a call-form import whose module the collector read as a name, with no specifier
    /// string of the source (`importlib.import_module("m")`). Release 4.0.1 reads only the import
    /// statements of that collector, so its UML target compare does not count this call. A call
    /// with a specifier (`import("./m")`) is a counted import there (AD-536).
    pub fn call_by_name(&self) -> bool {
        self.call_by_name
    }

    /// True for an import in type position with no bound name (`import("m").T`, `typeof
    /// import("m")`): it proves no use of a name of the target, like a call (AD-514, AD-536).
    pub fn unbound_type(&self) -> bool {
        self.unbound_type
    }

    /// True for an edge that the compiler selected: a call that runs an impl of the target module (AD-1136).
    /// It proves a dependency on the module and names no symbol, so it adds no name to the interface.
    pub fn selected_impl(&self) -> bool {
        self.selected_impl
    }

    /// True when the source writes the name: no inferred receiver and no impl that the compiler selected. A rule
    /// that counts source names only reads such imports (AD-924, AD-1136).
    pub fn written_name(&self) -> bool {
        !self.inferred_receiver && !self.selected_impl
    }

    /// True when the collector read the imported names, so a use of a name can be judged.
    pub fn symbols_known(&self) -> bool {
        self.symbols_known
    }

    /// The publication names whose route the collector records.
    pub fn reexport_chain(&self) -> &[String] {
        &self.published.chain
    }

    /// False when the route of an item has no proven end. An unread hop can follow the recorded
    /// hops, including when the record has no hops (AD-604).
    pub fn route_complete(&self) -> bool {
        self.published.complete
    }

    /// The blocked cause and the public names of its route, when recorded (#2086).
    pub fn route_withheld(&self) -> (Option<&(RouteWithheld, Option<String>)>, &[String]) {
        (self.published.withheld.as_ref(), &self.published.hops)
    }

    /// The import names an item through an unresolved route.
    pub fn incomplete_item_route(&self) -> bool {
        self.symbol().is_some_and(|name| name != "*") && !self.route_complete()
    }

    /// The name that the record publishes outside the package of its module, when it is a
    /// re-export that does (`*` for a glob; AD-608).
    pub fn published_as(&self) -> Option<&str> {
        self.published.outside.as_deref()
    }

    /// True when the record names a module of another crate of the workspace by that crate's
    /// name, as a binary target names its library (AD-622).
    pub fn other_crate(&self) -> bool {
        self.published.other_crate
    }

    /// The import declares a re-export of its target.
    pub fn is_reexport(&self) -> bool {
        self.reexport
    }

    /// True for a relative import, which names its target by position and not by name.
    pub fn relative(&self) -> bool {
        self.relative
    }

    /// The typed target.
    pub fn resolved(&self) -> &Resolved {
        &self.resolved
    }

    /// The evidence ids of the import record, sorted.
    pub fn evidence(&self) -> &[String] {
        &self.evidence
    }

    /// True for a possible dependency supplied by the contract, not by the collector.
    pub fn declared(&self) -> bool {
        self.declared
    }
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
    pub(crate) declared: HashSet<(String, String)>,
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

    /// True when a module-level symbol of this name lies in a module that `of_target` accepts.
    pub(crate) fn declared(&self, of_target: impl Fn(&str) -> bool, symbol: &str) -> bool {
        self.declared
            .iter()
            .any(|(module, name)| name == symbol && of_target(module))
    }
}

pub(crate) fn builtins(
    facts: &Facts,
    settings: &crate::settings::Settings,
    imports: &[Import],
) -> Vec<String> {
    if facts.analysis_capabilities().written_sites_required {
        return imports
            .iter()
            .filter_map(|import| match import.resolved() {
                Resolved::External(krate) if settings.standard(krate) => Some(krate.clone()),
                _ => None,
            })
            .collect();
    }
    facts
        .imports
        .iter()
        .filter_map(|target| match target {
            Target::Builtin { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// Split the imports of a reply. An unresolved import leaves first, then a macro body, as
/// `split_imports` checks them.
pub(crate) fn split(facts: &Facts, marks: TargetMarks, declared: impl Fn(&str) -> bool) -> Split {
    let targets: HashMap<&str, &Target> = facts
        .imports
        .iter()
        .map(|target| (target.import_id().as_str(), target))
        .collect();
    let mut sites = resolution_sites(facts);
    sites.retain(|site| !declared(site.id));
    let named: HashSet<(Option<&str>, Vec<&str>)> = sites
        .iter()
        .filter(|site| site.effect.is_none())
        .map(|site| (site.module, site.evidence.clone()))
        .collect();
    // A profile without marks reads every resolved target by its module (AD-450).
    let typed = marks == TargetMarks::Typed;
    let analysis = facts.analysis_capabilities();
    let mut found = Split::default();
    for record in facts.sections.iter().flat_map(records) {
        let data = record.data.data();
        if data.fixed_runtime_load {
            found.fixed_runtime_loads.push(FixedRuntimeLoad {
                import_fact_id: record.id.as_str().to_owned(),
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
        let resolved = match targets.get(record.id.as_str()) {
            Some(Target::Unresolved { .. }) => {
                let source = data.source_module.as_str();
                let site = (Some(source), evidence(record));
                let covered = sites.iter().any(|gap| gap.covers(source, &site.1));
                found
                    .unknown
                    .extend(
                        (!named.contains(&site) && !covered).then(|| UnresolvedImport {
                            id: record.id.as_str().to_owned(),
                            source: source.to_owned(),
                            target: data.target_module.as_str().to_owned(),
                            evidence: site.1.into_iter().map(str::to_owned).collect(),
                        }),
                    );
                continue;
            }
            _ if matches!(record.data, ImportFact::MacroBody(_)) => {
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
            id: record.id.as_str().to_owned(),
            declared: false,
            source_module: data.source_module.as_str().to_owned(),
            target_module: data.target_module.as_str().to_owned(),
            source_package: data.source_package.as_str().to_owned(),
            target_package: data.target_package.as_str().to_owned(),
            under_type_checking: data.under_type_checking,
            symbol: data.symbol.clone(),
            symbols_known: data.symbols_known,
            inferred_receiver: data.inferred_receiver,
            call_form: matches!(record.data, ImportFact::DynamicImport(_)),
            call_by_name: matches!(record.data, ImportFact::DynamicImport(_))
                && data.specifier.is_none(),
            unbound_type: matches!(record.data, ImportFact::ImportType(_))
                && data.binding.is_none(),
            selected_impl: matches!(record.data, ImportFact::SelectedImpl(_)),
            reexport: matches!(record.data, ImportFact::Reexport(_)) || data.reexport,
            published: Published::of(&record.data, analysis),
            relative: data.relative_level != 0,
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
            .flat_map(|section| match section {
                archkeel_facts::Section::Imports(records) => records.as_slice(),
                _ => &[],
            })
            .map(|record| record.data.data())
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

/// The referring site of an unresolved import that no coverage gap names.
#[derive(Clone, Debug)]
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
#[path = "imports_effect_tests.rs"]
mod effect_tests;
