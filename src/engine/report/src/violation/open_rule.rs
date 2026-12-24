// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The text of a finding of a dependency rule that names no library (#3055).

use super::ViolationDetail;
use archkeel_facts::language::Ecosystem;
use std::borrow::Cow;

impl ViolationDetail {
    /// `readings` are the ecosystems of the uses of the name, empty for a rule that names one
    /// library. The text names the uses in the words of the field `ecosystem` and names the field
    /// as the way out. A definite finding keeps its text.
    pub(super) fn open(mut self, readings: &[Ecosystem]) -> Self {
        if !readings.is_empty() {
            let used: Vec<String> = readings.iter().map(ToString::to_string).collect();
            self.cause = Cow::Owned(format!(
                "{}; the rule does not say which library it means (used here: {}); \
                 set the rule field `ecosystem` to make the rule exact",
                self.cause,
                used.join(", ")
            ));
        }
        self
    }
}
