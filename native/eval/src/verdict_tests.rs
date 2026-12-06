// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A PASS has no reason, so an unsupported reason cannot ride on a PASS, and an UNKNOWN always
//! has a reason with a text (review M6, M9 of #1090). The ruling of the report checks both again.

use super::{Decision, Verdict};
use archkeel_model::{Input, Part, Reason, Unsupported};

#[test]
fn a_fail_has_no_reason_and_an_unknown_has_a_reason_with_a_text() {
    assert_eq!(Decision::fail().reason(), None);
    assert_eq!(Decision::fail().verdict(), &Verdict::Fail);
    for reason in [
        Reason::Unsupported(Unsupported::Baseline),
        Reason::Unsupported(Unsupported::ScopeProof(Part::ForeignRule)),
        Reason::MissingInput(Input::Reply),
        Reason::NoSubjects,
        Reason::UncitedChild("a".to_owned()),
        Reason::TooManyRows("modules"),
    ] {
        let unknown = Decision::unknown(reason.clone());
        assert_eq!(unknown.verdict(), &Verdict::Unknown);
        assert_eq!(unknown.reason(), Some(&reason));
        assert!(!reason.to_string().is_empty(), "{reason:?}");
    }
}
