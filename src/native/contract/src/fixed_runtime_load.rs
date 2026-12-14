// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The identities of the rules that every linked scan checks.

pub(crate) const PYTHON_POLICY: &str = "PYTHON-DEFAULT";
pub(crate) const S8_POLICY: &str = "S8-CONFORMITY";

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
        self.qualified(Self::ID)
    }

    pub(crate) fn reserves(id: &str) -> bool {
        [Self::ID, Self::WINDOWS_ID, PYTHON_POLICY, S8_POLICY]
            .iter()
            .any(|prefix| {
                id.strip_prefix(prefix)
                    .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('/'))
            })
    }

    const WINDOWS_ID: &str = "WINDOWS-ACCEPTED";

    /// The report kind of the window acceptance rule (AD-1800).
    pub const WINDOWS_KIND: &str = "windows_accepted";

    /// The acceptance rule of the same frame as the fixed runtime load rule.
    pub fn windows_id(&self) -> String {
        self.qualified(Self::WINDOWS_ID)
    }

    fn qualified(&self, id: &str) -> String {
        match self {
            Self::Standalone => id.to_owned(),
            Self::SystemPart(part) => format!("{id}/{part}"),
        }
    }
}
