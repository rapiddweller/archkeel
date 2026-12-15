// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one cause of a `complete_requires` violation. A leaf: it imports nothing from the crate.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which permission a `complete_requires` violation lacks. Every surface publishes this value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RequiresCause {
    /// No component grant exists.
    Undeclared,
    /// A component grant exists, but no port permits this use.
    MissingPort,
    /// The grant has `obligation: required`, and no use of it was observed.
    UnusedRequiredGrant,
    /// A granted type or port does not permit the accessed member.
    DeniedMember {
        /// The name of the type that owns the member.
        type_name: String,
        /// The short name of the member.
        member: String,
    },
}

impl RequiresCause {
    /// Whether a component grant exists. A denied member always has one.
    pub fn has_grant(&self) -> bool {
        *self != Self::Undeclared
    }

    /// The finding text for this cause.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Undeclared => "undeclared component dependency",
            Self::MissingPort => "missing dependency port",
            Self::UnusedRequiredGrant => "required dependency grant has no observed use",
            Self::DeniedMember { .. } => "dependency member access not granted",
        }
    }

    /// What to check before changing the grant from `source` to `target`.
    pub fn fix(&self, source: &str, target: &str) -> String {
        match self {
            Self::Undeclared => format!(
                "Add a `requires` entry for `{target}` to the component `{source}`, or remove the dependency."
            ),
            Self::MissingPort => format!(
                "Add a port of `{target}` that covers this use to the grant `requires.{target}` of the component `{source}`."
            ),
            Self::UnusedRequiredGrant => format!(
                "The grant `requires.{target}` of the component `{source}` is required, but no use was observed. Use it, or drop `obligation`."
            ),
            Self::DeniedMember { type_name, member } => format!(
                "Check whether `{source}` needs `{type_name}.{member}`. Prefer an existing public operation. \
                 If the owner approves direct access, add `{member}` to `uses` for `{type_name}` in `requires.{target}`."
            ),
        }
    }
}
