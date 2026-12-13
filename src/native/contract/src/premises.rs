// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! `declarations.premises` (contract 3.17.0, AD-764): the premises that the contract states and
//! that a rule may rest on.
//!
//! A premise is a claim about what the scan cannot see. The contract opts in to a premise by its
//! name, with a reason. A rule that rests on a declared premise never reads as a plain PASS: the
//! frame names the premise and the run reads "PASS under <premise>". This file only reads the
//! shape and the known names; the model decides where a premise applies.

use serde::Serialize;

use crate::error::{invalid, Parsed};
use crate::json::{Json, Object};
use crate::model::{DecidedBy, ItemId};
use crate::read::{decided_by, declared_items, nonempty_field, present, record, strings_field};

/// A premise that a contract can declare by name. A new premise is a new variant, with its word
/// here and the place that reads it in the model.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, ::schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PremiseName {
    /// No code of the run changes a module of the standard library of the language (#1538).
    StandardLibraryUnchanged,
    /// The code that a declared user-code site runs is user input, not a module of the product: it
    /// adds no product edge and changes no product module, no `sys.modules` entry, no import hook
    /// and no builtin (#2239, AD-1620).
    UserCodeOutsideProduct,
    /// Each scanned HTML page is served statically from its own directory.
    StaticPagesServedFromTheirDirectory,
    /// Instance methods receive instances and no code patches scanned classes outside their bodies.
    PythonReceiverDiscipline,
}

/// Each premise name, in the order of the frame.
const PREMISE_NAMES_INTERNAL: [PremiseName; 4] = [
    PremiseName::PythonReceiverDiscipline,
    PremiseName::StandardLibraryUnchanged,
    PremiseName::UserCodeOutsideProduct,
    PremiseName::StaticPagesServedFromTheirDirectory,
];

/// The word of a premise in the contract and in the frame.
pub fn premise_word(name: PremiseName) -> &'static str {
    match name {
        PremiseName::PythonReceiverDiscipline => "python_receiver_discipline",
        PremiseName::StandardLibraryUnchanged => "standard_library_unchanged",
        PremiseName::UserCodeOutsideProduct => "user_code_outside_product",
        PremiseName::StaticPagesServedFromTheirDirectory => {
            "static_pages_served_from_their_directory"
        }
    }
}

fn premise_of(text: &str) -> Option<PremiseName> {
    PREMISE_NAMES_INTERNAL
        .into_iter()
        .find(|name| premise_word(*name) == text)
}

record!(
    pub(crate),
    /// One premise that the contract declares.
    DeclaredPremise {
        /// The id of the item, unique in the contract.
        id: ItemId,
        /// The name of the premise.
        name: PremiseName,
        /// Why the premise holds for this project.
        rationale: String,
        /// Where the item comes from.
        provenance: Vec<String>,
        /// Component IDs whose instance writes can use this premise.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        components: Vec<String>,
        /// The role that wrote this scoped premise.
        #[serde(skip_serializing_if = "Option::is_none")]
        authored_by: Option<DecidedBy>,
        /// The role responsible for the decision.
        #[serde(skip_serializing_if = "Option::is_none")]
        decided_by: Option<DecidedBy>,
        /// The expected independent reviewer.
        #[serde(skip_serializing_if = "Option::is_none")]
        approved_by: Option<String>,
        /// The reviewed digest of the entry.
        #[serde(skip_serializing_if = "Option::is_none")]
        entry_digest: Option<String>,
    }
);

/// The declared premises, or none for an absent key.
pub(crate) fn premises(object: &Object) -> Parsed<Vec<DeclaredPremise>> {
    let Some(items) = declared_items(object, "premises")? else {
        return Ok(Vec::new());
    };
    let found: Vec<DeclaredPremise> = items
        .iter()
        .enumerate()
        .map(|(index, raw)| one(raw, &format!("contract.declarations.premises[{index}]")))
        .collect::<Parsed<_>>()?;
    let mut names: Vec<PremiseName> = Vec::new();
    for premise in &found {
        names.push(premise.name);
    }
    names.sort();
    let mut repeated = false;
    for pair in names.windows(2) {
        repeated |= pair[0] == pair[1];
    }
    if repeated {
        return Err(invalid("contract.declarations.premises repeats a name"));
    }
    Ok(found)
}

pub(crate) const FIELDS: [&str; 2] = ["name", "rationale"];
pub(crate) const REVIEW: [&str; 5] = [
    "components",
    "authored_by",
    "decided_by",
    "approved_by",
    "entry_digest",
];

impl DeclaredPremise {
    /// Whether the digest covers the current premise, component set and decision.
    pub fn digest_matches(&self) -> bool {
        self.entry_digest
            .as_ref()
            .is_some_and(|digest| crate::window_patterns::digest_matches(self, digest))
    }
}

fn one(raw: &Json, label: &str) -> Parsed<DeclaredPremise> {
    let (item, id, provenance) = record(raw, &FIELDS, &REVIEW, label)?;
    let text: String = nonempty_field(item, "name", label)?;
    crate::removed::refuse(crate::removed::Kind::PremiseName, label, |word| {
        text == word
    })?;
    let known: Vec<&str> = PREMISE_NAMES_INTERNAL.map(premise_word).to_vec();
    let Some(name) = premise_of(&text) else {
        return Err(invalid(format!(
            "{label}.name {text:?} names no premise that the core knows ({})",
            known.join(", ")
        )));
    };
    let mut premise = DeclaredPremise {
        id,
        name,
        rationale: nonempty_field(item, "rationale", label)?,
        provenance,
        components: Vec::new(),
        authored_by: None,
        decided_by: None,
        approved_by: None,
        entry_digest: None,
    };
    if name == PremiseName::PythonReceiverDiscipline {
        premise.components = strings_field(item, "components", label, true)?;
        if REVIEW[1..].iter().any(|key| crate::json::has(item, key)) {
            premise.authored_by = Some(decided_by(present(item, "authored_by", label)?, label)?);
            premise.decided_by = Some(decided_by(present(item, "decided_by", label)?, label)?);
            premise.approved_by = Some(nonempty_field(item, "approved_by", label)?);
            let digest: String = nonempty_field(item, "entry_digest", label)?;
            if !crate::window_patterns::sha(&digest) {
                return Err(invalid(format!("{label}: invalid entry_digest")));
            }
            premise.entry_digest = Some(digest);
        }
    } else if REVIEW.iter().any(|key| crate::json::has(item, key)) {
        return Err(invalid(format!(
            "{label}: only python_receiver_discipline has a scoped review"
        )));
    }
    Ok(premise)
}

#[cfg(test)]
#[path = "premises_tests.rs"]
mod tests;
