// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Applicable approvals for the measured windows of one model.

use std::collections::BTreeMap;

use archkeel_contract::window_patterns::{OperationWitness, WindowKind, WindowPattern};
use archkeel_contract::DecidedBy;
use archkeel_facts::data::{RuntimeSite, RuntimeSiteKind, RuntimeWitness};
use archkeel_model::Model;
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
        for window in model.windows() {
            if let Some((kind, site)) = window.window_kind.zip(window.runtime_site.as_ref()) {
                decisions.match_window(&window.id, kind, site, &candidates);
            }
        }
        decisions
    }

    fn match_window(
        &mut self,
        id: &str,
        kind: RuntimeSiteKind,
        site: &RuntimeSite,
        candidates: &BTreeMap<Key<'_>, Vec<&WindowPattern>>,
    ) {
        let anchor = match &site.witness {
            RuntimeWitness::ExactOperation { anchor, .. }
            | RuntimeWitness::PythonWriter { anchor, .. } => anchor,
        };
        let Some(entries) = candidates.get(&(kind_of(kind), &site.path, &site.caller, anchor))
        else {
            return;
        };
        for entry in entries {
            let reason = if site.ambiguous {
                ApprovalRejection::AmbiguousOperation
            } else if !same_effect(&site.witness, &entry.site.witness) {
                ApprovalRejection::WitnessChanged
            } else if !entry.digest_matches() {
                ApprovalRejection::DigestChanged
            } else {
                self.applied.insert(
                    id.to_owned(),
                    WindowDecision {
                        premise_id: entry.premise_id().to_owned(),
                        decided_by: entry.decided_by,
                        authored_by: entry.authored_by,
                        approved_by: entry.approved_by.clone(),
                        pattern_id: entry.id().to_owned(),
                    },
                );
                continue;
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
        let entry: WindowPattern = serde_json::from_value(raw).map_err(|why| why.to_string())?;
        let candidates = BTreeMap::from([(
            (WindowKind::PythonRuntime, path, caller, anchor.as_str()),
            vec![&entry],
        )]);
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
        found.match_window(
            "unique",
            RuntimeSiteKind::PythonRuntime,
            &site(false, digest.clone()),
            &candidates,
        );
        assert_eq!(
            found
                .get("unique")
                .map(|decision| decision.premise_id.as_str()),
            Some("P")
        );
        for id in ["first-copy", "second-copy"] {
            found.match_window(
                id,
                RuntimeSiteKind::PythonRuntime,
                &site(true, digest.clone()),
                &candidates,
            );
            assert!(found.get(id).is_none());
            assert_eq!(
                found.rejected(id)[0].reason,
                ApprovalRejection::AmbiguousOperation
            );
        }
        found.match_window(
            "changed",
            RuntimeSiteKind::PythonRuntime,
            &site(false, "e".repeat(64)),
            &candidates,
        );
        assert!(found.get("changed").is_none());
        assert_eq!(
            found.rejected("changed")[0].reason,
            ApprovalRejection::WitnessChanged
        );
        Ok(())
    }
}
