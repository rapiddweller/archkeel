// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_facts::ids::FactId;
use archkeel_facts::vocab::Status;
use archkeel_store::RelationResolution;

use super::*;

const KEY: &str = "relation:call:TSCALL-1111111111111111";
const WRITTEN: &str = "TSDEF-1111111111111111";
const OTHER: &str = "TSDEF-2222222222222222";

/// The stored row of a call with its own target next to a linked candidate.
fn stored(base: bool, candidate: &str) -> (Option<String>, Option<RelationResolution>, String) {
    let mut index = BaseIndex::default();
    if base {
        index.relation_ids.insert(KEY.into());
        base_call(&mut index, KEY, &format!("definition:{WRITTEN}"));
    }
    let (facts, mut explorer) = build_code_delta_fixture();
    let call = &mut explorer.calls.as_mut().unwrap()[0];
    call.status = Status::Resolved;
    call.target_definition_id = Some(FactId::new(WRITTEN));
    explorer.source_call_candidates[0].declaration_id = FactId::new(candidate);
    let tables = prepare_code_store(
        &[part(&facts, &explorer)],
        &CodeStoreContext {
            file_digests: &BTreeMap::new(),
            body_digests: &BTreeMap::new(),
            base_index: &index,
            project_gaps: &[],
        },
    )
    .unwrap();
    assert_eq!(tables.code_superseded_relation.len(), usize::from(base));
    let row = tables.code_relation.iter().find(|r| r.id == KEY).unwrap();
    let body: Value = serde_json::from_str(&row.body).unwrap();
    assert_eq!(body["target_definition_id"].is_null(), row.target.is_none());
    let reason = body["reason"].as_str().unwrap_or_default().to_owned();
    (row.target.clone(), row.resolution, reason)
}

#[test]
fn a_link_to_another_declaration_opens_a_call_with_its_own_target() {
    for base in [false, true] {
        let (target, resolution, reason) = stored(base, OTHER);
        assert_eq!(target, None);
        assert_eq!(resolution, Some(RelationResolution::Unknown));
        assert!(reason.starts_with("The call and its navigation link identify different"));
    }
}

#[test]
fn a_link_to_the_same_declaration_keeps_the_target() {
    let (target, resolution, _) = stored(false, WRITTEN);
    assert_eq!(target, Some(format!("definition:{WRITTEN}")));
    assert_eq!(resolution, Some(RelationResolution::Resolved));
}
