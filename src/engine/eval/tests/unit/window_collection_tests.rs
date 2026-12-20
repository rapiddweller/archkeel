// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::envelope::{CollectionState, ScopeStates};

use super::{eval_fixed, p0a_nodes, rust_model, SPECS};
use crate::Conformity;

#[test]
fn unsupported_windows_cannot_prove_absence_of_fixed_runtime_loads() {
    let nodes = p0a_nodes();
    for (windows, expected) in [
        (CollectionState::Complete, Conformity::Pass),
        (CollectionState::Unsupported, Conformity::Unknown),
    ] {
        let model = rust_model(&SPECS, &nodes, |reply| {
            reply.facts.coverage.scope_states = Some(ScopeStates {
                source: CollectionState::Complete,
                windows,
                source_calls: CollectionState::NotRequested,
            });
        });
        assert_eq!(eval_fixed(&model).1, expected);
    }
}
