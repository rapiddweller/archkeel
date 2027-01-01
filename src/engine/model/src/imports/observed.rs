// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! One observed import, its typed target and the names it exposes.
//!
//! How far the evidence of an import names its target outside the project (#3088). A rule on such
//! a target needs this: an import that ends above the target does not show that it is unused.

use std::collections::BTreeSet;

use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::profile_traits::{AnalysisCapabilities, TargetMarks};
use archkeel_facts::vocab::RouteWithheld;

use super::{publication::Published, resolution};
use crate::causes_interface::{HeldImport, InterfaceGap};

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
    pub(crate) naming: Naming,
}

/// The target of an import outside the project, as far as the evidence names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservedName<'a> {
    /// The evidence ends at this package or module. The source can use each part below it.
    Package(&'a str),
    /// The evidence names the whole path in a package.
    Path(&'a str),
    /// A built-in module. `Import::builtin_names` states its written names.
    Builtin,
}

/// What the import record states about a name outside the project, beside its typed target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Naming {
    /// The path of an import that a profile reads by its module, with the imported name.
    path: Option<String>,
    /// The module above the target that the import gives to the source (`import os.path` gives `os`).
    bound: Option<String>,
    /// Each written name of the built-in module that the import can load. `None` when the evidence
    /// does not state them and the language writes such a module in several forms.
    builtin: Option<Vec<String>>,
}

// No `Default`: each place that makes an import states what its evidence knows about other names.
impl Naming {
    /// The language of the import writes a built-in module in one form: there is no other name.
    pub(crate) fn one_form() -> Self {
        Self {
            path: None,
            bound: None,
            builtin: Some(Vec::new()),
        }
    }

    /// An import that a declaration supplies. The declaration states one name. A project file has no
    /// other name. For another target the other written forms are absent, not empty.
    pub(crate) fn declared(resolved: &Resolved, analysis: AnalysisCapabilities) -> Self {
        let known = *resolved == Resolved::Local || !analysis.several_builtin_forms;
        Self {
            builtin: known.then(Vec::new),
            ..Self::one_form()
        }
    }

    pub(crate) fn of(
        data: &ImportData,
        target: Option<&Target>,
        analysis: AnalysisCapabilities,
    ) -> Self {
        let typed = analysis.target_marks == TargetMarks::Typed;
        let outside = matches!(
            target,
            Some(Target::External { .. } | Target::Builtin { .. })
        );
        Self {
            path: (outside && !typed).then(|| path(data)),
            bound: (outside && !typed).then(|| bound_above(data)).flatten(),
            builtin: (data.builtin_names.clone())
                .or_else(|| (!analysis.several_builtin_forms).then(Vec::new)),
        }
    }
}

/// `from os import path` names `os.path`. A glob names nothing below its module.
fn path(data: &ImportData) -> String {
    let module = data.target_module.as_str();
    match data.symbol.as_deref() {
        None | Some("" | "*") => module.to_owned(),
        Some(symbol) => format!("{module}.{symbol}"),
    }
}

/// The module above the target that the import gives to the source. A reply that lost
/// `bound_module` still has the bound name, which can only add such a module.
fn bound_above(data: &ImportData) -> Option<String> {
    if data.symbol.is_some() {
        return None;
    }
    let stated = data.bound_module.as_ref().map(ModuleName::as_str);
    let bound = stated.or(data.binding.as_deref())?;
    let rest = data.target_module.as_str().strip_prefix(bound)?;
    rest.starts_with('.').then(|| bound.to_owned())
}

impl Import {
    /// Whether the written binding was resolved, when the producer reports it.
    pub fn written_binding(&self) -> Option<bool> {
        self.published.written_binding
    }

    /// Visibility of the imported name at the written entry, independent of the export list.
    pub fn symbol_public(&self) -> Option<bool> {
        self.published.symbol_public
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

    /// True when an import call names a module namespace (`import_call_names_namespace`).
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

    /// True when the collector saw an explicit type name with a resolved symbol.
    pub fn named_type_import(&self) -> bool {
        self.published.named_type_import && self.symbols_known && self.symbol.is_some()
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

    /// The target outside the project, as far as the evidence names it. `None` for a target in the
    /// scanned tree.
    pub fn observed_name(&self) -> Option<ObservedName<'_>> {
        match self.resolved() {
            Resolved::External(package) if package == self.target_module() => {
                Some(ObservedName::Package(package))
            }
            Resolved::External(_) => Some(ObservedName::Path(self.target_module())),
            Resolved::Builtin => Some(ObservedName::Builtin),
            Resolved::Local => self.naming.path.as_deref().map(ObservedName::Package),
        }
    }

    /// The module above the target that the import gives to the source: the source can use each part
    /// of it, although the import names only the target.
    pub fn bound_module(&self) -> Option<&str> {
        self.naming.bound.as_deref()
    }

    /// Each written name of the built-in module that the import can load, the canonical name
    /// first. An import that resolved to a package or a project file can have names too. `None`
    /// when the evidence does not state them: then no other name proves that the module is unused.
    pub fn builtin_names(&self) -> Option<&[String]> {
        self.naming.builtin.as_deref()
    }
}

/// The names under which the imports of a reply reach a built-in module: a rule can name each.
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
    let targets = resolution::targets(facts);
    let mut names = BTreeSet::new();
    for record in facts.sections.iter().flat_map(resolution::records) {
        let target = targets.get(record.fact_id().as_str()).copied();
        let Some(Target::Builtin { name, .. }) = target else {
            continue;
        };
        let naming = Naming::of(
            record.payload().data(),
            target,
            facts.analysis_capabilities(),
        );
        names.insert(name.clone());
        names.extend(naming.path);
        names.extend(naming.builtin.into_iter().flatten());
    }
    names.into_iter().collect()
}

#[cfg(test)]
#[path = "../../tests/unit/observed_name_tests.rs"]
mod tests;
