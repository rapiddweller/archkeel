// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: `type_reach_model.rs`. Each test builds a tiny facts file by hand: one change of one fact
// moves one pair from excluded to kept. The runs with the real compiler are in `tests/rust_reach_fixtures`.

use super::{Cause, Mode, Reach, Verdict};
use crate::type_reach_facts::Facts;
use crate::type_reach_filter::Filter;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A facts file: texts in the records become ids of a string table, as the driver writes them.
fn file(records: &[Value]) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut id = |text: &str| -> Value {
        let at = names.iter().position(|n| n == text).unwrap_or_else(|| {
            names.push(text.to_string());
            names.len() - 1
        });
        json!(at)
    };
    let mut lines = vec![String::new(), String::new()];
    for record in records {
        let mut record = record.clone();
        for (key, field) in record.as_object_mut().unwrap() {
            if key == "k" || key == "line" || key == "run" {
                continue;
            }
            match field {
                Value::String(text) => *field = id(text),
                Value::Array(all) => all.iter_mut().for_each(|v| *v = id(v.as_str().unwrap())),
                _ => {}
            }
        }
        lines.push(record.to_string());
    }
    lines[0] = "{\"k\":\"build\",\"test\":false}".to_string();
    lines[1] = json!({"k": "str", "v": names}).to_string();
    lines.join("\n")
}

pub(super) fn facts(records: &[Value]) -> Facts {
    let mut facts = Facts::empty();
    facts.absorb(&file(records)).unwrap();
    facts
}

pub(super) fn module(m: &str, mentions: &[&str], dyns: &[&str], opaques: &[&str]) -> Value {
    json!({"k": "mod", "m": m, "file": "f", "mentions": mentions, "dyn": dyns, "opaque": opaques, "dyn_in": []})
}

pub(super) fn imp(module: &str, tr: Option<&str>, adts: &[&str], assoc: &[&str]) -> Value {
    json!({"k": "impl", "m": module, "trait": tr, "self_adts": adts, "assoc": assoc, "items": [], "run": true, "line": 1})
}

pub(super) fn known() -> BTreeSet<String> {
    ["a", "b", "c"]
        .iter()
        .map(|m| format!("native.k.{m}"))
        .collect()
}

pub(super) fn verdict(facts: &Facts, mode: &Mode) -> &'static str {
    let reach = Reach::new(facts, &known(), false, |_, _, _| Err(Vec::new()));
    match reach.decide(("native.k.a", "native.k.b"), mode, &mut BTreeMap::new()) {
        Verdict::Excluded => "excluded",
        Verdict::Kept(Cause::Reached, _) => "kept",
        Verdict::Kept(Cause::NoFacts, _) => "no facts",
        Verdict::Kept(Cause::NoImpl, _) => "no impl",
        Verdict::Kept(Cause::Incomplete, _) => "incomplete",
        Verdict::Kept(Cause::NonAdtSelf, _) => "non-adt self",
    }
}

pub(super) fn target() -> Value {
    imp("k::b", None, &["k::b::X"], &[])
}

#[test]
fn a_binary_body_missing_in_one_configuration_keeps_its_pair() {
    let mut caller = module("src/main.rs\0k::a", &[], &[], &[]);
    let binding = binary_module("src/main.rs\0k::a", "src/a.rs");
    caller["binary_body"] = json!(true);
    let covered = facts(&[caller.clone(), binding.clone(), target()]);
    caller["binary_body"] = json!(false);
    let mut test_only = facts(&[
        caller,
        binding,
        target(),
        module("k::bin_k::a", &[], &[], &[]),
    ]);
    let source = "native.k.bin_k.a";
    let ordinary = known();
    let bind = |root: &str, module: &str, file: Option<&str>| {
        assert_eq!(
            (root, module, file),
            ("src/main.rs", "k::a", Some("src/a.rs"))
        );
        Ok(source.to_owned())
    };
    assert!(
        Filter::new(std::slice::from_ref(&covered), &ordinary, true, bind)
            .excluded(source, "native.k.b")
    );
    test_only.configuration = Some("no-default-features".to_owned());
    let matrix = [covered, test_only];
    let filter = Filter::new(&matrix, &ordinary, true, bind);
    assert!(!filter.excluded(source, "native.k.b"));
    let hold = filter
        .dispatch_hold((source, "native.k.b"), (None, None))
        .unwrap();
    assert_eq!(hold.cause, Cause::NoFacts);
    assert_eq!(hold.configuration, "no-default-features");
}

fn binary_module(module: &str, file: &str) -> Value {
    json!({"k": "binary_module", "m": module, "file": file})
}

