// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use archkeel_store::{BaseIndex, STRIPPED_BODY_FIELDS};
use serde_json::{Map, Value};

use super::*;

#[path = "code_store_fixture.rs"]
mod code_store_fixture;
#[path = "code_store_conflict_tests.rs"]
mod conflict;
use code_store_fixture::{
    build_code_delta_fixture, build_code_delta_fixture_with_inferred_receiver,
};

fn base_call(index: &mut BaseIndex, key: &str, target: &str) {
    index.insert_test_call(
        key,
        "definition:TSDEF-1111111111111111",
        target,
        "EVD-8888888888888888",
    );
}

fn part<'a>(
    facts: &'a archkeel_facts::envelope::Facts,
    explorer: &'a crate::explorer::ExplorerPart,
) -> CodePartInput<'a> {
    CodePartInput {
        part_id: None,
        explorer,
        facts: Some(facts),
        project_gap: None,
    }
}

#[test]
fn a_second_site_without_a_line_does_not_make_a_body_unique() {
    let (mut facts, mut explorer) = build_code_delta_fixture();
    let second = &mut facts.evidence[0];
    second.line = 0;
    second.end_line = 0;
    let symbol = &mut explorer.symbols.as_mut().unwrap()[0];
    assert_eq!(symbol.id.as_str(), "TSDEF-1111111111111111");
    symbol.evidence_ids.push(second.id.clone());
    let spans = collect_definition_body_spans(
        &[part(&facts, &explorer)],
        &BTreeMap::from([("src/main.ts".to_owned(), "a".repeat(64))]),
    )
    .unwrap();
    assert!(spans.is_empty());
}

#[test]
fn collect_definition_body_spans_uses_body_end_line_and_skips_non_hex() {
    let (facts, explorer) = build_code_delta_fixture();
    let hex_a = "a".repeat(64);
    let hex_b = "b".repeat(64);
    let mut digests = BTreeMap::new();
    digests.insert("src/main.ts".to_owned(), hex_a);
    digests.insert("tests/main.test.ts".to_owned(), hex_b);
    digests.insert("src/dep.ts".to_owned(), "missing".to_owned());

    let spans =
        collect_definition_body_spans(&[part(&facts, &explorer)], &digests).expect("collect spans");

    assert_eq!(spans.len(), 2);
    let prod = spans
        .iter()
        .find(|s| s.id == "definition:TSDEF-1111111111111111")
        .expect("prod span");
    assert_eq!(prod.path, "src/main.ts");
    assert_eq!((prod.start_line, prod.end_line), (5, 12));
    let test = spans
        .iter()
        .find(|s| s.id == "definition:TSDEF-3333333333333333")
        .expect("test span");
    assert_eq!((test.start_line, test.end_line), (4, 8));
}

fn assert_delta_elements_and_relations(tables: &crate::code_store::CodeTables) {
    // 1. Test delta only: prod modules/defs are absent from code_element; test module + test def are present.
    let elem_ids: BTreeSet<&str> = tables.code_element.iter().map(|e| e.id.as_str()).collect();
    assert!(elem_ids.contains("module:tests.main_test"));
    assert!(elem_ids.contains("definition:TSDEF-3333333333333333"));
    assert!(!elem_ids.contains("module:app.main"));
    assert!(!elem_ids.contains("definition:TSDEF-1111111111111111"));

    // 2 & 3. Relations: test call/import, navigation source_call, and superseded unresolved prod call;
    // resolved prod call and prod import already in Base MUST NOT appear in code_relation or superseded_relations.
    let rel_by_id: BTreeMap<&str, _> = tables
        .code_relation
        .iter()
        .map(|r| (r.id.as_str(), r))
        .collect();
    assert!(rel_by_id.contains_key("relation:call:TSCALL-3333333333333333"));
    assert!(rel_by_id.contains_key("relation:import_site:IMP-2222222222222222"));
    assert!(rel_by_id.contains_key("relation:call:TSCALL-1111111111111111"));
    assert!(!rel_by_id.contains_key("relation:call:TSCALL-2222222222222222"));
    assert!(!rel_by_id.contains_key("relation:import_site:IMP-1111111111111111"));
    assert!(rel_by_id
        .keys()
        .any(|k| k.starts_with("relation:source_call:")));

    // TypeScript navigation upgrade promotes `partially_resolved` -> `source_candidate`.
    let upgraded = rel_by_id["relation:call:TSCALL-1111111111111111"];
    assert_eq!(
        upgraded.resolution,
        Some(archkeel_store::RelationResolution::SourceCandidate)
    );
    assert_eq!(
        upgraded.target.as_deref(),
        Some("definition:TSDEF-2222222222222222")
    );
    assert_eq!(
        tables.code_superseded_relation,
        vec!["relation:call:TSCALL-1111111111111111".to_owned()]
    );
}

