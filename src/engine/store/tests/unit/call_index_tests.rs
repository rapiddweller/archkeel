// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

#[test]
fn reuse_requires_the_same_endpoints_and_site_with_a_written_proof() {
    use super::{BaseCall, BaseIndex};
    use crate::RelationResolution::{Resolved, SourceCandidate};
    let mut index = BaseIndex::default();
    index.calls.insert(
        "call".into(),
        BaseCall {
            source: "caller".into(),
            target: Some("callee".into()),
            resolution: Some(Resolved),
            evidence: vec![Some("site".into()), Some("proof".into())],
            expression_proof: Some("proof".into()),
        },
    );
    let candidate = |index: &BaseIndex| {
        index.matches_call(
            "call",
            "caller",
            "callee",
            SourceCandidate,
            ["site"].into_iter(),
        )
    };
    assert!(candidate(&index));
    assert!(index.matches_call(
        "call",
        "caller",
        "callee",
        Resolved,
        ["site", "proof"].into_iter()
    ));
    assert!(!index.matches_call(
        "call",
        "other",
        "callee",
        SourceCandidate,
        ["site"].into_iter()
    ));
    assert!(!index.matches_call(
        "call",
        "caller",
        "other",
        SourceCandidate,
        ["site"].into_iter()
    ));
    assert!(!index.matches_call(
        "call",
        "caller",
        "callee",
        SourceCandidate,
        ["elsewhere"].into_iter()
    ));
    index.calls.get_mut("call").unwrap().evidence.pop();
    assert!(!candidate(&index));
}
