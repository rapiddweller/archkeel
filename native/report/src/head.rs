// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The status and rule verdict of the engine frame.

use serde::{Deserialize, Serialize};

macro_rules! verdicts {
    ($($variant:ident => $word:literal, $status_doc:literal, $rule_doc:literal;)+) => {
        /// The status of a run or of its observation: the three verdicts of the Decision.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
        pub enum Status {
            $(#[doc = $status_doc] #[serde(rename = $word)] $variant),+
        }

        impl Status {
            /// The wire word of this status.
            pub fn wire(self) -> &'static str {
                match self { $(Self::$variant => $word),+ }
            }
        }

        /// The encoded verdict of one rule row. It is the wire form only: a built report writes it from
        /// a `Decision` of the model, and a decoded report holds it as read bytes (AD-363 point 4).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
        pub(crate) enum RuleVerdict {
            $(#[doc = $rule_doc] #[serde(rename = $word)] $variant),+,
            /// The rule only declares and has no verdict.
            #[serde(rename = "DECLARATION")]
            Declaration,
        }
    };
}

verdicts! {
    Pass => "PASS", " Every rule passes.", " The rule holds.";
    ConditionalPass => "CONDITIONAL_PASS", " Every rule passes, and at least one rests on a premise or an approved window (AD-2260 rule 9).", " The rule holds under a premise or an approved window.";
    Fail => "FAIL", " At least one rule fails.", " The rule is broken.";
    Unknown => "UNKNOWN", " At least one rule is unknown and none fails.", " The facts do not decide the rule.";
}