fn assert_body_stripping_and_fks(tables: &crate::code_store::CodeTables) {
    for el in &tables.code_element {
        let obj: Map<String, Value> = serde_json::from_str(&el.body).expect("elem body json");
        for &stripped in STRIPPED_BODY_FIELDS {
            assert!(!obj.contains_key(stripped), "elem leaked {stripped}");
        }
    }
    for rel in &tables.code_relation {
        let obj: Map<String, Value> = serde_json::from_str(&rel.body).expect("rel body json");
        for &stripped in STRIPPED_BODY_FIELDS {
            assert!(!obj.contains_key(stripped), "rel leaked {stripped}");
        }
        for column in ["resolution", "fact_id", "part"] {
            assert!(!obj.contains_key(column), "rel repeats column {column}");
        }
    }

    let file_ids: BTreeSet<i64> = tables.source_file.iter().map(|f| f.file_id).collect();
    let local: BTreeSet<_> = tables.location.iter().map(|l| l.loc_id).collect();
    assert!(local.contains(&1));
    assert!(file_ids.contains(&1));
    assert!(tables
        .code_relation_evidence
        .iter()
        .all(|e| local.contains(&e.loc_id)));
    for loc in &tables.location {
        assert!(
            file_ids.contains(&loc.file_id),
            "orphan location file_id {}",
            loc.file_id
        );
    }
}

fn assert_files_gaps_and_coverage(tables: &crate::code_store::CodeTables) {
    assert_eq!(tables.code_body.len(), 2);
    assert!(tables
        .code_file_gap
        .iter()
        .any(|g| g.kind == "collection_gap" && g.reason == "parse_error"));
    assert!(tables
        .code_file_gap
        .iter()
        .any(|g| g.kind == "project_gap" && g.reason == "extra/package.json: unreadable manifest"));
    let file_status: BTreeMap<&str, (&str, Option<&str>)> = tables
        .code_file
        .iter()
        .map(|f| (f.path.as_str(), (f.status.as_str(), f.reason.as_deref())))
        .collect();
    assert_eq!(
        file_status["src/broken.ts"],
        ("partial", Some("collection_gap"))
    );
    assert_eq!(
        file_status["src/unused.ts"],
        ("excluded", Some("not_selected"))
    );
    assert_eq!(
        file_status["src/deleted.ts"],
        ("missing", Some("absent_at_scan"))
    );
    let cov = tables.code_coverage.as_ref().expect("code_coverage row");
    assert_eq!(cov.test_definitions, 1);
    assert_eq!(cov.source_candidates, 1);
    assert_eq!(cov.statically_resolved_calls, 3);
    assert_eq!(cov.unlinked_calls, 0);
    let main = tables
        .code_file
        .iter()
        .find(|f| f.path == "src/main.ts")
        .unwrap();
    assert_eq!(main.calls, Some(2));
    assert_eq!(main.unlinked_calls, Some(0));
    assert_eq!(
        tables.code_file.iter().filter_map(|f| f.calls).sum::<i64>(),
        3
    );
}

#[test]
fn file_counts_distinguish_an_empty_call_inventory_from_an_absent_one() {
    let (facts, mut explorer) = build_code_delta_fixture();
    explorer.source_call_candidates.clear();
    for (calls, expected) in [(Some(Vec::new()), Some(0)), (None, None)] {
        explorer.calls = calls;
        let tables = prepare_code_store(
            &[part(&facts, &explorer)],
            &CodeStoreContext {
                file_digests: &BTreeMap::new(),
                body_digests: &BTreeMap::new(),
                base_index: &BaseIndex::default(),
                project_gaps: &[],
            },
        )
        .unwrap();
        let main = tables
            .code_file
            .iter()
            .find(|f| f.path == "src/main.ts")
            .unwrap();
        assert_eq!(main.calls, expected);
        assert_eq!(main.unlinked_calls, expected);
    }
}

