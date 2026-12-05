// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Applicable approvals for the measured windows of one model.

use std::collections::{BTreeMap, BTreeSet};

use archkeel_contract::window_patterns::{OperationWitness, WindowKind, WindowPattern};
use archkeel_contract::DecidedBy;
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind, RuntimeWitness};
use archkeel_model::{Model, Window};
use serde::Serialize;

/// The approved contract decision that a finding or a passing row uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct WindowDecision {
    /// The premise of the decision.
    pub premise_id: String,
    /// The role that made the decision.
    #[schemars(with = "String")]
    pub decided_by: DecidedBy,
    /// The role of the author.
    #[schemars(with = "String")]
    pub authored_by: DecidedBy,
    /// The person or agent role that approved the decision.
    pub approved_by: String,
    /// The ID of the contract approval.
    pub pattern_id: String,
}

/// Why an approval candidate does not apply to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalRejection {
    /// More than one operation shares the observed content key.
    AmbiguousOperation,
    /// The observed effect does not match the reviewed effect.
    WitnessChanged,
    /// The current contract text does not match the recorded review.
    DigestChanged,
    /// No trusted evidence establishes an eligible independent human approval.
    HumanAuthorizationMissing,
}

/// An approval candidate that eval did not apply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct RejectedApproval {
    /// The approval declaration ID.
    pub approval_id: String,
    /// The reason that the approval cannot apply.
    pub reason: ApprovalRejection,
}

/// Approval decisions and rejected candidates of one model.
#[derive(Default)]
pub struct WindowApprovals {
    applied: BTreeMap<String, WindowDecision>,
    rejected: BTreeMap<String, Vec<RejectedApproval>>,
}

type Key<'a> = (WindowKind, &'a str, &'a str, &'a str);

impl WindowApprovals {
    /// Evaluate each window against the confirmed contract of this model.
    pub fn decide(model: &Model) -> Self {
        if !model.graph().linked() {
            return Self::default();
        }
        let mut candidates: BTreeMap<Key<'_>, Vec<&WindowPattern>> = BTreeMap::new();
        let patterns = model
            .contract()
            .declarations()
            .iter()
            .flat_map(|declaration| declaration.window_patterns());
        for pattern in patterns {
            let site = &pattern.site;
            candidates
                .entry((
                    pattern.window_kind,
                    &site.path,
                    &site.caller,
                    site.witness.anchor(),
                ))
                .or_default()
                .push(pattern);
        }
        let mut decisions = Self::default();
        let observations = || model.windows().filter_map(observation);
        let mut seen = BTreeSet::new();
        let ambiguous: BTreeSet<_> = observations()
            .filter_map(|(_, key, _)| (!seen.insert(key)).then_some(key))
            .collect();
        for (window, key, site) in observations() {
            if model.is_mount()
                && !model
                    .window_source(window)
                    .is_some_and(|module| model.holds(module))
            {
                continue;
            }
            if let Some(entries) = candidates.get(&key) {
                decisions.match_window(
                    &window.id,
                    site,
                    site.ambiguous || ambiguous.contains(&key),
                    entries,
                );
            }
        }
        decisions
    }

