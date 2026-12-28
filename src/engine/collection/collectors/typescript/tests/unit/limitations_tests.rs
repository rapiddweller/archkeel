// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

// Consumer: Report. A producer keeps each thing that it could not state, with its own place (AD-4421).

use archkeel_facts::limitation::{Cause, TypescriptCause};
use archkeel_facts::protocol::Version;
use archkeel_source::test_tree::Tree;

use crate::collect::tests::{provenance, request};

fn limitations(
    files: &[(&str, &str)],
    mode: crate::Mode,
) -> Vec<archkeel_facts::limitation::Limitation> {
    let mut all = vec![("tsconfig.json", r#"{"compilerOptions":{"strict":true}}"#)];
    all.extend_from_slice(files);
    let tree = Tree::new(&all);
    crate::typed_reply(
        &request(&tree, false),
        provenance(),
        Version::V18,
        mode,
        archkeel_source::ReadScope::Whole,
    )
    .unwrap()
    .facts
    .limitations
    .unwrap()
}

#[test]
fn two_gaps_of_one_cause_stay_two_records_with_their_own_places() {
    let found = limitations(
        &[(
            "src/a.ts",
            "export function one(x) { return x }\nexport function two(y) { return y }\n",
        )],
        crate::Mode::Exports,
    );
    let unwritten: Vec<_> = found
        .iter()
        .filter(|l| l.cause == Cause::Typescript(TypescriptCause::ParameterTypeNotWritten))
        .collect();
    assert_eq!(unwritten.len(), 2);
    assert_eq!(unwritten[0].file.as_deref(), Some("src/a.ts"));
    assert_eq!(unwritten[0].line, Some(1));
    assert_eq!(unwritten[1].line, Some(2));
    assert!(
        unwritten
            .iter()
            .all(|l| l.producer_version == tsrs_core::version())
    );
}

#[test]
fn each_diagnostic_is_kept_with_its_code_and_place() {
    let found = limitations(
        &[(
            "src/b.ts",
            "export const a: number = 'x'\nexport const b: string = 1\n",
        )],
        crate::Mode::Verification,
    );
    let diagnostics: Vec<_> = found
        .iter()
        .filter(|l| l.cause == Cause::Typescript(TypescriptCause::Diagnostic))
        .collect();
    assert_eq!(diagnostics.len(), 2);
    assert!(
        diagnostics
            .iter()
            .all(|l| l.code.as_deref() == Some("TS2322"))
    );
    assert_eq!(
        diagnostics.iter().map(|l| l.line).collect::<Vec<_>>(),
        [Some(1), Some(2)]
    );
}

#[test]
fn a_clean_project_states_no_limitation() {
    assert!(
        limitations(
            &[("src/c.ts", "export const a: number = 1\n")],
            crate::Mode::Verification
        )
        .is_empty()
    );
}

#[test]
fn a_diagnostic_outside_the_selected_files_keeps_its_place() {
    let found = limitations(
        &[
            (
                "src/d.ts",
                "import { x } from '../other/dep'\nexport const y: number = x\n",
            ),
            ("other/dep.ts", "export const x: string = 1\n"),
        ],
        crate::Mode::Verification,
    );
    assert!(
        found
            .iter()
            .any(|l| l.file.as_deref() == Some("other/dep.ts") && l.line == Some(1))
    );
}

#[test]
fn a_configuration_diagnostic_is_a_limitation_and_never_a_recorded_absence() {
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"someUnknownOption":true}}"#,
        ),
        ("src/e.ts", "export const a: number = 1\n"),
    ]);
    let found = crate::typed_reply(
        &request(&tree, false),
        provenance(),
        Version::V18,
        crate::Mode::Discovery,
        archkeel_source::ReadScope::Whole,
    )
    .unwrap()
    .facts;
    let kept = found.limitations.unwrap_or_default();
    assert!(
        kept.iter().any(|l| l.reason.contains("TS5023")),
        "the configuration diagnostic is lost: {kept:?}"
    );
    assert!(kept.iter().all(|l| l.file.as_deref() != Some("src/e.ts")));
}

#[test]
fn a_tolerated_option_error_is_stated_once() {
    let found = limitations(
        &[("src/f.ts", "export const a: number = 1\n")],
        crate::Mode::Verification,
    );
    assert!(found.is_empty());
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"types":["missing"]}}"#,
        ),
        ("src/f.ts", "export const a: number = 1\n"),
    ]);
    let kept = crate::typed_reply(
        &request(&tree, false),
        provenance(),
        Version::V18,
        crate::Mode::Discovery,
        archkeel_source::ReadScope::Whole,
    )
    .unwrap()
    .facts
    .limitations
    .unwrap();
    assert_eq!(
        kept.iter().filter(|l| l.reason.contains("TS2688")).count(),
        1,
        "{kept:?}"
    );
}

#[test]
fn one_message_at_two_places_stays_two_limitations() {
    let found = limitations(
        &[(
            "src/g.ts",
            "export const a: number = 'x'\nexport const b: number = 'x'\n",
        )],
        crate::Mode::Verification,
    );
    let at: Vec<_> = found.iter().map(|l| (l.reason.clone(), l.line)).collect();
    assert_eq!(at.len(), 2, "{at:?}");
    assert_eq!(at[0].0, at[1].0);
}
