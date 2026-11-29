// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The identity of the mandatory runtime load rule (AD-1770).

/// The core's fixed runtime load rule, independent of the contract's declared rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FixedRuntimeLoadRule {
    /// A scan of one contract.
    Standalone,
    /// A scan of the named part of a system.
    SystemPart(String),
}

impl FixedRuntimeLoadRule {
    const ID: &str = "FIXED-RUNTIME-LOAD";

    /// The kind word in the report.
    pub const KIND: &str = "fixed_runtime_load";

    /// The stable report ID, qualified before a system part builds its frame.
    pub fn id(&self) -> String {
        match self {
            Self::Standalone => Self::ID.to_owned(),
            Self::SystemPart(part) => format!("{}/{part}", Self::ID),
        }
    }

    pub(crate) fn reserves(id: &str) -> bool {
        id.strip_prefix(Self::ID)
            .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('/'))
    }
}
