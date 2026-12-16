// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The import record that a violation cites. Callers outside the crate read it by accessor.
use archkeel_facts::identity::{stable_id, Part};
use archkeel_model::Import;

/// The import record that a violation cites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cited {
    /// True when the dependency is possible by declaration, not observed.
    pub(crate) possible: bool,
    /// The import that the violation cites.
    pub(crate) import: Option<String>,
    /// The module that holds the import.
    pub(crate) source_module: String,
    /// The module that the import reaches.
    pub(crate) target_module: String,
    /// The contract ID assigned to the source module in the evaluated model.
    pub(crate) source_component: Option<String>,
    /// The contract ID assigned to the target module in the evaluated model.
    pub(crate) target_component: Option<String>,
    /// The evidence rows that back the violation.
    pub(crate) evidence: Vec<String>,
}

impl Cited {
    /// The violation id (`stable_id("VIO", rule, import id)`), the rule and the cited import.
    pub(crate) fn of(rule: &str, import: &Import) -> (String, String, Self) {
        let id = stable_id("VIO", &[Part::Text(rule), Part::Text(import.id())]);
        let cited = Cited {
            possible: import.declared(),
            import: Some(import.id().to_owned()),
            source_module: import.source_module().to_owned(),
            target_module: import.target_module().to_owned(),
            source_component: None,
            target_component: None,
            evidence: import.evidence().to_vec(),
        };
        (id, rule.to_owned(), cited)
    }

    /// True when the dependency is possible by declaration, not observed.
    pub fn possible(&self) -> bool {
        self.possible
    }

    /// The id of the cited import, when one exists.
    pub fn import(&self) -> Option<&str> {
        self.import.as_deref()
    }

    /// The module that holds the import.
    pub fn source_module(&self) -> &str {
        &self.source_module
    }

    /// The module that the import reaches.
    pub fn target_module(&self) -> &str {
        &self.target_module
    }

    /// The contract ID of the owner of the source module, when known.
    pub fn source_component(&self) -> Option<&str> {
        self.source_component.as_deref()
    }

    /// The contract ID of the owner of the target module, when known.
    pub fn target_component(&self) -> Option<&str> {
        self.target_component.as_deref()
    }

    /// The evidence rows that back the violation.
    pub fn evidence(&self) -> &[String] {
        &self.evidence
    }
}