#[test]
fn a_test_file_cannot_complete_a_product_binding() {
    let source = "native.k.bin_k.a";
    let module_path = "src/main.rs\0k::a";
    let mut caller = module(module_path, &[], &[], &[]);
    caller["binary_body"] = json!(true);
    let mut test_file = binary_module(module_path, "src/a_test.rs");
    test_file["test"] = json!(true);
    let bind = |_: &str, _: &str, file: Option<&str>| match file {
        Some("src/a.rs" | "src/a_test.rs") => Ok(source.to_owned()),
        _ => Err(vec![source.to_owned()]),
    };
    let mut records = vec![caller, test_file, target()];
    let ordinary = known();
    let check = |facts: &Facts, exclude_tests| {
        Reach::new(facts, &ordinary, exclude_tests, bind).decide(
            (source, "native.k.b"),
            &Mode::Cha,
            &mut BTreeMap::new(),
        )
    };
    assert!(matches!(
        check(&facts(&records), true),
        Verdict::Kept(Cause::Incomplete, None)
    ));
    records.push(binary_module(module_path, "src/a.rs"));
    assert!(matches!(check(&facts(&records), true), Verdict::Excluded));
    assert!(matches!(
        check(&facts(&records), false),
        Verdict::Kept(Cause::Incomplete, None)
    ));
}

#[test]
fn a_bodyless_binary_impl_is_part_of_the_target_pool() {
    let target = "native.k.bin_k.b";
    let visible = "src/main.rs\0k::b";
    let hidden = "src/main.rs\0k::b::hidden";
    let mut items = vec![
        module("k::a", &["k::Value"], &[], &[]),
        binary_module(visible, "src/b.rs"),
        imp(visible, None, &["k::Spare"], &[]),
        imp(hidden, Some("k::Trait"), &["k::Value"], &[]),
    ];
    let bind = |_: &str, path: &str, file: Option<&str>| {
        if matches!(path, "k::b" | "k::b::hidden") && file == Some("src/b.rs") {
            Ok(target.to_owned())
        } else {
            Err(vec![target.to_owned()])
        }
    };
    let ordinary = known();
    let kept = |facts: &Facts| {
        let reach = Reach::new(facts, &ordinary, true, bind);
        reach.decide(("native.k.a", target), &Mode::Cha, &mut BTreeMap::new())
    };
    assert!(matches!(
        kept(&facts(&items)),
        Verdict::Kept(Cause::Incomplete, None)
    ));
    items.push(binary_module(hidden, "src/b.rs"));
    assert!(matches!(
        kept(&facts(&items)),
        Verdict::Kept(Cause::Reached, Some(_))
    ));

    let facts = facts(&items);
    let reach = Reach::new(&facts, &ordinary, true, bind);
    assert!(matches!(
        reach.decide((target, "native.k.a"), &Mode::Cha, &mut BTreeMap::new()),
        Verdict::Kept(Cause::NoFacts, None)
    ));
}

#[test]
fn a_mention_and_a_field_keep_the_pair_and_no_way_to_hold_the_type_excludes_it() {
    let direct = facts(&[module("k::a", &["k::b::X"], &[], &[]), target()]);
    assert_eq!(verdict(&direct, &Mode::Rta), "kept");
    let control = facts(&[module("k::a", &["k::a::Y"], &[], &[]), target()]);
    assert_eq!(verdict(&control, &Mode::Rta), "excluded");
    let field = json!({"k": "adt", "d": "k::a::W", "m": "k::a", "file": "f", "fields": ["k::b::X"], "dyn": []});
    let inside = facts(&[module("k::a", &["k::a::W"], &[], &[]), field, target()]);
    assert_eq!(verdict(&inside, &Mode::Rta), "kept");
}

#[test]
fn the_other_causes_keep_the_pair() {
    assert_eq!(verdict(&facts(&[target()]), &Mode::Rta), "no facts");
    assert_eq!(
        verdict(&facts(&[module("k::a", &[], &[], &[])]), &Mode::Rta),
        "no impl"
    );
    let blanket = imp("k::b", Some("k::Tr"), &[], &[]);
    assert_eq!(
        verdict(
            &facts(&[module("k::a", &[], &[], &[]), blanket]),
            &Mode::Rta
        ),
        "non-adt self"
    );
    let no_code = json!({"k": "impl", "m": "k::b", "trait": null, "self_adts": ["k::b::X"], "assoc": [], "items": [], "run": false, "line": 1});
    assert_eq!(
        verdict(
            &facts(&[module("k::a", &["k::b::X"], &[], &[]), no_code]),
            &Mode::Rta
        ),
        "no impl"
    );
}

