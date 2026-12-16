// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The root policy and the effect of a rule.

closed_enum!(
    /// An explicit root policy. Omission keeps all automatic checks binding.
    ContractMode {
        /// Publish automatic Python constructs as engineering observations.
        Structural,
        /// Verify static component boundaries. Check signatures only on request.
        StaticStructure,
    }
);

closed_enum!(
    /// How a rule contributes to verification.
    RuleEffect {
        /// Publish every measurement without a decision.
        Measure,
        /// Publish violations as engineering observations.
        Warn,
        /// Bind the rule to the run verdict.
        Enforce,
    }
);

pub(crate) fn construct_effect(mode: Option<ContractMode>) -> Option<RuleEffect> {
    match mode {
        Some(ContractMode::Structural | ContractMode::StaticStructure) => Some(RuleEffect::Warn),
        None => None,
    }
}
