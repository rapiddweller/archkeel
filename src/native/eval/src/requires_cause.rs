// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The one cause of a `complete_requires` violation. A leaf: it imports nothing from the crate.

/// Which permission a `complete_requires` violation lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequiresCause {
    /// No component grant exists.
    Undeclared,
    /// A component grant exists, but no port permits this use.
    MissingPort,
    /// A granted type or port does not permit the accessed member.
    DeniedMember,
}

impl RequiresCause {
    /// Whether a component grant exists. A denied member always has one.
    pub fn has_grant(self) -> bool {
        self != Self::Undeclared
    }

    /// The finding text for this cause.
    pub fn label(self) -> &'static str {
        match self {
            Self::Undeclared => "undeclared component dependency",
            Self::MissingPort => "missing dependency port",
            Self::DeniedMember => "dependency member access not granted",
        }
    }
}
