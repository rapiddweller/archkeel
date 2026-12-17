// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Applicable approvals for the measured windows of one model.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::window_patterns::{
    OperationWitness, ReviewScope, ReviewedSite, WindowCause, WindowClass, WindowKind,
    WindowPattern,
};
use archkeel_contract::DecidedBy;
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind, RuntimeWitness};
use archkeel_model::{Model, Window, WindowComponent};
use serde::Serialize;

use crate::{WindowDecision, WindowReviews};

/// Why an approval candidate does not apply to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalRejection {
    /// More than one operation shares the observed content key.
    AmbiguousOperation,
    /// The observed effect does not match the reviewed effect.
    WitnessChanged,
    /// The class inventory is incomplete.
    IncompleteInventory,
    /// A site was added, removed or replaced.
    ClassChanged,
    /// The current contract text does not match the recorded review.
    DigestChanged,
    /// No trusted evidence establishes an eligible independent human approval.
    HumanAuthorizationMissing,
}

/// An approval candidate that eval did not apply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub struct RejectedApproval {
    /// The approval declaration ID.
    pub approval_id: String,
    /// The reason that the approval cannot apply.
    pub reason: ApprovalRejection,
}

/// Approval decisions and rejected candidates of one model.
#[derive(Default)]
pub struct WindowApprovals {
    pub(crate) external_users: crate::premises::ExternalUsers,
    classes: Vec<ClassDraft>,
    deltas: BTreeMap<String, ClassDelta>,
    applied: BTreeMap<String, WindowDecision>,
    rejected: BTreeMap<String, Vec<RejectedApproval>>,
}

type Key<'a> = (WindowKind, &'a str, &'a str, &'a str);

impl WindowApprovals {
    /// Complete classes with references to the observed sites in canonical order.
    pub fn classes(&self) -> &[ClassDraft] {
        &self.classes
    }

    /// The measured change, including the loss of the last member.
    pub fn delta(&self, id: &str) -> Option<&ClassDelta> {
        self.deltas.get(id)
    }

    pub(crate) fn decide(model: &Model, reviews: Option<&WindowReviews>, complete: bool) -> Self {
        if !model.graph().linked() {
            return Self::default();
        }
        let mut candidates: BTreeMap<Key<'_>, Vec<&WindowPattern>> = BTreeMap::new();
        let mut classes: BTreeMap<&str, Group> = BTreeMap::new();
        for pattern in model
            .contract()
            .declarations()
            .iter()
            .flat_map(|d| d.window_patterns())
        {
            match &pattern.site {
                ReviewScope::Class(class) => classes
                    .entry(&class.component)
                    .or_default()
                    .entries
                    .push(pattern),
                ReviewScope::Single(site) => candidates
                    .entry((
                        pattern.window_kind,
                        &site.path,
                        &site.caller,
                        site.witness.anchor(),
                    ))
                    .or_default()
                    .push(pattern),
            }
        }
        let mut decisions = Self {
            external_users: crate::premises::external_users(model, reviews),
            ..Self::default()
        };
        let observations = || model.windows().filter_map(observation);
        let mut seen = BTreeSet::new();
        let ambiguous: BTreeSet<_> = observations()
            .filter_map(|(_, key, _)| (!seen.insert(key)).then_some(key))
            .collect();
        for (window, key, site) in observations() {
            let excluded = site.ambiguous || ambiguous.contains(&key);
            let mut conflict = excluded;
            let singles = candidates.get(&key);
            if let Some(component) = own_state_component(model, window) {
                let group = classes.entry(component).or_default();
                let overlap = !excluded && singles.is_some() && !group.entries.is_empty();
                group.overlap |= overlap;
                conflict |= overlap;
                group.observe(reviewed(site), &window.id, excluded);
            }
            if let Some(entries) = singles {
                decisions.match_window(&window.id, site, conflict, entries, reviews);
            }
        }
        for (component, group) in classes {
            decisions.match_class(component, group, complete, reviews);
        }
        decisions
    }

