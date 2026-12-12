// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The rules that a dropped pair gap holds (AD-418), over the H-typescript reply as a reply of
//! the profile whose host drops an allowed pair gap.
//!
//! The drop rule reads selector texts, not the sides of a rule. So a gap that it drops can still
//! lie on a whole-component side of a `forbidden_dependency` rule, or end in a module that can
//! re-export an external package (`archkeel_model` `dropped_gaps_tests.rs`). Such a gap holds the rule (UNKNOWN, named), where the
//! reference engine forgets it. A dropped gap that no reading sees changes no rule and not the
//! run, as in the reference engine. The assertions read the text of the reason, so they say the
//! same on a core that names the gap by another type.

use serde_json::Value;

use crate::direction_tests::{both, unchanged, MAIN};
use crate::gap_scope_tests::{
    dropping, dropping_settings, failed, gap, held, run, word, Run, LOCAL, ORDER, PAGE,
};

fn dropped(
    contract: impl FnOnce(&mut Vec<(&'static str, Value)>),
    reply: impl FnOnce(&mut Value) + Clone,
) -> Run {
    run(contract, both(dropping, reply), dropping_settings()).unwrap_or_else(failed)
}

#[test]
fn a_dropped_gap_that_can_hide_a_private_name_holds_requires_and_the_run() {
    let found = dropped(unchanged, gap(MAIN.0, PAGE));
    assert_eq!(found.0.len(), 9, "{:?}", found.0);
    for (rule, (word, why)) in &found.0 {
        if rule == "REQUIRES" {
            assert_eq!(word, "UNKNOWN");
            assert_eq!(why.as_ref(), found.1.as_ref().err());
        } else {
            assert_eq!((word.as_str(), why), ("PASS", &None), "{rule}");
        }
    }
    assert!(found.1.is_err());
}

#[test]
fn a_gap_on_a_forbidden_pair_is_kept_and_never_passes() {
    // domain does not require data: the drop rule keeps `order -> local`.
    let shown = [format!("{ORDER} -> {LOCAL}")];
    let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
    let found = dropped(unchanged, gap(ORDER, LOCAL));
    assert!(held(&found, "DOMAIN-NO-DATA", &shown), "{:?}", found.0);
    assert_ne!(word(&found, "DOMAIN-NO-DATA"), "PASS");
}
