// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Traversal state and escape collector for the Python module-use visitor (AD-504, AD-566).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use archkeel_facts::data::GapEffect;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::vocab::RouteWithheld;
use archkeel_facts::{GapFact, Record};
use ruff_text_size::TextRange;

use super::super::binders::Binders;
use super::super::class_writes::ClassWrites;
use super::super::module_scopes::Scope;
use super::super::{statement, targets, uses_scan::Scan};
use super::proof::Origin;
use crate::module::{EvidenceMap, Module};

/// The attributes of a module that are its namespace.
pub(super) const NAMESPACE: [&str; 4] = ["__dict__", "__all__", "__setattr__", "__delattr__"];

/// The modules that escape and the written sites that expose their namespaces.
#[derive(Default)]
pub(crate) struct Escapes {
    pub(in crate::survey) modules: HashSet<String>,
    pub(in crate::survey) unmeasured: HashSet<String>,
    pub(super) sites: BTreeMap<(String, String, RouteWithheld), Affected>,
    pub(super) evidence: EvidenceMap,
}

pub(super) struct Site {
    pub(super) id: String,
    pub(super) span: Option<std::ops::Range<usize>>,
    pub(super) operation: Option<statement::AnchoredStatement>,
    /// What the site says about itself, when it is not a change of a module namespace.
    pub(super) own_state_reason: Option<String>,
}

pub(super) struct Affected {
    span: Option<std::ops::Range<usize>>,
    targets: BTreeSet<String>,
    pub(super) operation: Option<statement::AnchoredStatement>,
    own_state_reason: Option<String>,
    possible_cause: Option<&'static str>,
}

fn exposed_roots(targets: &BTreeSet<String>) -> String {
    targets
        .iter()
        .filter(|name| !crate::names::packages(name).any(|parent| targets.contains(parent)))
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

impl Escapes {
    pub(super) fn record(
        &mut self,
        source: &str,
        site: Site,
        kind: RouteWithheld,
        affected: Vec<String>,
    ) {
        self.record_with_cause(source, site, kind, affected, None);
    }

    pub(super) fn record_possible(
        &mut self,
        source: &str,
        site: Site,
        kind: RouteWithheld,
        affected: Vec<String>,
        cause: &'static str,
    ) {
        self.record_with_cause(source, site, kind, affected, Some(cause));
    }

    fn record_with_cause(
        &mut self,
        source: &str,
        site: Site,
        kind: RouteWithheld,
        affected: Vec<String>,
        possible_cause: Option<&'static str>,
    ) {
        self.modules.extend(affected.iter().cloned());
        let found = self
            .sites
            .entry((source.to_owned(), site.id, kind))
            .or_insert_with(|| Affected {
                span: site.span,
                targets: BTreeSet::new(),
                operation: site.operation,
                own_state_reason: site.own_state_reason,
                possible_cause,
            });
        found.targets.extend(affected);
    }

    pub(in crate::survey) fn gaps(
        self,
        covered: &HashMap<&str, Vec<std::ops::Range<usize>>>,
        evidence: &mut EvidenceMap,
        outside_caller: Option<&str>,
    ) -> Vec<Record<GapFact>> {
        let mut cited = self.evidence;
        self.sites
            .into_iter()
            .filter_map(|((source, id, kind), affected)| {
                let Affected {
                    span,
                    targets,
                    operation,
                    own_state_reason,
                    possible_cause,
                } = affected;
                // Outside files already emit `Withheld` gaps from `unmeasured` in outside.rs.
                if possible_cause.is_some() && outside_caller.is_some() {
                    return None;
                }
                let enclosed = span.is_some_and(|span| {
                    covered
                        .get(source.as_str())
                        .into_iter()
                        .flatten()
                        .any(|outer| outer.start <= span.start && outer.end >= span.end)
                });
                // Do not suppress a `possible_escape` gap: the enclosing loader gap does not name
                // the withheld module (#2988).
                if possible_cause.is_none()
                    && enclosed
                    && (kind != RouteWithheld::EscapedWrite || !targets.is_empty())
                {
                    return None;
                }
                if let Some(location) = cited.remove(&id) {
                    evidence.insert(id.clone(), location);
                }
                let (_, mut gap) = targets::site_gap(
                    kind.as_str(),
                    own_state_reason
                        .as_deref()
                        .unwrap_or("module namespace can change"),
                    &source,
                    &id,
                );
                if let Some(cause) = possible_cause {
                    gap.title.push_str(&format!(
                        "; possible escape via {cause} withholds module evidence; exposed: "
                    ));
                    gap.title.push_str(&exposed_roots(&targets));
                    gap.gap_site_mut().1.reason = Some(gap.title.clone());
                } else if matches!(
                    kind,
                    RouteWithheld::EscapedName | RouteWithheld::EscapedValue
                ) {
                    gap.title
                        .push_str("; the use hands on the module without locating a write");
                    gap.title.push_str("; exposed: ");
                    gap.title.push_str(&exposed_roots(&targets));
                    gap.gap_site_mut().1.reason = Some(gap.title.clone());
                }
                let (_, data) = gap.gap_site_mut();
                let location = evidence.get(&id);
                if let Some(location) = location {
                    data.file = Some(location.file.clone());
                    data.line = Some(location.line);
                }
                if let (Some(operation), Some(location)) = (operation, location) {
                    let (site_kind, site) = statement::namespace_site(
                        kind == RouteWithheld::EscapedWrite && outside_caller.is_none(),
                        &location.file,
                        outside_caller.unwrap_or(&source),
                        operation,
                        &targets,
                    );
                    data.runtime_site_kind = site.as_ref().map(|_| site_kind);
                    data.runtime_site = site;
                }
                data.own_state_write = own_state_reason.is_some()
                    && kind == RouteWithheld::EscapedWrite
                    && targets.is_empty()
                    && outside_caller.is_none();
                data.runtime_hazard = data.runtime_site.is_some();
                data.window_inventory_incomplete = data.runtime_site.is_none();
                data.effect = Some(
                    if kind == RouteWithheld::EscapedWrite && targets.is_empty() {
                        GapEffect::EveryModule
                    } else {
                        GapEffect::Symbols {
                            modules: targets.into_iter().map(ModuleName::new).collect(),
                        }
                    },
                );
                Some(gap)
            })
            .collect()
    }
}

pub(super) struct Uses<'s, 'm> {
    pub(super) module: &'m Module,
    pub(super) scan: &'s Scan<'m>,
    pub(super) names: &'s HashMap<&'m str, Vec<Origin<'m>>>,
    pub(super) loads: &'s HashMap<TextRange, String>,
    pub(super) binders: &'s Binders,
    pub(super) found: &'s mut Escapes,
    pub(super) statement: Option<TextRange>,
    pub(super) item: statement::ItemPath,
    pub(super) digests: statement::ItemDigests,
    pub(super) local: HashMap<String, Local>,
    pub(super) in_class: bool,
    pub(super) scopes: Vec<Scope>,
    pub(super) assignment_target: Option<TextRange>,
    /// The classes of the module level that satisfy `bounded_class`, in source order.
    pub(super) bounded_classes: HashSet<String>,
    /// The bounded classes whose construction `Class(...)` returns an instance that only the class
    /// body shapes (AD-3647).
    pub(super) constructible_classes: HashSet<String>,
    pub(super) class_writes: ClassWrites,
}

#[derive(PartialEq, Eq)]
pub(super) enum Local {
    Import,
}
