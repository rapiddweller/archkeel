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

use crate::{WindowDecision, WindowReviews};

#[path = "receiver_approval.rs"]
mod receiver;

/// Why an approval candidate does not apply to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ::schemars::JsonSchema)]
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
    applied: BTreeMap<String, WindowDecision>,
    rejected: BTreeMap<String, Vec<RejectedApproval>>,
}

type Key<'a> = (WindowKind, &'a str, &'a str, &'a str);

impl WindowApprovals {
    /// Evaluate each window against the confirmed contract of this model.
    pub(crate) fn decide(model: &Model, reviews: Option<&WindowReviews>) -> Self {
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
            if let Some(entries) = candidates.get(&key) {
                decisions.match_window(
                    &window.id,
                    site,
                    site.ambiguous || ambiguous.contains(&key),
                    entries,
                    reviews,
                );
            }
        }
        decisions.review_receivers(model, reviews);
        decisions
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
            let reason = if ambiguous || entries.len() != 1 {
                ApprovalRejection::AmbiguousOperation
            } else if !same_effect(&site.witness, &entry.site.witness) {
                ApprovalRejection::WitnessChanged
            } else if !entry.digest_matches() {
                ApprovalRejection::DigestChanged
            } else if let Some(reviewer) = reviews
                .and_then(|reviews| reviews.windows.get(&entry.entry_digest))
                .filter(|_| entry.decided_by == DecidedBy::Architect)
                .and_then(|reviewers| reviewers.get(&entry.approved_by.to_ascii_lowercase()))
            {
                self.applied.insert(
                    id.to_owned(),
                    WindowDecision {
                        premise_id: entry.premise_id().to_owned(),
                        decided_by: entry.decided_by,
                        authored_by: entry.authored_by,
                        approved_by: reviewer.clone(),
                        pattern_id: entry.id().to_owned(),
                    },
                );
                continue;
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
            receiver_write: false,
            path: path.to_owned(),
            caller: caller.to_owned(),
            witness: RuntimeWitness::ExactOperation {
                anchor: anchor.clone(),
                digest,
            },
            ambiguous,
        };
        let mut found = WindowApprovals::default();
        let trusted = WindowReviews::new(
            "c".repeat(40),
            BTreeMap::from([(entry.entry_digest.clone(), ["reviewer".to_owned()].into())]),
            BTreeMap::new(),
        );
        found.match_window(
            "authorized",
            &site(false, digest.clone()),
            false,
            &entries,
            Some(&trusted),
        );
        let decision = found.get("authorized").ok_or("missing approved decision")?;
        assert_eq!(decision.premise_id, "P");
        for (start, expected) in [
            (crate::Conformity::Pass, crate::Conformity::ConditionalPass),
            (crate::Conformity::Unknown, crate::Conformity::Unknown),
            (crate::Conformity::Fail, crate::Conformity::Fail),
        ] {
            let rule = crate::decide::RuleResult::new(start).approved([decision]);
            assert_eq!(rule.conformity(), expected);
        }
        reject_missing_stale_and_ambiguous(&entry, &site, &digest, &trusted);
        forged_approvals_do_not_apply(raw, &entry, &site, &digest)?;
        Ok(())
    }

    fn reject_missing_stale_and_ambiguous(
        entry: &WindowPattern,
        site: &impl Fn(bool, String) -> RuntimeSite,
        digest: &str,
        trusted: &WindowReviews,
    ) {
        let mut found = WindowApprovals::default();
        let wrong = WindowReviews::new(
            String::new(),
            BTreeMap::from([(
                entry.entry_digest.clone(),
                ["someone-else".to_owned()].into(),
            )]),
            BTreeMap::new(),
        );
        let mut stale = entry.clone();
        stale.entry_digest = "0".repeat(64);
        let changed = "e".repeat(64);
        use ApprovalRejection::{
            AmbiguousOperation, DigestChanged, HumanAuthorizationMissing, WitnessChanged,
        };
        for (id, observed, ambiguous, candidate, reviews, reason) in [
            (
                "missing",
                digest,
                false,
                entry,
                None,
                HumanAuthorizationMissing,
            ),
            (
                "wrong-reviewer",
                digest,
                false,
                entry,
                Some(&wrong),
                HumanAuthorizationMissing,
            ),
            (
                "first-copy",
                digest,
                true,
                entry,
                Some(trusted),
                AmbiguousOperation,
            ),
            (
                "second-copy",
                digest,
                true,
                entry,
                Some(trusted),
                AmbiguousOperation,
            ),
            (
                "changed-on-integration",
                &changed,
                false,
                entry,
                Some(trusted),
                WitnessChanged,
            ),
            ("stale", digest, false, &stale, Some(trusted), DigestChanged),
            (
                "ambiguous-stale",
                &changed,
                true,
                &stale,
                Some(trusted),
                AmbiguousOperation,
            ),
            (
                "changed-stale",
                &changed,
                false,
                &stale,
                Some(trusted),
                WitnessChanged,
            ),
        ] {
            found.match_window(
                id,
                &site(ambiguous, observed.to_owned()),
                ambiguous,
                &[candidate],
                reviews,
            );
            assert!(found.get(id).is_none());
            assert_eq!(found.rejected(id)[0].reason, reason);
            let result = crate::decide::RuleResult::new(crate::Conformity::Fail)
                .linked(&found, vec![id.to_owned()]);
            assert_eq!(result.windows(), [id]);
            assert!(result.premises().is_empty());
            assert_eq!(result.conformity(), crate::Conformity::Fail);
        }
        assert_eq!(
            serde_json::to_value(HumanAuthorizationMissing).unwrap(),
            "human_authorization_missing"
        );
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
        found.match_window(
            "forged",
            &site(false, digest.to_owned()),
            false,
            &[&forged],
            None,
        );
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
            None,
        );
        assert!(found.get("multiple").is_none());
        assert_eq!(
            found
                .rejected("multiple")
                .iter()
                .map(|item| item.reason)
                .collect::<Vec<_>>(),
            vec![ApprovalRejection::AmbiguousOperation; 2]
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
            None,
        );
        assert!(found.get("same-key").is_none());
        assert_eq!(
            found
                .rejected("same-key")
                .iter()
                .map(|item| item.reason)
                .collect::<Vec<_>>(),
            vec![ApprovalRejection::AmbiguousOperation; 2]
        );
        Ok(())
    }
}
