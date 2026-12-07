// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{re_resolve, JoinRefusal};
use crate::imports::{Import, Resolved};

fn import(id: &str, source: &str, target: &str, resolved: Resolved) -> Import {
    Import {
        id: id.to_owned(),
        declared: false,
        source_module: source.to_owned(),
        target_module: target.to_owned(),
        source_package: String::new(),
        target_package: String::new(),
        under_type_checking: false,
        symbol: None,
        symbols_known: false,
        inferred_receiver: false,
        call_form: false,
        published: Default::default(),
        relative: false,
        resolved,
        evidence: Vec::new(),
        call_by_name: false,
        unbound_type: false,
        selected_impl: false,
        reexport: false,
    }
}

fn external(id: &str, source: &str, target: &str) -> Import {
    import(id, source, target, Resolved::External(target.to_owned()))
}

#[test]
fn a_target_in_another_part_becomes_a_local_edge() {
    let modules = [vec!["a.x"], vec!["b.y"]];
    let mut imports = [vec![external("I", "a.x", "b.y")], Vec::new()];
    re_resolve(&modules, &mut imports).unwrap();
    assert_eq!(imports[0][0].resolved, Resolved::Local);
}

#[test]
fn a_target_that_no_part_holds_stays_external() {
    let modules = [vec!["a.x"], vec!["b.y"]];
    let mut imports = [vec![external("I", "a.x", "c.z")], Vec::new()];
    re_resolve(&modules, &mut imports).unwrap();
    assert_eq!(imports[0][0].resolved, Resolved::External("c.z".to_owned()));
}

#[test]
fn a_module_held_by_two_parts_is_refused_by_name() {
    let modules = [vec!["a.x", "s.t"], vec!["b.y", "s.t"]];
    let mut imports = [Vec::new(), Vec::new()];
    assert_eq!(
        re_resolve(&modules, &mut imports),
        Err(JoinRefusal::DuplicateModule {
            module: "s.t".to_owned(),
            parts: [0, 1]
        })
    );
}

#[test]
fn an_import_into_its_own_part_is_not_changed() {
    let modules = [vec!["a.x", "a.y"], Vec::new()];
    let mut imports = [vec![external("I", "a.x", "a.y")], Vec::new()];
    re_resolve(&modules, &mut imports).unwrap();
    assert_eq!(imports[0][0].resolved, Resolved::External("a.y".to_owned()));
}

#[test]
fn the_joined_runtime_is_the_worst_of_the_parts() {
    use crate::graph::join::worst_runtime;
    use crate::observed::Runtime::{Mismatch, Satisfied, Unread};
    assert_eq!(worst_runtime(Satisfied, Satisfied), Satisfied);
    assert_eq!(worst_runtime(Satisfied, Unread), Unread);
    assert_eq!(worst_runtime(Unread, Satisfied), Unread);
    assert_eq!(worst_runtime(Unread, Mismatch), Mismatch);
    assert_eq!(worst_runtime(Mismatch, Satisfied), Mismatch);
}
