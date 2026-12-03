// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Decide the UML target from comparisons and coverage (AD-494).

use std::collections::BTreeSet;

use archkeel_model::{
    read_uml_tree, ModelTree, UmlAssessment, UmlDiff, UmlGap, UmlReading, UmlTarget,
};

use crate::decide::{Conformity, RuleResult};

/// The verdict of a UML target.
pub enum UmlOutcome {
    /// Each comparison matches and the run covers the target.
    Pass,
    /// At least one comparison proves a difference.
    Fail(Vec<UmlDiff>),
    /// The comparison or its coverage is incomplete.
    Unknown(UmlGap),
}

/// The UML rule and the comparisons that support it.
pub struct UmlResult {
    /// The outcome of the comparison.
    pub comparison: UmlOutcome,
    /// The verdict and its evidence.
    pub result: RuleResult,
}

/// Decide a UML target against the root model of its tree.
pub fn decide_uml(tree: &ModelTree, target: &UmlTarget) -> UmlResult {
    let comparison = match target {
        UmlTarget::Compare(declared) => match read_uml_tree(tree, declared) {
            Ok(reading) => decide(reading),
            Err(gap) => UmlOutcome::Unknown(gap),
        },
        UmlTarget::Gap(gap) => UmlOutcome::Unknown(gap.clone()),
    };
    let conformity = match comparison {
        UmlOutcome::Pass => Conformity::Pass,
        UmlOutcome::Fail(_) => Conformity::Fail,
        UmlOutcome::Unknown(_) => Conformity::Unknown,
    };
    let model = tree.root();
    let result = RuleResult::new(conformity)
        .linked(model, model.uml_edge_windows())
        .approved(
            model
                .graph()
                .windows()
                .values()
                .filter_map(|window| window.approval.as_ref()),
        );
    UmlResult { comparison, result }
}

fn decide(reading: UmlReading) -> UmlOutcome {
    if reading.assessments.is_empty() {
        return UmlOutcome::Unknown(UmlGap::NothingCompared);
    }
    let mut diffs = Vec::new();
    let mut kinds = BTreeSet::new();
    let mut count = 0;
    let mut absent = BTreeSet::new();
    for item in reading.assessments {
        match item {
            UmlAssessment::Pass => {}
            UmlAssessment::Fail(diff) => diffs.push(diff),
            UmlAssessment::Unknown(kind) => {
                count += 1;
                kinds.insert(kind);
            }
            UmlAssessment::Absent(symbol) => {
                count += 1;
                kinds.insert("absent symbol: the symbol inventory is not complete".to_owned());
                absent.insert(symbol);
            }
        }
    }
    if !diffs.is_empty() {
        return UmlOutcome::Fail(diffs);
    }
    if count > 0 {
        return UmlOutcome::Unknown(UmlGap::Undecided {
            count,
            kinds: kinds.into_iter().collect(),
            absent: absent.into_iter().collect(),
        });
    }
    match reading.coverage {
        Ok(()) => UmlOutcome::Pass,
        Err(reason) => UmlOutcome::Unknown(UmlGap::Incomplete(reason.to_string())),
    }
}
