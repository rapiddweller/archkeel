// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The spellings and names that an earlier release read and that 5.0 refuses by name (AD-3426). One list: a
//! contract that still holds one gets the word, what replaces it and the decision, not a generic shape error.

use crate::error::{invalid, Parsed};

/// Where the removed word stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A key of `declarations`.
    DeclarationKey,
    /// A field of a trojan horse reach record.
    RecordField,
    /// The name of a declared premise.
    PremiseName,
}

impl Kind {
    fn words(self) -> &'static str {
        match self {
            Kind::DeclarationKey => "declarations key",
            Kind::RecordField => "record field",
            Kind::PremiseName => "premise",
        }
    }
}

/// The removed word, and what to use instead.
const REMOVED: [(Kind, &str, &str); 6] = [
    (Kind::DeclarationKey, "door_reach", "use trojan_horse_reach"),
    (Kind::RecordField, "door", "use trojan_horse"),
    (
        Kind::DeclarationKey,
        "facade_budgets",
        "a ceiling on facade names is not enforced in 5.0 (AD-3431); an interface_boundary rule and the through list of a requires entry replace it",
    ),
    (
        Kind::DeclarationKey,
        "coupling_budgets",
        "a ceiling on coupling names is not enforced in 5.0 (AD-3431); an interface_boundary rule and the through list of a requires entry replace it",
    ),
    (
        Kind::DeclarationKey,
        "measurement_budgets",
        "a numeric ratchet is not carried into 5.0 (AD-3431); the verdicts of the rules replace it",
    ),
    (
        Kind::PremiseName,
        "rust_type_reach",
        "the rules of the contract derive the need for compiler facts and the operator allows the build; delete the declaration",
    ),
];

/// Refuse the contract when `present` finds a removed word of this kind. `label` names the place.
pub(crate) fn refuse(kind: Kind, label: &str, present: impl Fn(&str) -> bool) -> Parsed<()> {
    match REMOVED
        .iter()
        .find(|(found, word, _)| *found == kind && present(word))
    {
        Some((_, word, instead)) => Err(invalid(format!(
            "{label}: the {} {word} was removed in 5.0 (AD-3426); {instead}",
            kind.words()
        ))),
        None => Ok(()),
    }
}
