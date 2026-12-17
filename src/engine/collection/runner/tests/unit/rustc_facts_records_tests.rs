// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn sharing_a_body_preserves_each_header_and_never_approves_a_changed_row() {
    let text = concat!(
        "{\"cfg\":\"default\"}\n",
        "{\"k\":\"str\",\"v\":[\"app\"]}\n",
        "{\"k\":\"indirect_call\",\"module\":0,\"owner_file\":0,\"file\":0,\"kind\":0}\n",
        "{\"k\":\"end\",\"lines\":3}\n"
    );
    let mut verification = crate::rustc_facts_analysis_cache::VerificationCache::default();
    assert_eq!(verification.bodies.header(text).unwrap()["cfg"], "default");
    verification.clear_sources();
    let checked = &mut verification.bodies;
    assert_eq!(checked.0.len(), 1);
    let other = text.replace("default", "other");
    assert_eq!(checked.header(&other).unwrap()["cfg"], "other");
    assert!(checked.header(&text.replace("[\"app\"]", "[]")).is_none());
    assert!(checked
        .header(&text.replace("\"str\"", "\"wrong\""))
        .is_none());
    assert!(checked.header(&text.replace("\"app\"", "42")).is_none());
    let bad = text.replace("\"kind\":0", "\"kind\":1");
    assert!(checked.header(&bad).is_none());
    assert!(checked.header(&bad).is_none());
    assert!(checked
        .header(&text.replace("\"lines\":3", "\"lines\":4"))
        .is_none());
    assert!(checked
        .header(&text.replace("{\"cfg\"", "broken"))
        .is_none());
}

#[test]
fn an_impossible_end_count_refuses_the_receipt() {
    let text = concat!(
        "{\"k\":\"build\"}\n",
        "{\"k\":\"str\",\"v\":[]}\n",
        "{\"k\":\"end\",\"lines\":18446744073709551615}\n"
    );
    assert!(load(text).is_none());
}

#[test]
fn an_indirect_record_keeps_its_source_position_and_compiler_facts() {
    let text = concat!(
            "{\"k\":\"build\"}\n",
            "{\"k\":\"str\",\"v\":[\"app\",\"src/lib.rs\",\"fn_pointer\",\"app::run\",\"fn() -> u8\",\"call()\"]}\n",
            "{\"k\":\"indirect_inventory\",\"complete\":true}\n",
            "{\"k\":\"indirect_call\",\"module\":0,\"owner_file\":1,\"file\":1,\"line\":9,\"kind\":2,\"item\":3,\"signature\":4,\"expression\":5}\n",
            "{\"k\":\"end\",\"lines\":4}\n"
        );
    let (_, rows, complete) = load(text).unwrap();
    let call = &rows[1];
    assert!(complete);
    assert_eq!(call["module"], "app");
    assert_eq!(call["file"], "src/lib.rs");
    assert_eq!(call["kind"], "fn_pointer");
    assert_eq!(call["line"], 9);
    assert_eq!(call["item"], "app::run");
    assert_eq!(call["signature"], "fn() -> u8");
    assert_eq!(call["expression"], "call()");
}

#[test]
fn a_bad_row_leaves_the_other_compiler_observations_visible() {
    let text = concat!(
            "{\"k\":\"build\"}\n",
            "{\"k\":\"str\",\"v\":[\"app\",\"src/lib.rs\",\"callback_handover\",\"dyn Fn()\"]}\n",
            "{\"k\":\"indirect_inventory\",\"complete\":true}\n",
            "{\"k\":\"indirect_call\",\"module\":0,\"owner_file\":1,\"file\":1,\"line\":9,\"kind\":2,\"callbacks\":[[0,3]]}\n",
            "{\"k\":\"indirect_call\",\"module\":99}\n",
            "{\"k\":\"end\",\"lines\":5}\n"
        );
    let (_, rows, complete) = load(text).unwrap();
    assert!(!complete);
    assert!(CheckedBodies::default().header(text).is_none());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["callbacks"], serde_json::json!([[0, "dyn Fn()"]]));
}