#[test]
fn an_inline_module_joins_its_file_and_the_longest_known_module_wins() {
    let inline = imp("k::b::tests", None, &["k::b::X"], &[]);
    assert_eq!(
        verdict(
            &facts(&[module("k::a::inner", &["k::b::X"], &[], &[]), inline]),
            &Mode::Rta
        ),
        "kept"
    );
}

#[test]
fn a_reached_dyn_trait_adds_what_is_coerced_to_it_and_loose_adds_every_mentioned_type() {
    let coerced =
        json!({"k": "coerce", "tr": "k::Tr", "src": ["k::b::X"], "src_dyn": [], "param_in": []});
    let other =
        json!({"k": "coerce", "tr": "k::Tr", "src": ["k::c::Z"], "src_dyn": [], "param_in": []});
    let holds_dyn = module("k::a", &[], &["k::Tr"], &[]);
    let elsewhere = module("k::c", &["k::b::X"], &[], &[]);
    assert_eq!(
        verdict(&facts(&[holds_dyn.clone(), coerced, target()]), &Mode::Rta),
        "kept"
    );
    let control = facts(&[holds_dyn, other, elsewhere, target()]);
    assert_eq!(verdict(&control, &Mode::Rta), "excluded");
    assert_eq!(verdict(&control, &Mode::Loose), "kept");
}

#[test]
fn a_cast_from_a_type_parameter_takes_the_instances_of_its_function_h1() {
    let cast = json!({"k": "coerce", "tr": "k::Tr", "src": [], "src_dyn": [], "param_in": ["k::c::register"]});
    let function = json!({"k": "fn", "f": "k::c::register", "m": "k::c", "implements": null});
    let call = json!({"k": "seed", "to": "k::c::register", "args": ["k::b::X"]});
    let all = [
        module("k::a", &[], &["k::Tr"], &[]),
        cast.clone(),
        function.clone(),
        call,
        target(),
    ];
    assert_eq!(verdict(&facts(&all), &Mode::Rta), "kept");
    let without = [
        module("k::a", &[], &["k::Tr"], &[]),
        cast,
        function,
        target(),
    ];
    assert_eq!(verdict(&facts(&without), &Mode::Rta), "excluded");
}

#[test]
fn an_instance_flows_over_the_edges_of_generic_callers_and_into_trait_items() {
    let (f, g) = ("k::c::outer", "k::c::inner");
    let fns = [
        json!({"k": "fn", "f": f, "m": "k::c", "implements": null}),
        json!({"k": "fn", "f": g, "m": "k::a", "implements": "lib_ext::Item"}),
    ];
    let seed = json!({"k": "seed", "to": f, "args": ["k::b::X"]});
    let edge = json!({"k": "edge", "from": f, "to": "lib_ext::Item", "args": []});
    let all = [
        module("k::a", &[], &[], &[]),
        fns[0].clone(),
        fns[1].clone(),
        seed,
        edge,
        target(),
    ];
    assert_eq!(verdict(&facts(&all), &Mode::Rta), "kept");
}

#[test]
fn a_type_that_reaches_code_outside_the_workspace_is_coerced_there_h2() {
    let escape = json!({"k": "seed", "to": "<foreign>", "args": ["k::b::X"]});
    let implements = imp("k::c", Some("k::Tr"), &["k::b::X"], &[]);
    let holds_dyn = module("k::a", &[], &["k::Tr"], &[]);
    assert_eq!(
        verdict(
            &facts(&[holds_dyn.clone(), escape.clone(), implements, target()]),
            &Mode::Rta
        ),
        "kept"
    );
    let not_an_implementer = facts(&[holds_dyn, escape, target()]);
    assert_eq!(verdict(&not_an_implementer, &Mode::Rta), "excluded");
}

#[test]
fn the_associated_type_of_a_reached_impl_is_reached_h3() {
    let via = imp("k::c", Some("k::Tr"), &["k::c::W"], &["k::b::X"]);
    assert_eq!(
        verdict(
            &facts(&[
                module("k::a", &["k::c::W"], &[], &[]),
                via.clone(),
                target()
            ]),
            &Mode::Rta
        ),
        "kept"
    );
    assert_eq!(
        verdict(
            &facts(&[module("k::a", &[], &[], &[]), via, target()]),
            &Mode::Rta
        ),
        "excluded"
    );
}

