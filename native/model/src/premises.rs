// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Premise kinds and their stable names.

use std::collections::BTreeSet;

use archkeel_contract::PremiseName;

/// What one premise is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PremiseKind {
    /// The declared reach of a trojan horse site; the subject is the site.
    TrojanHorseReach,
    /// A stated user outside the scan of a public item; the subject is `module:name`.
    ExternalUser,
    /// A closed runtime window; the subject is the premise ID.
    ApprovedWindow,
    /// A premise that the contract declares by name; the subject names what it covers.
    Declared(PremiseName),
}

/// The word of a premise kind in the frame.
pub fn kind_word(kind: PremiseKind) -> &'static str {
    match kind {
        PremiseKind::TrojanHorseReach => "trojan_horse_reach",
        PremiseKind::ExternalUser => "external_user",
        PremiseKind::ApprovedWindow => "approved_window",
        PremiseKind::Declared(name) => archkeel_contract::premise_word(name),
    }
}

/// The premise kind of a word of the frame, or `None` for a word that names no kind.
pub fn of_kind_word(word: &str) -> Option<PremiseKind> {
    let fixed = [
        PremiseKind::TrojanHorseReach,
        PremiseKind::ExternalUser,
        PremiseKind::ApprovedWindow,
    ];
    let declared = archkeel_contract::PREMISE_NAMES.map(PremiseKind::Declared);
    fixed
        .into_iter()
        .chain(declared)
        .find(|kind| kind_word(*kind) == word)
}

/// One premise that the PASS of a rule rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedPremise {
    /// What the premise is.
    pub kind: PremiseKind,
    /// The site, the item or the scope that the premise covers.
    pub subject: String,
}

/// The premises of a run in words, or `None` without one: `N declared reaches`,
/// `premise user_code_outside_product (user-code site A, B)`, `N stated external users`, then the words of each declared premise, joined by `and`. `trojan_horses`
/// is the number of applied trojan horse declarations; `used` is each premise of each PASS rule. The one
/// place of these words.
pub fn premise_words(trojan_horses: usize, used: &[(PremiseKind, &str)]) -> Option<String> {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    let mut users: BTreeSet<&str> = BTreeSet::new();
    let mut declared: BTreeSet<PremiseName> = BTreeSet::new();
    let mut user_code: BTreeSet<&str> = BTreeSet::new();
    let mut approvals = BTreeSet::new();
    for (kind, subject) in used {
        match kind {
            PremiseKind::ExternalUser => {
                users.insert(subject);
            }
            PremiseKind::Declared(PremiseName::UserCodeOutsideProduct) => {
                user_code.insert(subject);
            }
            PremiseKind::Declared(name) => {
                declared.insert(*name);
            }
            PremiseKind::TrojanHorseReach => {}
            PremiseKind::ApprovedWindow => {
                approvals.insert(*subject);
            }
        }
    }
    let count = BTreeSet::len(&users);
    let trojan_horse_words = (trojan_horses > 0).then(|| {
        format!(
            "{trojan_horses} declared reach{}",
            if trojan_horses == 1 { "" } else { "es" }
        )
    });
    let user_words = (count > 0).then(|| format!("{count} stated external user{}", plural(count)));
    let declared_words = declared
        .into_iter()
        .map(|name| archkeel_contract::assumption_words(name).to_owned());
    // "premise user_code_outside_product (user-code site A, B)": the ids of the declared user-code sites that the PASS rests on.
    let user_code_words = (!user_code.is_empty()).then(|| {
        let ids: Vec<&str> = user_code.into_iter().collect();
        format!(
            "premise user_code_outside_product (user-code site {})",
            ids.join(", ")
        )
    });
    let approval_words = approvals.into_iter().map(|id| format!("assumption {id}"));
    let parts: Vec<String> = approval_words
        .chain(trojan_horse_words)
        .chain(user_code_words)
        .chain(user_words)
        .chain(declared_words)
        .collect();
    match parts.as_slice() {
        [] => None,
        [_, ..] => Some(parts.join(" and ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_one_word_and_the_words_of_a_run_name_each_premise() {
        for kind in [
            PremiseKind::TrojanHorseReach,
            PremiseKind::ExternalUser,
            PremiseKind::Declared(PremiseName::StandardLibraryUnchanged),
        ] {
            assert_eq!(of_kind_word(kind_word(kind)), Some(kind));
        }
        assert_eq!(of_kind_word("other"), None);
        assert_eq!(premise_words(0, &[]), None);
        assert_eq!(
            premise_words(1, &[(PremiseKind::TrojanHorseReach, "D")]).as_deref(),
            Some("1 declared reach")
        );
        let used = [
            (PremiseKind::ExternalUser, "a:x"),
            (PremiseKind::ExternalUser, "a:x"),
            (PremiseKind::ExternalUser, "a:y"),
            (
                PremiseKind::Declared(PremiseName::StandardLibraryUnchanged),
                "app",
            ),
        ];
        assert_eq!(
            premise_words(2, &used).as_deref(),
            Some(
                "2 declared reaches and 2 stated external users and the premise that \
                 outside code leaves the standard library unchanged"
            )
        );
    }

    #[test]
    fn a_user_code_site_has_its_own_words_and_is_no_declared_reach() {
        let used = [
            (
                PremiseKind::Declared(PremiseName::UserCodeOutsideProduct),
                "EVAL-B",
            ),
            (
                PremiseKind::Declared(PremiseName::UserCodeOutsideProduct),
                "EVAL-A",
            ),
            (
                PremiseKind::Declared(PremiseName::UserCodeOutsideProduct),
                "EVAL-A",
            ),
        ];
        assert_eq!(
            premise_words(0, &used).as_deref(),
            Some("premise user_code_outside_product (user-code site EVAL-A, EVAL-B)")
        );
        assert_eq!(
            premise_words(1, &used).as_deref(),
            Some("1 declared reach and premise user_code_outside_product (user-code site EVAL-A, EVAL-B)")
        );
    }

    #[test]
    fn the_premise_word_of_the_facts_is_the_word_of_the_contract() {
        assert_eq!(
            archkeel_facts::type_reach::PREMISE,
            archkeel_contract::premise_word(PremiseName::RustTypeReach)
        );
    }
}
