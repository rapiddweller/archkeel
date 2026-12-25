// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The declared reach of trojan horse sites (AD-664, AD-1052). A trojan horse is a place that can
//! load code the scan does not see; it is not a claim of malice. A contract names one site by form
//! or by name, and the prefixes that it may load or change. A declaration that matches its sites
//! with a valid reach is applied; each other one is a problem and applies nothing. It reads
//! collector metadata, not source code.
//!
//! AD-1480: a declaration with a `scope` is anchored by module, name or form, and scope; its `line`
//! is a hint. An edit above the site moves the line and the declaration still applies. Without a
//! `scope` the line must equal the line of the site, as before.

use std::collections::{BTreeMap, HashMap};

use archkeel_contract::TrojanHorseReach as Declaration;
use archkeel_facts::data::{GapEffect, TrojanHorseForm};
use archkeel_facts::envelope::{Facts, FileFact};
use archkeel_facts::ids::ModuleName;
use archkeel_facts::profile_traits::AnalysisCapabilities;
use archkeel_facts::reason::GapKind;
use archkeel_facts::vocab::SiteNamespace;

use crate::coverage::data_of;
use crate::door_match::{trojan_horse, TrojanHorse};
use crate::gap_class::EffectGap;
use crate::gaps::Window;
use crate::imports::{Import, Resolved};
use crate::ownership::in_scope;
use crate::settings::Settings;

#[path = "door_imports.rs"]
mod imports;
use imports::{declared, files_below, local_edges};

/// One applied declaration: the site, the gap and the reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The id of the declaration.
    pub id: String,
    /// Why the reach holds.
    pub rationale: String,
    /// The id of the gap of the trojan horse.
    pub gap: String,
    /// The module of the trojan horse.
    pub module: String,
    /// The form word of the trojan horse, or the name of the site.
    pub label: String,
    /// The form of the trojan horse; none for a site named by its name.
    pub form: Option<TrojanHorseForm>,
    /// The line of the trojan horse site.
    pub line: u32,
    /// The declared module prefixes that the trojan horse may import.
    pub loads: Vec<String>,
    /// The possible dependency edges that the declaration supplies, from the module of the site:
    /// the scanned target and the id of the declared import (AD-1057).
    pub edges: Vec<(String, String)>,
    /// The declared module prefixes whose names the trojan horse may change.
    pub changes: Vec<String>,
    /// The site runs user input under the premise `user_code_outside_product` (#2239).
    pub user_code: bool,
    /// The modules that reach the bound name and that `covers` names (AD-1056).
    pub covered: Vec<String>,
    /// What the gap still leaves unknown under the premise, or `None` for nothing.
    pub(crate) effect: Option<GapEffect>,
    pub(crate) stated: GapEffect,
}

impl Applied {
    /// What the declaration says the operation can change.
    pub fn stated_effect(&self) -> &GapEffect {
        &self.stated
    }

    /// `D-1 (pkg.mod:12 eval)`: the declaration and its site, for a reader.
    pub fn site(&self) -> String {
        format!("{} ({}:{} {})", self.id, self.module, self.line, self.label)
    }

    /// The form word of the trojan horse, or the name that the declaration gives the site.
    pub fn trojan_horse(&self) -> &str {
        match self.form {
            Some(form) => form.word(),
            None => &self.label,
        }
    }
}

/// Why one declaration is not applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrojanHorseProblem {
    /// No trojan horse of the reply has this site: it moved to another scope, changed its form or
    /// is gone. The text lists the sites of the module with this name or form (may be empty).
    Unmatched(String),
    /// More than one trojan horse has this site: their number.
    Ambiguous(usize),
    /// The site has more than one declaration: the ids of the others.
    Repeated(Vec<String>),
    /// The word names no form of a trojan horse.
    Form,
    /// An occurrence count does not identify an operation.
    LegacyCount,
    /// The record names a `scope` and no `statement`: a name in a scope does not show that the code
    /// of the site is the code that was reviewed (AD-1480).
    ScopeWithoutStatement,
    /// A `changes` prefix holds no module of the scan.
    ChangesOutside(String),
    /// A `loads` prefix lies in a top package of the scan and holds no module of it.
    LoadsNothing(String),
    /// These modules can reach the name that the site binds.
    Exported(Vec<String>),
    /// The gap covers this number of unresolved imports.
    Unresolved(usize),
    /// A user-code site whose call hands the names of the product to the code that it runs
    /// (#2239): the class of the names. The premise says the code changes no product module.
    UserCodeNamespace(SiteNamespace),
    /// A user-code site whose module changes the import system (`sys.modules`, a hook, a builtin):
    /// the premise says it does not (#2239).
    UserCodeImportState,
}