    fn match_class(
        &mut self,
        component: &str,
        mut group: Group<'_>,
        complete: bool,
        reviews: Option<&WindowReviews>,
    ) {
        group.members.sort();
        let (sites, ids): (Vec<_>, Vec<_>) = group.members.into_iter().unzip();
        group.excluded.sort();
        let (excluded, excluded_ids): (Vec<_>, Vec<_>) = group.excluded.into_iter().unzip();
        let Some(current) = WindowClass::own_state(component.to_owned(), sites, excluded) else {
            return;
        };
        if complete && !group.overlap && current.reviewable() {
            self.classes.push(ClassDraft {
                component: current.component.clone(),
                cause: current.cause,
                window_kind: WindowKind::PythonWriter,
                set_digest: current.set_digest.clone(),
                excluded_ids: excluded_ids.iter().map(|id| (*id).to_owned()).collect(),
                ids: ids.iter().map(|id| (*id).to_owned()).collect(),
            });
        }
        for entry in &group.entries {
            let ReviewScope::Class(expected) = &entry.site else {
                continue;
            };
            for id in &excluded_ids {
                self.record(id, entry, Err(ApprovalRejection::AmbiguousOperation));
            }
            let changed = expected.sites != current.sites
                || expected.excluded != current.excluded
                || expected.component != component;
            if changed {
                self.deltas.insert(
                    entry.id().to_owned(),
                    ClassDelta::between(expected, &current),
                );
            }
            let result = if !complete {
                Err(ApprovalRejection::IncompleteInventory)
            } else if group.overlap || group.entries.len() != 1 {
                Err(ApprovalRejection::AmbiguousOperation)
            } else if changed {
                Err(ApprovalRejection::ClassChanged)
            } else if expected.set_digest != current.set_digest {
                Err(ApprovalRejection::DigestChanged)
            } else {
                authorize(entry, reviews)
            };
            for id in &ids {
                self.record(id, entry, result.clone());
            }
        }
    }

    fn match_window(
        &mut self,
        id: &str,
        site: &RuntimeSite,
        ambiguous: bool,
        entries: &[&WindowPattern],
        reviews: Option<&WindowReviews>,
    ) {
        for entry in entries {
            let result = if ambiguous || entries.len() != 1 {
                Err(ApprovalRejection::AmbiguousOperation)
            } else if !matches!(&entry.site, ReviewScope::Single(expected) if *expected == reviewed(site))
            {
                Err(ApprovalRejection::WitnessChanged)
            } else {
                authorize(entry, reviews)
            };
            self.record(id, entry, result);
        }
    }

    fn record(
        &mut self,
        id: &str,
        entry: &WindowPattern,
        result: Result<WindowDecision, ApprovalRejection>,
    ) {
        match result {
            Ok(decision) => {
                self.applied.insert(id.to_owned(), decision);
            }
            Err(reason) => self
                .rejected
                .entry(id.to_owned())
                .or_default()
                .push(RejectedApproval {
                    approval_id: entry.id().to_owned(),
                    reason,
                }),
        }
    }

    /// The approval that applies to this window, if any.
    pub fn get(&self, window: &str) -> Option<&WindowDecision> {
        self.applied.get(window)
    }

    /// The rejected approval candidates for this window.
    pub fn rejected(&self, window: &str) -> &[RejectedApproval] {
        self.rejected.get(window).map_or(&[], Vec::as_slice)
    }
}

fn own_state_component<'a>(model: &'a Model, window: &Window) -> Option<&'a str> {
    if !window.own_state_write || window.window_kind != Some(RuntimeSiteKind::PythonWriter) {
        return None;
    }
    match model.window_component(window) {
        WindowComponent::Assigned { component_id, .. } => Some(component_id),
        WindowComponent::Unresolved => None,
    }
}

fn observation(window: &Window) -> Option<(&Window, Key<'_>, &RuntimeSite)> {
    let (kind, site) = window.window_kind.zip(window.runtime_site.as_ref())?;
    let anchor = match &site.witness {
        RuntimeWitness::ExactOperation { anchor, .. }
        | RuntimeWitness::PythonWriter { anchor, .. } => anchor,
    };
    Some((
        window,
        (kind_of(kind), &site.path, &site.caller, anchor),
        site,
    ))
}

