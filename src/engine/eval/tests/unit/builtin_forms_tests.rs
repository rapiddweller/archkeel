// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3085, owner decisions of 24 December 2026, 19:45 and 20:00: a dependency rule that names a
//! builtin of a language with several written forms of a builtin is never PASS. FAIL stays. The
//! name is a builtin when the compiler's list of the part names it (`builtin_modules`).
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
        listed: Listed::Compiler,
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

/// The word and the holds of rule `SCOPE` over `allowed` with each value of `values`.
fn judge_values(
    rule: &str,
    allowed: &str,
    values: &[Option<serde_json::Value>],
    parts: &[StdPart],
) -> Vec<(String, Vec<String>)> {
    (values.iter())
        .map(|value| {
            let mut scope = scope_rule(rule, &[allowed]);
            if let Some(value) = value {
                scope["ecosystem"] = value.clone();
            }
            let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), parts)
            }));
            judged.map_or_else(
                |_| ("PANIC".to_owned(), Vec::new()),
                |(word, holds)| (word, holds.iter().map(ToString::to_string).collect()),
            )
        })
        .collect()
}

fn typescript_values() -> [Option<serde_json::Value>; 3] {
    [
        None,
        Some(json!({"standard": "typescript"})),
        Some(json!("npm")),
    ]
}