impl TrojanHorseProblem {
    /// The stable code of the problem, for its row.
    pub fn code(&self) -> GapKind {
        match self {
            TrojanHorseProblem::Unmatched(_) => GapKind::TrojanHorseReachUnmatched,
            TrojanHorseProblem::Ambiguous(_) => GapKind::TrojanHorseReachAmbiguous,
            TrojanHorseProblem::Repeated(_) => GapKind::TrojanHorseReachRepeated,
            TrojanHorseProblem::Form
            | TrojanHorseProblem::LegacyCount
            | TrojanHorseProblem::ScopeWithoutStatement
            | TrojanHorseProblem::ChangesOutside(_)
            | TrojanHorseProblem::LoadsNothing(_)
            | TrojanHorseProblem::Exported(_)
            | TrojanHorseProblem::UserCodeNamespace(_)
            | TrojanHorseProblem::UserCodeImportState
            | TrojanHorseProblem::Unresolved(_) => GapKind::TrojanHorseReachInvalid,
        }
    }

    /// What the problem is, for a reader.
    pub fn text(&self) -> String {
        match self {
            TrojanHorseProblem::Unmatched(near) => {
                let base = "matches no trojan horse of the scan: no site of the module has this name \
                     and scope (a `line` is only a hint when the declaration has a `scope`). A name \
                     is the text that the collector prints for the site (`importlib.util`, \
                     `pickle.loads`), not the name that an import binds (`iu`); the site can also \
                     have moved to another function or class, or be gone; the declaration is not \
                     applied";
                if near.is_empty() {
                    base.to_owned()
                } else {
                    format!("{base}. The module has: {near}")
                }
            }
            TrojanHorseProblem::Ambiguous(n) => format!("matches {n} trojan horses; name one site by its scope and line; the declaration is not applied"),
            TrojanHorseProblem::Repeated(o) => format!("names a trojan horse that {} also name; the declarations of the trojan horse are not applied", o.join(", ")),
            TrojanHorseProblem::Form => format!(
                "names no form of a trojan horse; the forms are {}; the declaration is not applied",
                TrojanHorseForm::ALL.map(TrojanHorseForm::word).join(", ")
            ),
            TrojanHorseProblem::LegacyCount => "uses `count`, which cannot identify an operation; \
                the declaration is not applied. Remove this record. Use a written dependency or \
                leave the window open. For a uniquely witnessed operation, use one entry in \
                `declarations.window_patterns` (schema 3.25.0 or later) when the run can verify \
                an independent human approval"
                .to_owned(),
            TrojanHorseProblem::ScopeWithoutStatement => "names a `scope` and no `statement`: a name in a scope does not show that the code of the site is the code that was reviewed. Add the `statement` hash that the collector prints for the site (an unmatched record lists it), or drop the `scope` and name the site by its `line`; the declaration is not applied".to_owned(),
            TrojanHorseProblem::ChangesOutside(prefix) => format!(
                "changes {prefix}, which holds no module of the scan; a change outside the \
                 scan can change any import; the declaration is not applied"
            ),
            TrojanHorseProblem::Exported(importers) => format!(
                "binds the trojan horse to a name that {} import, so the trojan horse runs outside its module; \
                 the declaration is not applied",
                importers.join(", ")
            ),
            TrojanHorseProblem::Unresolved(n) => format!("names a trojan horse whose gap covers {n} imports that the scan cannot resolve; a declared reach does not resolve them; the declaration is not applied"),
            TrojanHorseProblem::LoadsNothing(p) => format!("loads {p}, which lies in the project and holds no module of the scan; the declaration is not applied"),
            TrojanHorseProblem::UserCodeNamespace(class) => format!(
                "states user code, but the call hands {} to the code that it runs; the premise \
                 user_code_outside_product says that the code changes no product module; the \
                 declaration is not applied",
                match class {
                    SiteNamespace::Default => "the names of its caller",
                    _ => "the names of the product",
                }
            ),
            TrojanHorseProblem::UserCodeImportState => "states user code, but its module changes the import system (sys.modules, a hook or a \
                 builtin); the premise user_code_outside_product says that no code changes it; the \
                 declaration is not applied"
                .to_owned(),
        }
    }
}

