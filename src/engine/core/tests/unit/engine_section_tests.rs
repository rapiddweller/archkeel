// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_section_named_twice_has_its_rows_built_once() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = ingest(&mut engine);
    let repeated = vec![Section::Cycles, Section::Modules, Section::Cycles];
    let rows = run_sections(&mut engine, &repeated).sections;
    let sections: Vec<Section> = rows.iter().map(|(section, _)| *section).collect();
    assert_eq!(sections, [Section::Cycles, Section::Modules]);
}

#[test]
fn a_reply_that_is_not_compressed_is_refused_by_admission() {
    let mut engine = Engine::default();
    let answer = engine.answer(Request::Ingest {
        reply: b"{}".to_vec(),
        inflate_limit: LIMIT,
    });
    assert!(
        matches!(answer, Answer::Reply(ReplyState::Refused(message)) if message.contains("compressed"))
    );
}

#[test]
fn the_report_is_unsupported_until_slice_0d() {
    let answer = Engine::default().answer(Request::Report);
    assert!(matches!(
        answer,
        Answer::Report(Reason::Unsupported(Unsupported::Report))
    ));
}

#[test]
fn a_warning_cannot_hide_the_producer_hold() {
    for (effect, held) in [("warn", "producer"), ("enforce", "REQUIRES")] {
        let mut engine = Engine::default();
        let mut rule = shop_rule("REQUIRES").unwrap();
        rule["effect"] = json!(effect);
        engine.answer(Request::Contract(nodes_of(&shop_with(vec![rule]))));
        engine.hold_unverified_reply(Some("unverified reply".to_owned()));
        let (frame, reasons) = ruled(&mut engine, CoreInputs::default());
        assert_eq!(frame["status"], "UNKNOWN");
        assert_eq!(reasons.len(), 1);
        assert!(reasons[held].contains("unverified reply"));
    }
}

#[test]
fn a_section_without_a_contract_or_a_reply_names_the_missing_input() {
    let mut engine = Engine::default();
    let rows = run_sections(&mut engine, &[Section::Metrics]).sections;
    assert_eq!(
        rows,
        vec![(
            Section::Metrics,
            Err("missing input: no valid contract".to_owned())
        )],
    );
    // A section of slice S3 needs only the reply part of the model: it names the reply.
    let rows = run_sections(&mut engine, &[Section::Modules]).sections;
    assert_eq!(
        rows,
        vec![(
            Section::Modules,
            Err("missing input: no valid collector reply".to_owned())
        )],
    );
    let _ = engine.answer(Request::Contract(native_contract()));
    let rows = run_sections(&mut engine, &[Section::Metrics]).sections;
    assert_eq!(
        rows,
        vec![(
            Section::Metrics,
            Err("missing input: no valid collector reply".to_owned())
        )],
    );
}

#[test]
fn the_uml_target_of_a_contract_is_an_unknown_row_with_its_cause() {
    let mut engine = Engine::default();
    let mut root = archkeel_contract::testing::node("shop");
    root["declarations"] = json!({"uml": {"schema_version": "1.1.0"}});
    let _ = engine.answer(Request::Contract(nodes_of(&[("", root)])));
    let row = crate::contract::uml_row(engine.usable(), ".archkeel.json");
    let row = row.map(|(id, target)| match target {
        archkeel_model::UmlTarget::Gap(gap) => format!("{id}: {}", Reason::Uml(gap)),
        archkeel_model::UmlTarget::Compare(_) => format!("{id}: compared"),
    });
    assert_eq!(
        row.as_deref(),
        Some("UML-TARGET-c8154f2f7ddaf14c: the UML target: it declares no entity, relationship or scope")
    );
}

/// A system run joins its parts; two parts that hold the same modules cannot be joined, and the run is refused by name
/// instead of keeping the first part alone.
#[test]
fn two_parts_that_hold_the_same_modules_are_refused_by_name_and_never_reduced_to_one() {
    let mut engine = Engine::default();
    let _ = engine.answer(Request::Contract(native_contract()));
    let _ = ingest(&mut engine);
    assert!(engine.inputs().1.is_ok(), "one part derives alone");
    let reply = archkeel_admission::ingest_reply(&golden_reply(), LIMIT).expect("the golden reply");
    let settings = Settings::new(
        "shop".to_owned(),
        archkeel_facts::envelope::Profile::parse(&golden_profile())
            .map(archkeel_facts::envelope::Profile::analysis_capabilities),
        Vec::new(),
    );
    engine.add_part(reply, settings, None);
    let refused = engine.inputs().1.expect_err("the join is refused");
    assert!(
        refused.to_string().contains("cannot be joined"),
        "{refused}"
    );
    let refusal = refused.to_string();
    assert!(refusal.contains("DuplicateModule"), "{refusal}");
    assert!(refusal.contains("is held by 2 parts"), "{refusal}");
    assert_eq!(refusal.matches("namespace ").count(), 2, "{refusal}");
}
