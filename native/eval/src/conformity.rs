// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The four results of a conformity and their fixed order (AD-2260 rules 9 and 13).
//!
//! `eval` is the only maker of a verdict. A PASS that rests on a premise (an approved window, a
//! declared reach, a premise of the contract) is a CONDITIONAL PASS: it is never a plain PASS.
//! The order, from the strongest to the weakest claim, is PASS, CONDITIONAL PASS, UNKNOWN, FAIL.
//! One FAIL makes the scope FAIL, and any UNKNOWN forbids an unconditional PASS.

use archkeel_model::Verdict;

/// The result of a rule, a part or a system. The order of the variants is the order of the
/// aggregation: the greater result wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Conformity {
    /// Conformity is proven in the checked scope, with no premise.
    Pass,
    /// Conformity holds under named premises or approved windows.
    ConditionalPass,
    /// The evidence is not enough for a verdict.
    Unknown,
    /// A violation is proven.
    Fail,
}

impl Conformity {
    /// The result of a rule with this verdict that rests on `premises` premises. A violation or a
    /// missing measurement is never softened by a premise.
    pub fn of(verdict: &Verdict, premises: usize) -> Self {
        match verdict {
            Verdict::Fail => Self::Fail,
            Verdict::Unknown => Self::Unknown,
            Verdict::Pass(_) => Self::passing(premises),
        }
    }

    /// The result of a rule that the model decided PASS and that rests on `premises` premises.
    pub fn passing(premises: usize) -> Self {
        if premises == 0 {
            Self::Pass
        } else {
            Self::ConditionalPass
        }
    }

    /// The result of a scope from the results of its parts. A scope without a part is PASS.
    pub fn fold(parts: impl IntoIterator<Item = Self>) -> Self {
        parts.into_iter().max().unwrap_or(Self::Pass)
    }
}

#[cfg(test)]
mod tests {
    use archkeel_model::Verdict;

    use super::Conformity::{ConditionalPass, Fail, Pass, Unknown};
    use super::*;

    #[test]
    fn a_premise_never_softens_a_fail_or_an_unknown() {
        assert_eq!(Conformity::of(&Verdict::Fail, 1), Fail);
        assert_eq!(Conformity::of(&Verdict::Unknown, 1), Unknown);
        assert_eq!(Conformity::passing(0), Pass);
        assert_eq!(Conformity::passing(2), ConditionalPass);
    }

    #[test]
    fn the_order_is_fail_unknown_conditional_pass_pass() {
        assert_eq!(Conformity::fold([]), Pass);
        assert_eq!(Conformity::fold([Pass, ConditionalPass]), ConditionalPass);
        assert_eq!(Conformity::fold([Pass, ConditionalPass, Unknown]), Unknown);
        assert_eq!(
            Conformity::fold([Pass, ConditionalPass, Unknown, Fail]),
            Fail
        );
        assert_eq!(Conformity::fold([Fail, Pass]), Fail);
    }
}
