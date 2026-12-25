// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! How far the evidence of an import names its target outside the project (#3088). A rule on such
//! a target needs this: an import that ends above the target does not show that it is unused.

use std::collections::BTreeSet;

use archkeel_facts::data::ImportData;
use archkeel_facts::envelope::{Facts, Target};
use archkeel_facts::profile_traits::{AnalysisCapabilities, TargetMarks};

use super::{resolution, Import, Resolved};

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
    /// Each written name of the built-in module that the import can load. `None` when the evidence
    /// does not state them and the language writes such a module in several forms.
    builtin: Option<Vec<String>>,
}

/// An import of a language with one written form of a built-in module: it has no other name.
impl Default for Naming {
    fn default() -> Self {
        Self {
            path: None,
            builtin: Some(Vec::new()),
        }
    }
}

impl Naming {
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

impl Import {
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