/// The declarations of a run, matched to the trojan horses of its reply.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrojanHorses {
    applied: Vec<Applied>,
    problems: Vec<(usize, String, TrojanHorseProblem)>,
    imports: Vec<Import>,
}

impl TrojanHorses {
    /// Assemble the reach assignments and rejected declarations selected by eval.
    pub fn from_decisions(
        decisions: impl IntoIterator<Item = (Applied, Vec<Import>)>,
        mut problems: Vec<(usize, String, TrojanHorseProblem)>,
    ) -> Self {
        let (applied, imports): (Vec<_>, Vec<_>) = decisions.into_iter().unzip();
        let mut imports: Vec<_> = imports.into_iter().flatten().collect();
        problems.sort_by_key(|(index, _, _)| *index);
        problems.dedup_by_key(|(index, _, _)| *index);
        imports.sort_by(|a, b| a.id.cmp(&b.id));
        imports.dedup_by(|a, b| a.id == b.id);
        Self {
            applied,
            imports,
            problems,
        }
    }

    /// Each applied declaration, in contract order.
    pub fn applied(&self) -> &[Applied] {
        &self.applied
    }

    /// Each declaration that is not applied: its index, its id and the problem.
    pub fn problems(&self) -> &[(usize, String, TrojanHorseProblem)] {
        &self.problems
    }

    /// The declared imports of the applied declarations.
    pub(crate) fn take_imports(&mut self) -> Vec<Import> {
        std::mem::take(&mut self.imports)
    }

    /// The applied declaration of the gap `id`, if any.
    pub(crate) fn of_gap(&self, id: &str) -> Option<&Applied> {
        self.applied.iter().find(|applied| applied.gap == id)
    }
}

/// The gaps with an effect under the applied declarations: a declared gap keeps what its premise
/// leaves unknown, and leaves the list when that is nothing.
pub(crate) fn narrowed(
    trojan_horses: &TrojanHorses,
    gaps: Vec<EffectGap>,
    windows: &BTreeMap<String, Window>,
) -> Vec<EffectGap> {
    gaps.into_iter()
        .filter_map(|gap| match trojan_horses.of_gap(&gap.id) {
            None => Some(gap),
            Some(_) if windows.contains_key(&gap.id) => Some(gap),
            Some(applied) => applied
                .effect
                .clone()
                .map(|effect| EffectGap { id: gap.id, effect }),
        })
        .collect()
}

/// Observed sites and relations that can support or contradict a reach declaration.
pub struct ReachEvidence<'f> {
    /// Each site measured by the collector.
    pub sites: Vec<TrojanHorse<'f>>,
    /// The number of unresolved imports related to each gap.
    pub unresolved: HashMap<&'f str, usize>,
    /// The modules where an operation changes the import system.
    pub import_state: std::collections::HashSet<&'f str>,
    facts: &'f Facts,
    files: HashMap<&'f str, &'f FileFact>,
}

impl<'f> ReachEvidence<'f> {
    /// Relate observed sites, scopes, and imports within one collected reply.
    pub fn of(facts: &'f Facts) -> Self {
        Self {
            sites: facts
                .coverage
                .gaps
                .iter()
                .filter_map(trojan_horse)
                .collect(),
            unresolved: crate::imports::covered(facts),
            import_state: facts
                .coverage
                .gaps
                .iter()
                .map(|gap| data_of(gap.payload()))
                .filter(|data| data.import_system)
                .filter_map(|data| data.module.as_ref().map(ModuleName::as_str))
                .collect(),
            facts,
            files: facts
                .files
                .iter()
                .map(|file| (file.module.as_str(), file))
                .collect(),
        }
    }