    fn match_window(
        &mut self,
        id: &str,
        site: &RuntimeSite,
        ambiguous: bool,
        entries: &[&WindowPattern],
    ) {
        for entry in entries {
            let reason = if ambiguous {
                ApprovalRejection::AmbiguousOperation
            } else if !same_effect(&site.witness, &entry.site.witness) {
                ApprovalRejection::WitnessChanged
            } else if !entry.digest_matches() {
                ApprovalRejection::DigestChanged
            } else {
                ApprovalRejection::HumanAuthorizationMissing
            };
            self.rejected
                .entry(id.to_owned())
                .or_default()
                .push(RejectedApproval {
                    approval_id: entry.id().to_owned(),
                    reason,
                });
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

fn same_effect(observed: &RuntimeWitness, reviewed: &OperationWitness) -> bool {
    match (observed, reviewed) {
        (
            RuntimeWitness::ExactOperation { digest, .. },
            OperationWitness::ExactOperation {
                digest: expected, ..
            },
        ) => digest == expected,
        (
            RuntimeWitness::PythonWriter {
                statement, modules, ..
            },
            OperationWitness::PythonWriter {
                statement: expected_statement,
                modules: expected_modules,
                ..
            },
        ) => statement == expected_statement && modules == expected_modules,
        _ => false,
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
mod tests {
    use super::*;
    use archkeel_facts::identity::sha256_hex;
    use serde_json::json;

    #[test]
    fn observed_approvals_do_not_qualify_an_independent_verdict() {
        let mut approvals = WindowApprovals::default();
        approvals.applied.insert(
            "approved".to_owned(),
            WindowDecision {
                premise_id: "P".to_owned(),
                decided_by: DecidedBy::Architect,
                authored_by: DecidedBy::Agent,
                approved_by: "Reviewer".to_owned(),
                pattern_id: "APPROVAL".to_owned(),
            },
        );
        let result = crate::decide::RuleResult::new(crate::decide::Conformity::Pass)
            .linked(&approvals, vec!["approved".to_owned(), "open".to_owned()]);
        assert_eq!(result.conformity(), crate::decide::Conformity::Pass);
        assert_eq!(result.windows(), ["open"]);
        assert!(result.premises().is_empty());
        assert!(result.holds().is_empty());
        assert!(approvals.get("approved").is_some());
    }

    #[test]
    fn only_a_unique_operation_with_the_reviewed_effect_is_approved() -> Result<(), String> {
        let anchor = "a".repeat(64);
        let digest = "d".repeat(64);
        let path = "src/start.py";
        let caller = "run";
        let mut raw = json!({
            "id": "APPROVAL", "premise_id": "P", "window_kind": "python_runtime",
            "site": {"path": path, "caller": caller,
                "witness": {"exact_operation": {"anchor": anchor, "digest": digest}}},
            "decided_by": "architect", "authored_by": "agent", "approved_by": "Reviewer",
            "rationale": "Review this exact operation."
        });
        raw.sort_all_objects();
        raw["entry_digest"] = json!(sha256_hex(
            &serde_json::to_vec(&raw).map_err(|why| why.to_string())?
        ));
        let entry: WindowPattern =
            serde_json::from_value(raw.clone()).map_err(|why| why.to_string())?;
        let entries = [&entry];
        let site = |ambiguous, digest| RuntimeSite {
            path: path.to_owned(),
            caller: caller.to_owned(),
            witness: RuntimeWitness::ExactOperation {
                anchor: anchor.clone(),
                digest,
            },
            ambiguous,
        };
        let mut found = WindowApprovals::default();
        found.match_window("unique", &site(false, digest.clone()), false, &entries);
        assert!(found.get("unique").is_none());
        assert_eq!(
            found.rejected("unique")[0].reason,
            ApprovalRejection::HumanAuthorizationMissing
        );
        assert_eq!(
            serde_json::to_string(&found.rejected("unique")[0].reason)
                .map_err(|why| why.to_string())?,
            "\"human_authorization_missing\""
        );
        for id in ["first-copy", "second-copy"] {
            found.match_window(id, &site(true, digest.clone()), true, &entries);
            assert!(found.get(id).is_none());
            assert_eq!(
                found.rejected(id)[0].reason,
                ApprovalRejection::AmbiguousOperation
            );
        }
        found.match_window("changed", &site(false, "e".repeat(64)), false, &entries);
        assert!(found.get("changed").is_none());
        assert_eq!(
            found.rejected("changed")[0].reason,
            ApprovalRejection::WitnessChanged
        );
        let mut stale = entry.clone();
        stale.entry_digest = "0".repeat(64);
        found.match_window("stale", &site(false, digest.clone()), false, &[&stale]);
        assert_eq!(
            found.rejected("stale")[0].reason,
            ApprovalRejection::DigestChanged
        );
        found.match_window(
            "ambiguous-stale",
            &site(true, "e".repeat(64)),
            true,
            &[&stale],
        );
        assert_eq!(
            found.rejected("ambiguous-stale")[0].reason,
            ApprovalRejection::AmbiguousOperation
        );
        found.match_window(
            "changed-stale",
            &site(false, "e".repeat(64)),
            false,
            &[&stale],
        );
        assert_eq!(
            found.rejected("changed-stale")[0].reason,
            ApprovalRejection::WitnessChanged
        );
        forged_approvals_do_not_apply(raw, &entry, &site, &digest)?;
        Ok(())
    }

    fn forged_approvals_do_not_apply(
        mut raw: serde_json::Value,
        entry: &WindowPattern,
        site: &impl Fn(bool, String) -> RuntimeSite,
        digest: &str,
    ) -> Result<(), String> {
        let mut found = WindowApprovals::default();
        raw["id"] = json!("FORGED-HUMAN");
        raw["approved_by"] = json!("Independent human architect");
        raw["authored_by"] = json!("architect");
        raw["decided_by"] = json!("architect");
        raw.as_object_mut()
            .ok_or("pattern object")?
            .remove("entry_digest");
        raw.sort_all_objects();
        raw["entry_digest"] = json!(sha256_hex(
            &serde_json::to_vec(&raw).map_err(|why| why.to_string())?
        ));
        let forged: WindowPattern =
            serde_json::from_value(raw.clone()).map_err(|why| why.to_string())?;
        found.match_window("forged", &site(false, digest.to_owned()), false, &[&forged]);
        assert!(found.get("forged").is_none());
        assert_eq!(
            found.rejected("forged")[0].reason,
            ApprovalRejection::HumanAuthorizationMissing
        );
        found.match_window(
            "multiple",
            &site(false, digest.to_owned()),
            false,
            &[entry, &forged],
        );
        assert!(found.get("multiple").is_none());
        assert_eq!(
            found
                .rejected("multiple")
                .iter()
                .map(|item| item.reason)
                .collect::<Vec<_>>(),
            vec![ApprovalRejection::HumanAuthorizationMissing; 2]
        );
        raw["site"]["witness"]["exact_operation"]["digest"] = json!("f".repeat(64));
        raw.as_object_mut()
            .ok_or("pattern object")?
            .remove("entry_digest");
        raw.sort_all_objects();
        raw["entry_digest"] = json!(sha256_hex(
            &serde_json::to_vec(&raw).map_err(|why| why.to_string())?
        ));
        let other: WindowPattern = serde_json::from_value(raw).map_err(|why| why.to_string())?;
        found.match_window(
            "same-key",
            &site(false, digest.to_owned()),
            false,
            &[entry, &other],
        );
        assert!(found.get("same-key").is_none());
        assert_eq!(
            found
                .rejected("same-key")
                .iter()
                .map(|item| item.reason)
                .collect::<Vec<_>>(),
            vec![
                ApprovalRejection::HumanAuthorizationMissing,
                ApprovalRejection::WitnessChanged
            ]
        );
        Ok(())
    }
}
