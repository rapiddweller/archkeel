// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3085, owner decision of 24 December 2026, 19:45: a dependency rule whose name the frame proves
//! as a builtin of a language with several written forms of a builtin is never PASS. FAIL stays.
//!
//! Each case joins two TypeScript parts: `lang` holds the allowed source `lang.a`, `other` lies
//! outside the sources. The words are written before the run: no field, `{"standard":
//! "typescript"}`, `"npm"`.

use super::*;

/// One import of a TypeScript part in the form that the collector writes.
fn typescript(
    namespace: &'static str,
    dir: &'static str,
    imports: &'static str,
    form: Form,
) -> StdPart {
    StdPart {
        profile: Profile::TypeScript,
        key: "archkeel-typescript-imports",
        standard: &[],
        namespace,
        dir,
        imports,
        form,
        unread: false,
        ghost: false,
    }
}

/// A case: label, rule name, the import inside, the import outside, the words for no field,
/// the standard value and the package value.
type Case = (
    &'static str,
    &'static str,
    (&'static str, Form),
    (&'static str, Form),
    [&'static str; 3],
);

fn judge_case(
    rule: &str,
    inside: (&'static str, Form),
    outside: (&'static str, Form),
) -> Vec<(String, Vec<String>)> {
    let parts = [
        typescript("lang", "py", inside.0, inside.1),
        typescript("other", "rs", outside.0, outside.1),
    ];
    let values = [
        None,
        Some(json!({"standard": "typescript"})),
        Some(json!("npm")),
    ];
    (values.iter())
        .map(|value| {
            let mut scope = scope_rule(rule, &["lang.a"]);
            if let Some(value) = value {
                scope["ecosystem"] = value.clone();
            }
            let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &parts)
            }));
            judged.map_or_else(
                |_| ("PANIC".to_owned(), Vec::new()),
                |(word, holds)| (word, holds.iter().map(ToString::to_string).collect()),
            )
        })
        .collect()
}

fn cases() -> Vec<Case> {
    use Form::{Builtin, External, Unresolved};
    vec![
        // A: the other written form of the builtin lies outside the sources.
        (
            "A events, node:events out",
            "events",
            ("events", Builtin),
            ("node:events", Builtin),
            ["UNKNOWN", "UNKNOWN", "UNKNOWN"],
        ),
        (
            "A reverse: node:events in, events out",
            "events",
            ("node:events", Builtin),
            ("events", Builtin),
            ["FAIL", "FAIL", "UNKNOWN"],
        ),
        // B: a subpath of the builtin lies outside the sources.
        (
            "B fs, fs/promises out",
            "fs",
            ("fs", Builtin),
            ("fs/promises", Builtin),
            ["UNKNOWN", "UNKNOWN", "UNKNOWN"],
        ),
        (
            "B fs, node:fs/promises out",
            "fs",
            ("fs", Builtin),
            ("node:fs/promises", Builtin),
            ["UNKNOWN", "UNKNOWN", "UNKNOWN"],
        ),
        (
            "B reverse: fs/promises in, fs out",
            "fs",
            ("fs/promises", Builtin),
            ("fs", Builtin),
            ["FAIL", "FAIL", "UNKNOWN"],
        ),
        // C: an npm package of the builtin name in the other part.
        (
            "C npm in, builtin out",
            "events",
            ("events", External),
            ("events", Builtin),
            ["FAIL", "FAIL", "UNKNOWN"],
        ),
        (
            "C builtin in, npm out",
            "events",
            ("events", Builtin),
            ("events", External),
            ["FAIL", "UNKNOWN", "FAIL"],
        ),
        // Controls: a package that is no builtin keeps PASS and FAIL.
        (
            "control foo in, other name out",
            "foo",
            ("foo", External),
            ("zzz_other", External),
            ["PASS", "UNKNOWN", "PASS"],
        ),
        (
            "control foo in, foo out",
            "foo",
            ("foo", External),
            ("foo", External),
            ["FAIL", "UNKNOWN", "FAIL"],
        ),
        // A form without a proof never gives PASS: no proven import names the rule.
        (
            "unproven events in",
            "events",
            ("events", Unresolved),
            ("zzz_other", External),
            ["UNKNOWN", "UNKNOWN", "UNKNOWN"],
        ),
    ]
}

/// The words of the field values in the order of `judge_case`.
const VALUES: [&str; 3] = ["none", "standard", "npm"];

/// The cases whose UNKNOWN comes from #3085: without the change each read PASS. Their holds must
/// name the cause, and no hold of the cause may advise a value of `ecosystem`.
const BY_THE_CHANGE: &[(&str, &str)] = &[
    ("A events, node:events out", "none"),
    ("A events, node:events out", "standard"),
    ("B fs, fs/promises out", "none"),
    ("B fs, fs/promises out", "standard"),
    ("B fs, node:fs/promises out", "none"),
    ("B fs, node:fs/promises out", "standard"),
    ("C npm in, builtin out", "npm"),
    ("C builtin in, npm out", "standard"),
];

fn cause_problems(label: &str, judged: &[(String, Vec<String>)]) -> Vec<String> {
    let mut problems = Vec::new();
    for ((word, holds), value) in judged.iter().zip(VALUES) {
        let forms = holds.iter().any(|hold| hold.contains("more than one form"));
        if BY_THE_CHANGE.contains(&(label, value)) && !(word == "UNKNOWN" && forms) {
            problems.push(format!(
                "{label} {value}: {word} without the #3085 cause: {holds:?}"
            ));
        }
        if forms && holds.iter().any(|hold| hold.contains("set the rule field")) {
            problems.push(format!(
                "{label} {value}: the #3085 hold advises a field value: {holds:?}"
            ));
        }
    }
    problems
}

#[test]
fn a_builtin_with_several_written_forms_never_proves_that_its_other_forms_are_absent() {
    let mut wrong = Vec::new();
    let all = cases();
    assert_eq!(all.len(), 10);
    for (label, rule, inside, outside, expected) in all {
        let judged = judge_case(rule, inside, outside);
        let words: Vec<&str> = judged.iter().map(|(word, _)| word.as_str()).collect();
        println!(
            "FORMS-ROW {label} | none {} | standard {} | npm {}",
            words[0], words[1], words[2]
        );
        if words != expected {
            wrong.push(format!("{label}: {words:?}, expected {expected:?}"));
        }
        wrong.extend(cause_problems(label, &judged));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