    /// Modules whose observed imports or source references reach the site's binding.
    pub fn importers(&self, site: &TrojanHorse<'_>) -> Vec<String> {
        site.binding.map_or_else(Vec::new, |binding| {
            crate::imports::importers(self.facts, (site.module, binding), site.exposed)
        })
    }

    /// Assign the declaration's explicit paths to observed modules and declared imports.
    pub fn assign(
        &self,
        declaration: &Declaration,
        site: &TrojanHorse<'_>,
        settings: &Settings,
        covered: Vec<String>,
    ) -> Result<(Applied, Vec<Import>), TrojanHorseProblem> {
        let (mut assigned, imports) = apply(
            declaration,
            site,
            &self.files,
            (settings, self.facts.analysis_capabilities()),
        )?;
        assigned.covered = covered;
        Ok((assigned, imports))
    }
}

/// The applied declaration and its declared imports, or the problem of its reach.
fn apply(
    declaration: &Declaration,
    horse: &TrojanHorse<'_>,
    files: &HashMap<&str, &FileFact>,
    (settings, analysis): (&Settings, AnalysisCapabilities),
) -> Result<(Applied, Vec<Import>), TrojanHorseProblem> {
    let mut changed = Vec::new();
    for prefix in declaration.changes() {
        let names = files_below(files, prefix.as_text());
        if names.is_empty() {
            return Err(TrojanHorseProblem::ChangesOutside(
                prefix.as_text().to_owned(),
            ));
        }
        changed.extend(names.into_iter().map(ModuleName::new));
    }
    changed.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    changed.dedup();
    let source = files
        .get(horse.module)
        .map_or("", |file| file.package.as_str());
    let edge = |target, package, resolved| {
        let ends = (source, target, package);
        declared(declaration, horse, ends, resolved, analysis)
    };
    let mut imports = Vec::new();
    for prefix in declaration.loads().iter().flatten() {
        let prefix = prefix.as_text();
        let names = files_below(files, prefix);
        let top = prefix.split('.').next().unwrap_or(prefix);
        if names.is_empty() {
            let inside = files.keys().any(|module| in_scope(module, top));
            if inside {
                return Err(TrojanHorseProblem::LoadsNothing(prefix.to_owned()));
            }
            let resolved = if settings.standard(top) {
                Resolved::Builtin
            } else {
                Resolved::External(top.to_owned())
            };
            imports.push(edge(prefix, top, resolved));
        }
        for name in names.into_iter().filter(|name| *name != horse.module) {
            let package = files.get(name).map_or("", |file| file.package.as_str());
            imports.push(edge(name, package, Resolved::Local));
        }
    }
    let site = Some(declaration.trojan_horse().clone()).filter(|word| !String::is_empty(word));
    let site = site.or_else(|| Option::clone(declaration.site_name()));
    let applied = Applied {
        id: declaration.id().as_text().to_owned(),
        rationale: declaration.rationale().to_owned(),
        gap: horse.gap.to_owned(),
        module: horse.module.to_owned(),
        form: horse.form,
        label: site.unwrap_or_default(),
        line: horse.line,
        loads: declaration
            .loads()
            .iter()
            .flatten()
            .map(|p| p.as_text().to_owned())
            .collect(),
        edges: local_edges(&imports),
        changes: declaration
            .changes()
            .iter()
            .map(|p| p.as_text().to_owned())
            .collect(),
        effect: (!changed.is_empty()).then_some(GapEffect::Modules { modules: changed }),
        user_code: *declaration.user_code(),
        covered: Vec::new(),
        stated: horse.effect.clone(),
    };
    Ok((applied, imports))
}

#[cfg(test)]
#[path = "../tests/unit/trojan_horse_reach_tests.rs"]
mod tests;
