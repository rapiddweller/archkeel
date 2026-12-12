// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The four results of a conformity and their fixed order (AD-2260 rules 9 and 13).
//!
//! `eval` is the only maker of a verdict. A PASS that rests on an approved window is a CONDITIONAL
//! PASS: it is never a plain PASS.
//! The order, from the strongest to the weakest claim, is PASS, CONDITIONAL PASS, UNKNOWN, FAIL.
//! One FAIL makes the scope FAIL, and any UNKNOWN forbids an unconditional PASS.

#[cfg(test)]
mod tests {
    use crate::Conformity;
    use crate::Conformity::{ConditionalPass, Fail, Pass, Unknown};

    #[test]
    fn a_premise_never_softens_a_fail_or_an_unknown() {
        assert_eq!(Fail.under_premise(), Fail);
        assert_eq!(Unknown.under_premise(), Unknown);
        assert_eq!(Pass.under_premise(), ConditionalPass);
        assert_eq!(ConditionalPass.under_premise(), ConditionalPass);
    }

    #[test]
    fn the_order_is_fail_unknown_conditional_pass_pass() {
        assert_eq!(Conformity::fold([]), None);
        assert_eq!(
            Conformity::fold([Pass, ConditionalPass]),
            Some(ConditionalPass)
        );
        assert_eq!(
            Conformity::fold([Pass, ConditionalPass, Unknown]),
            Some(Unknown)
        );
        assert_eq!(
            Conformity::fold([Pass, ConditionalPass, Unknown, Fail]),
            Some(Fail)
        );
        assert_eq!(Conformity::fold([Fail, Pass]), Some(Fail));
    }
}