#[test]
fn a_hidden_type_of_an_opaque_type_or_a_coroutine_is_reached_and_so_is_a_nested_one() {
    let outer = json!({"k": "opaque", "d": "k::c::outer", "hidden": [], "dyn": [], "opaque": ["k::c::inner"]});
    let inner =
        json!({"k": "opaque", "d": "k::c::inner", "hidden": ["k::b::X"], "dyn": [], "opaque": []});
    let all = [
        module("k::a", &[], &[], &["k::c::outer"]),
        outer.clone(),
        inner.clone(),
        target(),
    ];
    assert_eq!(verdict(&facts(&all), &Mode::Rta), "kept");
    assert_eq!(
        verdict(
            &facts(&[module("k::a", &[], &[], &[]), outer, inner, target()]),
            &Mode::Rta
        ),
        "excluded"
    );
}

#[test]
fn an_upcast_keeps_what_was_coerced_to_the_sub_trait() {
    let sub =
        json!({"k": "coerce", "tr": "k::Sub", "src": ["k::b::X"], "src_dyn": [], "param_in": []});
    let up =
        json!({"k": "coerce", "tr": "k::Super", "src": [], "src_dyn": ["k::Sub"], "param_in": []});
    let holds = module("k::a", &[], &["k::Super"], &[]);
    assert_eq!(
        verdict(
            &facts(&[holds.clone(), sub.clone(), up, target()]),
            &Mode::Rta
        ),
        "kept"
    );
    assert_eq!(
        verdict(&facts(&[holds, sub, target()]), &Mode::Rta),
        "excluded"
    );
}

#[test]
fn only_verified_units_are_read_and_a_merged_test_unit_adds_nothing() {
    let dir = std::env::temp_dir().join(format!("archkeel-reach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("u-1.jsonl"),
        file(&[module("k::a", &["k::b::X"], &[], &[]), target()]),
    )
    .unwrap();
    std::fs::write(
        dir.join("u-1-test.jsonl"),
        "{\"k\":\"build\",\"test\":true}\n{\"k\":\"merged\",\"into\":\"u-1\"}\n{\"k\":\"end\",\"lines\":2}\n",
    )
    .unwrap();
    std::fs::write(dir.join("stale.jsonl"), "not facts").unwrap();
    let loaded = Facts::load_dir(&dir, &["u-1".to_owned(), "u-1-test".to_owned()]).unwrap();
    assert_eq!(verdict(&loaded, &Mode::Rta), "kept");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_class_hierarchy_keeps_an_implementer_that_nothing_coerces_and_a_blanket_impl_keeps_all() {
    let holds = module("k::a", &[], &["k::Tr"], &[]);
    let implementer = imp("k::c", Some("k::Tr"), &["k::b::X"], &[]);
    let nobody = facts(&[holds.clone(), implementer, target()]);
    assert_eq!(verdict(&nobody, &Mode::Rta), "excluded");
    assert_eq!(verdict(&nobody, &Mode::Cha), "kept");
    let other = imp("k::c", Some("k::Other"), &["k::b::X"], &[]);
    assert_eq!(
        verdict(&facts(&[holds.clone(), other, target()]), &Mode::Cha),
        "excluded"
    );
    let blanket = imp("k::c", Some("k::Tr"), &[], &[]);
    let mentioned = module("k::c", &["k::b::X"], &[], &[]);
    assert_eq!(
        verdict(&facts(&[holds, blanket, mentioned, target()]), &Mode::Cha),
        "kept"
    );
}

#[test]
fn the_filter_gives_the_same_answers_whatever_the_order_of_the_questions() {
    let all = [
        module("k::a", &["k::b::X"], &[], &[]),
        module("k::c", &["k::c::Y"], &[], &[]),
        json!({"k": "coerce", "tr": "k::Tr", "src": ["k::b::X"], "src_dyn": [], "param_in": []}),
        target(),
    ];
    let loaded = [facts(&all)];
    let known = known();
    let pairs = [
        ("native.k.a", "native.k.b"),
        ("native.k.c", "native.k.b"),
        ("native.k.b", "native.k.a"),
    ];
    let forward = Filter::new(&loaded, &known, false, |_, _, _| Err(Vec::new()));
    let answers: Vec<bool> = pairs.iter().map(|(a, b)| forward.excluded(a, b)).collect();
    let backward = Filter::new(&loaded, &known, false, |_, _, _| Err(Vec::new()));
    let mut reversed: Vec<bool> = pairs
        .iter()
        .rev()
        .map(|(a, b)| backward.excluded(a, b))
        .collect();
    reversed.reverse();
    assert_eq!(answers, reversed);
    assert_eq!(answers, [false, true, false]);
    assert!(!Filter::new(&[], &known, false, |_, _, _| Err(Vec::new()))
        .excluded("native.k.a", "native.k.b"));
}
