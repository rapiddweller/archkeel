// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: the invariant of the extraction. The count of the tree must equal what the scan read,
// for each shape of node, with and without the test items that the scan leaves out.

use std::collections::BTreeSet;

use super::super::scan;

/// The count of the tree, and what the scan read as nodes: references and calls of the tree.
fn counted(text: &str, exclude_tests: bool) -> (usize, usize) {
    let found = scan(text, &BTreeSet::new(), exclude_tests).unwrap();
    let tally = found.tally;
    let read = found.references.len() - tally.unseen + found.macro_calls.len() - tally.hidden;
    (tally.expected, read)
}

#[test]
fn the_count_equals_the_scan_for_each_shape_of_node() {
    let text = "use a::{b, c as d, e::*, f::{self}};\nextern crate g;\nextern crate self as h;\n\
        #[i::j(k::l)]\nstruct S;\nmacro_rules! m { () => { n::o() } }\n\
        fn f() { p::q(); println!(\"{}\", r::s); m!(); t::u!(v::w!()); let _: x::Y; }\n\
        impl z::T for S { fn g(&self) { y::h(); } }\nmod inner { pub use super::a::b; }\n";
    let (expected, read) = counted(text, false);
    assert_eq!(expected, read);
    assert!(expected >= 14, "{expected}");
}

#[test]
fn the_count_leaves_out_what_the_scan_leaves_out_of_a_test_build() {
    let text = "use a::b;\n#[cfg(test)]\nmod tests { use c::d; fn t() { e::f(); g!(); } }\n\
        fn f() {\n#[cfg(test)]\nh::i();\nj::k();\n}\n";
    let (expected, read) = counted(text, true);
    assert_eq!(expected, read);
    assert_eq!(expected, 2);
    let (all, read) = counted(text, false);
    assert_eq!(all, read);
    assert_eq!(all, expected);
}

#[test]
fn every_syntax_walk_uses_the_same_member_scope() {
    let text = r#"
        #[cfg(any(test, feature = "probe"))] use dev::Hidden;
        struct S { #[cfg(feature = "probe")] field: dev::Field }
        impl S { #[cfg(feature = "probe")] fn hidden() { dev::method(); } }
        trait T { #[cfg(feature = "probe")] fn hidden() { dev::default(); } }
        fn run() {
            #[cfg(feature = "probe")] let _ = dev::local();
            #[cfg(feature = "probe")] dev::call();
            #[cfg(feature = "probe")] dev::bind!();
            #[cfg(any(feature = "probe", feature = "live"))] real::call();
        }
    "#;
    let features = BTreeSet::from(["probe".to_owned(), "live".to_owned()]);
    let checked = BTreeSet::from(["probe".to_owned()]);
    let read = |production, index| {
        super::super::scan_sources(
            text,
            &features,
            crate::attrs::Scope::new(production, index, Some(&checked)),
        )
        .unwrap()
    };
    let found = read(true, false);
    assert_eq!(found.tally.expected, 1);
    assert_eq!(found.references.len(), 1);
    assert_eq!(found.references[0].path, "real::call");
    assert_eq!(found.call_sites().len(), 1);
    assert_eq!(found.call_sites()[0].expression, "real::call");
    assert!(!found.conditional_use && !found.placed_macros);
    assert!(!found.names.contains("Hidden"));
    for full in [read(false, false), read(true, true)] {
        assert_eq!(full.call_sites().len(), 6);
        assert!(full.conditional_use && full.placed_macros);
        assert!(full.names.contains("Hidden"));
        assert_eq!(
            full.tally.expected,
            full.references.len() + full.macro_calls.len() - full.tally.unseen
        );
    }
}

#[test]
fn a_feature_filter_cannot_create_a_call_witness_that_source_alone_cannot_replay() {
    let text = r#"fn run() { #[cfg(feature = "probe")] debug(); live(); }"#;
    let features = BTreeSet::from(["probe".to_owned()]);
    let scope = crate::attrs::Scope::new(true, false, Some(&features));
    let found = super::super::scan_sources(text, &features, scope).unwrap();
    let replay = super::super::written_calls(text, &[text], true, false).unwrap();
    assert_eq!(found.call_sites().len(), 1);
    let live = &found.call_sites()[0];
    assert_eq!(live.expression, "live");
    assert!(live.reason.is_some());
    assert_eq!(live.reason, replay[1].reason);
}

#[test]
fn a_doc_attribute_that_calls_a_macro_is_counted_like_code() {
    let text = "#![doc = include_str!(\"../README.md\")]\n#[doc = concat!(\"a\", \"b\")]\n\
        #[doc = a::b!()]\nmacro_rules! m { () => {} }\n#[doc = include_str!(\"x\")]\nmod x;\n\
        #[doc = include_str!(\"y\")]\nuse a::b;\n#[allow(unused = c::d!())]\nfn f() {}\n";
    let (expected, read) = counted(text, false);
    assert_eq!(expected, read);
    assert!(expected >= 7, "{expected}");
}

#[test]
fn a_use_leaf_without_a_segment_names_no_path() {
    let (expected, read) = counted(
        "use ::*;\nuse {self};\nuse self as x;\nuse a::{self as y};\n",
        false,
    );
    assert_eq!(expected, read);
    assert_eq!(expected, 1);
}

#[test]
fn the_count_leaves_out_method_calls() {
    let text = "fn f(x: u8) { x.m(); x.a().b::<u8>(); <u8>::c(); println!(\"{}\", x.hidden()); }\n";
    let found = scan(text, &BTreeSet::new(), false).unwrap();
    let tally = found.tally;
    let read = found.references.len() - tally.unseen + found.macro_calls.len() - tally.hidden;
    assert_eq!(tally.expected, read);
    assert_eq!(tally.expected, 1, "only the macro call counts");
}