#[test]
fn code_delta_keeps_all_location_references_local() {
    let (mut facts, explorer) = build_code_delta_fixture();
    facts.coverage.source_call_limitations = vec!["worker_failed".into()];
    let mut file_digests = BTreeMap::new();
    file_digests.insert("src/main.ts".to_owned(), "1".repeat(64));
    file_digests.insert("src/dep.ts".to_owned(), "2".repeat(64));
    file_digests.insert("tests/main.test.ts".to_owned(), "3".repeat(64));
    file_digests.insert("src/broken.ts".to_owned(), "4".repeat(64));
    file_digests.insert("src/unused.ts".to_owned(), "5".repeat(64));
    file_digests.insert("src/deleted.ts".to_owned(), "missing".to_owned());

    let mut body_digests = BTreeMap::new();
    body_digests.insert(
        "definition:TSDEF-1111111111111111".to_owned(),
        "f".repeat(64),
    );
    body_digests.insert(
        "definition:TSDEF-3333333333333333".to_owned(),
        "e".repeat(64),
    );

    let mut base_index = BaseIndex::default();
    base_index.element_ids.extend([
        "module:app.main".into(),
        "module:app.dep".into(),
        "definition:TSDEF-1111111111111111".into(),
        "definition:TSDEF-2222222222222222".into(),
    ]);
    base_index.relation_ids.extend([
        "relation:call:TSCALL-1111111111111111".into(),
        "relation:import_site:IMP-1111111111111111".into(),
    ]);
    base_call(
        &mut base_index,
        "relation:call:TSCALL-2222222222222222",
        "definition:TSDEF-2222222222222222",
    );

    let ctx = CodeStoreContext {
        file_digests: &file_digests,
        body_digests: &body_digests,
        base_index: &base_index,
        project_gaps: &[CodeProjectGap {
            part: Some("extra".to_owned()),
            id: "GAP_PROJ".to_owned(),
            manifest: "extra/package.json".to_owned(),
            reason: "unreadable manifest".to_owned(),
        }],
    };
    let tables = prepare_code_store(&[part(&facts, &explorer)], &ctx).expect("prepare_code_store");

    assert_delta_elements_and_relations(&tables);
    assert_body_stripping_and_fks(&tables);
    assert_files_gaps_and_coverage(&tables);
    let limitations = tables
        .code_coverage
        .unwrap()
        .call_coverage_limitations_json
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&limitations).unwrap(),
        serde_json::json!([{"part": null, "reason": "worker_failed"}])
    );
}

#[test]
fn navigation_target_survives_without_a_caller_definition() {
    let (mut facts, _) = build_code_delta_fixture();
    for section in &mut facts.sections {
        if let archkeel_facts::Section::Calls(rows) = section {
            if let archkeel_facts::CallFact::Calls(call) = &mut rows[0].data {
                call.source_definition_id = archkeel_facts::nullable::Nullable::Absent;
            }
        }
    }
    let explorer = crate::explorer::explorer_parts(Some((&facts, true)), true, None, None)
        .pop()
        .unwrap();
    let key = "relation:call:TSCALL-1111111111111111";
    let mut base_index = BaseIndex::default();
    base_index
        .element_ids
        .insert("definition:TSDEF-1111111111111111".into());
    base_call(&mut base_index, key, "definition:TSDEF-2222222222222222");
    let tables = prepare_code_store(
        &[part(&facts, &explorer)],
        &CodeStoreContext {
            file_digests: &BTreeMap::new(),
            body_digests: &BTreeMap::new(),
            base_index: &base_index,
            project_gaps: &[],
        },
    )
    .expect("project callerless site");
    let coverage = tables.code_coverage.unwrap();
    assert_eq!(coverage.statically_resolved_calls, 3);
    assert_eq!(coverage.source_candidates, 1);
    assert_eq!(tables.code_superseded_relation, [key]);
    let call = tables.code_relation.iter().find(|r| r.id == key).unwrap();
    assert_eq!(call.source, "module:app.main");
    assert_eq!(
        call.target.as_deref(),
        Some("definition:TSDEF-2222222222222222")
    );
}

#[test]
fn missing_candidate_declaration_keeps_only_the_written_call_evidence() {
    check_open_call(None, "TSDEF-ffffffffffffffff");
}

#[test]
fn navigation_requires_a_span_and_linked_evidence() {
    use archkeel_facts::nested::NavigationTrust;
    use archkeel_store::RelationResolution;

    for (line, trust) in [
        (0, NavigationTrust::Linked),
        (3, NavigationTrust::Unverified),
    ] {
        let (mut facts, mut explorer) = build_code_delta_fixture();
        let candidate = &mut explorer.source_call_candidates[0];
        candidate.trust = trust;
        facts
            .evidence
            .iter_mut()
            .find(|evidence| evidence.id == candidate.declaration_evidence)
            .unwrap()
            .line = line;
        let tables = prepare_code_store(
            &[part(&facts, &explorer)],
            &CodeStoreContext {
                file_digests: &BTreeMap::new(),
                body_digests: &BTreeMap::new(),
                base_index: &BaseIndex::default(),
                project_gaps: &[],
            },
        )
        .unwrap();
        let call = tables
            .code_relation
            .iter()
            .find(|row| row.fact_id.as_deref() == Some("TSCALL-1111111111111111"))
            .unwrap();
        assert_eq!(call.target, None);
        assert_eq!(call.resolution, Some(RelationResolution::PartiallyResolved));
        assert_eq!(call.evidence_count, 1);
    }
}

#[test]
fn a_production_target_does_not_replace_missing_or_conflicting_code_evidence() {
    let base = Some("definition:TSDEF-1111111111111111");
    check_open_call(base, "TSDEF-ffffffffffffffff");
    check_open_call(base, "TSDEF-2222222222222222");
}

