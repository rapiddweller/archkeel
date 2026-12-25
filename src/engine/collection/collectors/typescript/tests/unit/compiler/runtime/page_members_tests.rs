// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The closed table of browser members (#2264): a member outside it is held by its name.

use super::project_runtime;

/// The names of the held browser members, in source order.
fn members(code: &str) -> Vec<String> {
    let facts = project_runtime(&format!("export {{}};\n{code}"));
    let effects = facts["effects"].as_array().unwrap();
    effects
        .iter()
        .filter_map(|effect| Some(effect["kind"]["page_member"].as_str()?.to_owned()))
        .collect()
}

#[test]
fn a_member_that_can_add_code_is_held_by_its_name() {
    for (code, name) in [
        (
            "export const f = (e: Element, t: string) => e.insertAdjacentHTML('beforeend', t);",
            "insertAdjacentHTML",
        ),
        (
            "export const f = (d: Document) => d.createElement('script');",
            "createElement",
        ),
        (
            "export const f = (d: Document, n: string) => d.createElement(n);",
            "createElement",
        ),
        (
            "export const f = (e: Element, u: string) => e.setAttribute('src', u);",
            "setAttribute",
        ),
        (
            "export const f = (r: Range, t: string) => r.createContextualFragment(t);",
            "createContextualFragment",
        ),
    ] {
        assert_eq!(members(code), [name], "{code}");
    }
}

#[test]
fn an_unproven_owner_is_held_only_for_the_name_of_a_held_member() {
    assert_eq!(
        members("export const f = (x: any) => x.write('a');"),
        ["write"]
    );
    assert!(members("export const f = (x: any) => x.render('a');").is_empty());
}

#[test]
fn a_harmless_use_is_free() {
    for code in [
        "export const f = (d: Document) => d.createElement('div');",
        "export const f = (e: Element, t: string) => { e.textContent = t; };",
        "export const f = (e: Element) => e.setAttribute('class', 'a');",
        "export const f = (e: Element, c: Element) => e.appendChild(c);",
        "class Log { write(t: string) { return t; } } export const f = (l: Log) => l.write('a');",
    ] {
        assert!(members(code).is_empty(), "{code}");
    }
}