#[derive(Default)]
struct Group<'a> {
    entries: Vec<&'a WindowPattern>,
    members: Vec<(ReviewedSite, &'a str)>,
    excluded: Vec<(ReviewedSite, &'a str)>,
    overlap: bool,
}

impl<'a> Group<'a> {
    fn observe(&mut self, site: ReviewedSite, id: &'a str, ambiguous: bool) {
        if ambiguous {
            self.excluded.push((site, id));
        } else {
            self.members.push((site, id));
        }
    }
}

/// Proposal evidence. The IDs index the measured windows, not source coordinates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub struct ClassDraft {
    component: String,
    cause: WindowCause,
    window_kind: WindowKind,
    set_digest: String,
    ids: Vec<String>,
    excluded_ids: Vec<String>,
}

/// The exact witnesses that changed since the review.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
pub struct ClassDelta {
    added: Vec<ReviewedSite>,
    removed: Vec<ReviewedSite>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    newly_excluded: Vec<ReviewedSite>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    no_longer_excluded: Vec<ReviewedSite>,
}

// Count copies: losing one of three identical writes still invalidates the review.
fn difference(left: &[ReviewedSite], right: &[ReviewedSite]) -> Vec<ReviewedSite> {
    let mut remaining = right.iter().peekable();
    let mut delta = Vec::new();
    for site in left {
        while remaining.next_if(|other| *other < site).is_some() {}
        if remaining.next_if_eq(&site).is_none() {
            delta.push(site.clone());
        }
    }
    delta
}

impl ClassDelta {
    fn between(before: &WindowClass, after: &WindowClass) -> Self {
        Self {
            added: difference(&after.sites, &before.sites),
            removed: difference(&before.sites, &after.sites),
            newly_excluded: difference(&after.excluded, &before.excluded),
            no_longer_excluded: difference(&before.excluded, &after.excluded),
        }
    }
}

fn authorize(
    entry: &WindowPattern,
    reviews: Option<&WindowReviews>,
) -> Result<WindowDecision, ApprovalRejection> {
    if !entry.digest_matches() {
        return Err(ApprovalRejection::DigestChanged);
    }
    let reviewer = reviews
        .and_then(|reviews| reviews.windows.get(&entry.entry_digest))
        .filter(|_| {
            entry.decided_by == DecidedBy::Architect && !entry.approved_by.trim().is_empty()
        })
        .and_then(|reviewers| reviewers.get(&entry.approved_by.to_ascii_lowercase()))
        .ok_or(ApprovalRejection::HumanAuthorizationMissing)?;
    Ok(WindowDecision {
        premise_id: entry.premise_id().to_owned(),
        decided_by: entry.decided_by,
        authored_by: entry.authored_by,
        approved_by: reviewer.clone(),
        pattern_id: entry.id().to_owned(),
    })
}

fn reviewed(site: &RuntimeSite) -> ReviewedSite {
    let witness = match &site.witness {
        RuntimeWitness::ExactOperation { anchor, digest } => OperationWitness::ExactOperation {
            anchor: anchor.clone(),
            digest: digest.clone(),
        },
        RuntimeWitness::PythonWriter {
            anchor,
            statement,
            modules,
        } => OperationWitness::PythonWriter {
            anchor: anchor.clone(),
            statement: statement.clone(),
            modules: modules.clone(),
        },
    };
    ReviewedSite {
        path: site.path.clone(),
        caller: site.caller.clone(),
        witness,
    }
}

fn kind_of(kind: RuntimeSiteKind) -> WindowKind {
    match kind {
        RuntimeSiteKind::DynamicImport => WindowKind::DynamicImport,
        RuntimeSiteKind::PythonRuntime => WindowKind::PythonRuntime,
        RuntimeSiteKind::TypescriptRuntime => WindowKind::TypescriptRuntime,
        RuntimeSiteKind::DartMirror => WindowKind::DartMirror,
        RuntimeSiteKind::DartIsolate => WindowKind::DartIsolate,
        RuntimeSiteKind::RustDispatch => WindowKind::RustDispatch,
        RuntimeSiteKind::PythonImportSystem => WindowKind::PythonImportSystem,
        RuntimeSiteKind::PythonWriter => WindowKind::PythonWriter,
        RuntimeSiteKind::TypescriptOutsideScript => WindowKind::TypescriptOutsideScript,
    }
}

#[cfg(test)]
#[path = "../tests/unit/window_approval_tests.rs"]
mod tests;