fn check_open_call(base: Option<&str>, candidate: &str) {
    let key = "relation:call:TSCALL-1111111111111111";
    let mut index = BaseIndex::default();
    index.relation_ids.insert(key.into());
    if let Some(target) = base {
        base_call(&mut index, key, target);
    }
    let (facts, mut explorer) = build_code_delta_fixture();
    explorer.calls.as_mut().unwrap()[0].reason = Some("declaration outside selected inputs".into());
    explorer.source_call_candidates[0].declaration_id = archkeel_facts::ids::FactId::new(candidate);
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
    assert_eq!(tables.code_superseded_relation, [key]);
    let call = tables.code_relation.iter().find(|r| r.id == key).unwrap();
    assert_eq!(call.source, "definition:TSDEF-1111111111111111");
    assert!(call.target.is_none());
    let body: Value = serde_json::from_str(&call.body).unwrap();
    assert!(body["reason"]
        .as_str()
        .unwrap()
        .ends_with("declaration outside selected inputs"));
    assert!(body["target_definition_id"].is_null());
    assert!(body.get("binding").is_none());
    if candidate == "TSDEF-2222222222222222" {
        assert!(body["reason"]
            .as_str()
            .unwrap()
            .starts_with("Base and Code identify different declarations"));
        assert_eq!(
            call.resolution,
            Some(archkeel_store::RelationResolution::Unknown)
        );
    }
    assert_eq!(tables.code_coverage.unwrap().statically_resolved_calls, 2);
    let evidence: Vec<_> = tables
        .code_relation_evidence
        .iter()
        .filter(|row| row.relation_id == key)
        .map(|row| row.evidence_id.as_deref())
        .collect();
    assert_eq!(evidence, [Some("EVD-7777777777777777")]);
}

#[test]
fn colliding_call_id_across_parts_stays_ambiguous_and_is_not_upgraded() {
    let (facts_a, mut explorer_a) = build_code_delta_fixture();
    let (facts_b, mut explorer_b) = build_code_delta_fixture();
    explorer_a.set_part("part_a".to_owned());
    explorer_b.set_part("part_b".to_owned());

    let ctx = CodeStoreContext {
        file_digests: &BTreeMap::new(),
        body_digests: &BTreeMap::new(),
        base_index: &BaseIndex::default(),
        project_gaps: &[],
    };
    let tables = prepare_code_store(
        &[
            CodePartInput {
                part_id: Some("part_a"),
                explorer: &explorer_a,
                facts: Some(&facts_a),
                project_gap: None,
            },
            CodePartInput {
                part_id: Some("part_b"),
                explorer: &explorer_b,
                facts: Some(&facts_b),
                project_gap: None,
            },
        ],
        &ctx,
    )
    .expect("prepare_code_store");

    assert_eq!(tables.code_coverage.as_ref().unwrap().unlinked_calls, 2);

    let call_rels: Vec<_> = tables
        .code_relation
        .iter()
        .filter(|r| r.fact_id.as_deref() == Some("TSCALL-1111111111111111"))
        .collect();
    assert_eq!(call_rels.len(), 2);
    for rel in call_rels {
        assert_eq!(
            rel.resolution,
            Some(archkeel_store::RelationResolution::PartiallyResolved)
        );
        assert_eq!(rel.target, None);
    }
}

#[test]
fn inferred_receiver_does_not_inflate_import_targets_or_partial_bounds() {
    let (base_facts, base_explorer) = build_code_delta_fixture();
    let (rx_facts, rx_explorer) = build_code_delta_fixture_with_inferred_receiver();
    let empty_base = BaseIndex::default();
    let ctx = CodeStoreContext {
        file_digests: &BTreeMap::new(),
        body_digests: &BTreeMap::new(),
        base_index: &empty_base,
        project_gaps: &[],
    };

    let base_tables = prepare_code_store(&[part(&base_facts, &base_explorer)], &ctx)
        .expect("baseline code store");
    let rx_tables = prepare_code_store(&[part(&rx_facts, &rx_explorer)], &ctx)
        .expect("inferred receiver code store");

    assert!(rx_tables
        .code_relation
        .iter()
        .any(|r| r.kind == archkeel_store::RelationKind::InferredReceiver
            && r.fact_id.as_deref() == Some("IMP-3333333333333333")));

    let import_targets_of = |tables: &crate::code_store::CodeTables| -> Value {
        let elem = tables
            .code_element
            .iter()
            .find(|e| e.id == "module:tests.main_test")
            .expect("tests.main_test module");
        let body: Map<String, Value> = serde_json::from_str(&elem.body).expect("module body");
        body.get("import_targets").cloned().expect("import_targets")
    };

    assert_eq!(
        import_targets_of(&rx_tables),
        import_targets_of(&base_tables)
    );
}