fn judge_case(
    rule: &str,
    inside: (&'static str, Form),
    outside: (&'static str, Form),
    listed: Listed,
) -> Vec<(String, Vec<String>)> {
    let parts = [
        StdPart {
            listed,
            ..typescript("lang", "py", inside.0, inside.1)
        },
        StdPart {
            listed,
            ..typescript("other", "rs", outside.0, outside.1)
        },
    ];
    judge_values(rule, "lang.a", &typescript_values(), &parts)
}

fn words(judged: &[(String, Vec<String>)]) -> Vec<&str> {
    judged.iter().map(|(word, _)| word.as_str()).collect()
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
        // d3 of the review: no import proves the name as a builtin, the compiler's list does.
        (
            "d3 npm events in, node:events out",
            "events",
            ("events", External),
            ("node:events", Builtin),
            ["UNKNOWN", "UNKNOWN", "UNKNOWN"],
        ),
        // An installed npm package with a builtin name, and no builtin import at all.
        (
            "punycode npm in, other out",
            "punycode",
            ("punycode", External),
            ("zzz_other", External),
            ["UNKNOWN", "UNKNOWN", "UNKNOWN"],
        ),
        (
            "buffer npm in, npm out",
            "buffer",
            ("buffer", External),
            ("buffer", External),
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

/// The words of the field values in the order of `typescript_values`.
const VALUES: [&str; 3] = ["none", "standard", "npm"];

/// The cases whose UNKNOWN comes from #3085: without the list each reads PASS. Their holds must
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
    ("d3 npm events in, node:events out", "none"),
    ("d3 npm events in, node:events out", "npm"),
    ("punycode npm in, other out", "none"),
    ("punycode npm in, other out", "npm"),
];

/// True when one of the holds is the #3085 cause.
fn forms_cause(holds: &[String]) -> bool {
    holds.iter().any(|hold| hold.contains("more than one form"))
}

fn cause_problems(label: &str, judged: &[(String, Vec<String>)]) -> Vec<String> {
    let mut problems = Vec::new();
    for ((word, holds), value) in judged.iter().zip(VALUES) {
        let forms = forms_cause(holds);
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
    assert_eq!(all.len(), 13);
    for (label, rule, inside, outside, expected) in all {
        let judged = judge_case(rule, inside, outside, Listed::Compiler);
        let found = words(&judged);
        println!(
            "FORMS-ROW {label} | none {} | standard {} | npm {}",
            found[0], found[1], found[2]
        );
        if found != expected {
            wrong.push(format!("{label}: {found:?}, expected {expected:?}"));
        }
        wrong.extend(cause_problems(label, &judged));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The direction (owner condition of 20:00): the list only turns a PASS into UNKNOWN. Against
/// the reading without a listed name, no word becomes PASS and each FAIL stays FAIL.
#[test]
fn the_builtin_list_never_makes_a_verdict_stronger() {
    let (mut wrong, mut weakened, mut fails) = (Vec::new(), 0, 0);
    for (label, rule, inside, outside, _) in cases() {
        let listed = judge_case(rule, inside, outside, Listed::Compiler);
        let unlisted = judge_case(rule, inside, outside, Listed::Unrelated);
        for ((with, without), value) in words(&listed).iter().zip(words(&unlisted)).zip(VALUES) {
            println!("DIRECTION-ROW {label} {value} | unlisted {without} | listed {with}");
            fails += usize::from(without == "FAIL");
            match (without, *with) {
                (before, after) if before == after => {}
                ("PASS", "UNKNOWN") => weakened += 1,
                (before, after) => wrong.push(format!("{label} {value}: {before} -> {after}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(
        weakened >= 8 && fails >= 8,
        "weakened {weakened}, FAIL {fails}"
    );
}

/// Q20: a TypeScript reply without the compiler's list cannot show that a name is no builtin.
#[test]
fn a_missing_builtin_list_never_proves_that_a_name_is_no_builtin() {
    let inside = ("foo", Form::External);
    let outside = ("zzz_other", Form::External);
    let listed = judge_case("foo", inside, outside, Listed::Compiler);
    assert_eq!(words(&listed), ["PASS", "UNKNOWN", "PASS"]);
    let missing = judge_case("foo", inside, outside, Listed::Missing);
    assert_eq!(words(&missing), ["UNKNOWN", "UNKNOWN", "UNKNOWN"]);
    assert!(
        forms_cause(&missing[0].1) && forms_cause(&missing[2].1),
        "{missing:?}"
    );
}

/// Scope of the hold (lead condition 4): a rule that cannot read a TypeScript library gets no
/// hold, although a TypeScript part imports the builtin `events` outside its sources.
#[test]
fn the_hold_applies_only_where_the_rule_reads_the_language() {
    let typescript_out = typescript("other", "rs", "events", Form::Builtin);
    // Python sources import the PyPI package `events`.
    let python = [python_importing("events"), typescript_out];
    let pypi = judge_values("events", "pyapp.a", &[Some(json!("pypi"))], &python);
    println!("SCOPE-ROW python sources, pypi | {}", pypi[0].0);
    assert_eq!(words(&pypi), ["PASS"], "{pypi:?}");
    // Rust sources use the crate `events`; the TypeScript part lies under `py`.
    let rust_in = StdPart {
        imports: "events",
        ..RUST_TEMPFILE
    };
    let rust = [rust_in, typescript("other", "py", "events", Form::Builtin)];
    let values = [Some(json!("cargo")), Some(json!("npm"))];
    let judged = judge_values("events", "native.a", &values, &rust);
    println!(
        "SCOPE-ROW rust sources | cargo {} | npm {}",
        judged[0].0, judged[1].0
    );
    assert_eq!(judged[0].0, "PASS", "{judged:?}");
    // Control: the same system read as npm is no PASS.
    assert_ne!(judged[1].0, "PASS", "{judged:?}");
}

/// Admission (owner condition of 20:00): only a language with several written forms of a builtin
/// can state the list.
#[test]
fn admission_refuses_a_builtin_list_for_a_language_with_one_form() {
    let mut python = std_reply(&python_importing("toml"));
    python.facts.builtin_modules = vec!["events".to_owned()];
    let refused = archkeel_admission::ingest_typed(python).map(|_| ());
    assert_eq!(
        refused,
        Err("builtin modules for a language with one written form of a builtin".to_owned())
    );
    let typescript = std_reply(&typescript("lang", "py", "foo", Form::External));
    assert!(!typescript.facts.builtin_modules.is_empty());
    assert!(archkeel_admission::ingest_typed(typescript).is_ok());
}

/// Owner check of 24 December 2026, 20:55 (`scope_out` of probe 9): the sources use no library
/// `serdex`, and only an npm package of the name lies outside them. The rule stays UNKNOWN, and
/// its hold tells the user that the field `ecosystem` makes the rule exact.
#[test]
fn a_name_that_only_another_ecosystem_uses_names_the_field() {
    let python = [
        python_importing("zzz_other"),
        typescript("other", "rs", "serdex", Form::External),
    ];
    let rust_in = StdPart {
        imports: "zzz_other",
        ..RUST_TEMPFILE
    };
    let rust = [rust_in, typescript("other", "py", "serdex", Form::External)];
    for (side, allowed, parts) in [("python", "pyapp.a", &python), ("rust", "native.a", &rust)] {
        let judged = judge_values("serdex", allowed, &[None], parts);
        let (word, holds) = &judged[0];
        println!("SCOPE-OUT-ROW {side} | {word}");
        assert_eq!(word, "UNKNOWN", "{side}: {holds:?}");
        assert!(
            holds
                .iter()
                .any(|hold| hold.contains("without an ecosystem")
                    && hold.contains("set the rule field `ecosystem`")),
            "{side}: {holds:?}"
        );
    }
}

/// Owner decision of 24 December 2026, 21:10: a rule without any allowed source stays FAIL when any
/// language uses the name, with or without a use in a second ecosystem. The contract refuses an
/// empty `allowed_sources`, so the rule names a source that holds no module: it has no source
/// ecosystem and reads every one.
#[test]
fn a_rule_without_an_allowed_source_fails_for_a_use_in_any_language() {
    let typescript_only = [
        typescript("lang", "py", "zzz_other", Form::External),
        typescript("other", "rs", "serdex", Form::External),
    ];
    let python_and_typescript = [
        python_importing("serdex"),
        typescript("other", "rs", "serdex", Form::External),
    ];
    for (label, parts) in [
        ("npm only", &typescript_only[..]),
        ("pypi and npm", &python_and_typescript[..]),
    ] {
        let (word, holds) = judge_rules(
            vec![scope_rule("serdex", &["zzz_none"])],
            "SCOPE",
            node("py"),
            node("rs"),
            parts,
        );
        println!("NO-SOURCE-ROW {label} | {word}");
        assert_eq!(word, "FAIL", "{label}: {holds:?}");
    }
}

/// Counter-example (c) of the lead, 24 December 2026: sources of Rust and TypeScript, and only the
/// TypeScript builtin `events` is imported inside them. The rule names one library, but one written
/// form cannot prove that the other forms are absent: UNKNOWN through the #3085 hold, never PASS.
#[test]
fn sources_of_two_languages_keep_the_hold_of_a_builtin_with_several_forms() {
    let parts = [
        RUST_TEMPFILE,
        typescript("lang", "py", "events", Form::Builtin),
    ];
    let (word, holds) = judge_rules(
        vec![scope_rule("events", &["native.a", "lang.a"])],
        "SCOPE",
        node("py"),
        node("rs"),
        &parts,
    );
    let holds: Vec<String> = holds.iter().map(ToString::to_string).collect();
    assert_eq!(word, "UNKNOWN", "{holds:?}");
    assert!(forms_cause(&holds), "{holds:?}");
}

/// Review row `x5` (probe 11): sources of Python and TypeScript, and only npm uses `foo`, inside
/// them. The rule names the npm package and declares the import: PASS for both rules, as on main.
#[test]
fn sources_of_two_languages_declare_the_one_use_of_the_name() {
    let parts = [
        python_importing("os"),
        typescript("lang", "rs", "foo", Form::External),
    ];
    let scope = scope_rule("foo", &["pyapp.a", "lang.a"]);
    let complete = rule("R", "complete_external_scope", json!({"source": "lang"}));
    for id in ["SCOPE", "R"] {
        let rules = vec![complete.clone(), scope.clone()];
        let (word, holds) = judge_rules(rules, id, node("py"), node("rs"), &parts);
        assert_eq!(word, "PASS", "{id}: {holds:?}");
    }
}
