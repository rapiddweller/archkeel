// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! #3085, #3088: a built-in module with several written forms is one module for a rule. The
//! collector states the canonical name and each written name. A use in another form is FAIL. A
//! clean project is PASS. An import that writes such a name and resolves to an npm package can
//! load the built-in module at run time, so it holds a rule on the built-in module.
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
) -> Vec<(String, Vec<String>)> {
    let parts = [
        typescript("lang", "py", inside.0, inside.1),
        typescript("other", "rs", outside.0, outside.1),
    ];
    judge_values(rule, "lang.a", &typescript_values(), &parts)
}

fn words(judged: &[(String, Vec<String>)]) -> Vec<&str> {
    judged.iter().map(|(word, _)| word.as_str()).collect()
}

/// Two written forms of one builtin.
fn form_cases() -> Vec<Case> {
    use Form::Builtin;
    vec![
        // A: the other written form of the builtin lies outside the sources.
        (
            "A events, node:events out",
            "events",
            ("events", Builtin),
            ("node:events", Builtin),
            ["FAIL", "FAIL", "UNKNOWN"],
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
            ["FAIL", "FAIL", "UNKNOWN"],
        ),
        (
            "B fs, node:fs/promises out",
            "fs",
            ("fs", Builtin),
            ("node:fs/promises", Builtin),
            ["FAIL", "FAIL", "UNKNOWN"],
        ),
        (
            "B reverse: fs/promises in, fs out",
            "fs",
            ("fs/promises", Builtin),
            ("fs", Builtin),
            ["FAIL", "FAIL", "UNKNOWN"],
        ),
    ]
}

/// A builtin beside a package, and the controls.
fn package_cases() -> Vec<Case> {
    use Form::{Builtin, External, Unresolved};
    vec![
        // C: an npm package of the builtin name in the other part.
        (
            "C npm in, builtin out",
            "events",
            ("events", External),
            ("events", Builtin),
            ["FAIL", "FAIL", "PASS"],
        ),
        (
            "C builtin in, npm out",
            "events",
            ("events", Builtin),
            ("events", External),
            ["FAIL", "UNKNOWN", "FAIL"],
        ),
        // d3 of the review: the sources use the npm package, a file outside uses the builtin.
        (
            "d3 npm events in, node:events out",
            "events",
            ("events", External),
            ("node:events", Builtin),
            ["FAIL", "FAIL", "PASS"],
        ),
        // An installed npm package with a builtin name, and no builtin import at all.
        (
            "punycode npm in, other out",
            "punycode",
            ("punycode", External),
            ("zzz_other", External),
            ["PASS", "UNKNOWN", "PASS"],
        ),
        (
            "buffer npm in, npm out",
            "buffer",
            ("buffer", External),
            ("buffer", External),
            ["FAIL", "UNKNOWN", "FAIL"],
        ),
        // A clean project: the name is used only inside the sources.
        (
            "clean node:events in, other out",
            "events",
            ("node:events", Builtin),
            ("zzz_other", External),
            ["PASS", "PASS", "UNKNOWN"],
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

#[test]
fn a_rule_reads_each_written_form_of_a_builtin() {
    let mut wrong = Vec::new();
    let all = form_cases().into_iter().chain(package_cases());
    for (label, rule, inside, outside, expected) in all {
        let judged = judge_case(rule, inside, outside);
        let found = words(&judged);
        if found != expected {
            wrong.push(format!("{label}: {found:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The cause of an open use names what the evidence does not show.
#[test]
fn an_npm_package_with_the_name_of_a_builtin_holds_a_rule_on_the_builtin() {
    let judged = judge_case(
        "events",
        ("events", Form::Builtin),
        ("events", Form::External),
    );
    let (word, holds) = &judged[1];
    assert_eq!(word, "UNKNOWN");
    let cause = "writes the name of a built-in module";
    assert!(holds.iter().any(|hold| hold.contains(cause)), "{holds:?}");
}

/// `forbidden_dependency` names a builtin in each form; the evidence holds one canonical name.
#[test]
fn a_ban_on_one_written_form_reads_the_other_forms() {
    use super::observable_tests::{ban, judge_reply};
    use Form::{Builtin, External};
    let mut wrong = Vec::new();
    for (written, form, target, expected) in [
        ("events", Builtin, "node:events", "FAIL"),
        ("node:events", Builtin, "events", "FAIL"),
        ("node:fs", Builtin, "node:fs", "FAIL"),
        ("fs/promises", Builtin, "fs", "FAIL"),
        ("node:fs/promises", Builtin, "node:fs", "FAIL"),
        ("fs/promises", Builtin, "node:fs/promises", "FAIL"),
        // `fs.promises` is in reach.
        ("fs", Builtin, "fs/promises", "UNKNOWN"),
        ("node:fs", Builtin, "fs/promises", "UNKNOWN"),
        // The npm package `events` can be the built-in module at run time.
        ("events", External, "node:events", "UNKNOWN"),
        ("events", External, "events", "FAIL"),
        // `node:test` has no other form, so npm `test` is another module.
        ("node:test", Builtin, "node:test", "FAIL"),
        ("node:test", Builtin, "test", "PASS"),
        ("test", External, "node:test", "PASS"),
        // Controls: another module.
        ("node:events", Builtin, "fs", "PASS"),
        ("fs/promises", Builtin, "fsevents", "PASS"),
        ("node:fs", Builtin, "node:fsevents", "PASS"),
    ] {
        for kind in ["import_namespace", "module"] {
            // A `module` target that no import names has no subject, so it is never PASS.
            let expected = match (kind, expected) {
                ("module", "PASS") => "UNKNOWN",
                _ => expected,
            };
            let part = typescript("lang", "py", written, form);
            let judged = judge_reply(ban("lang", target, kind), std_reply(&part), &part);
            if judged.0 != expected {
                wrong.push(format!(
                    "{written} / {target} ({kind}): {judged:?}, {expected}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Scope of the reading (lead condition 4 of #3070): a rule that cannot read a TypeScript
/// library stays PASS, although a TypeScript part imports the builtin `events` outside its sources.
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

/// The part whose evidence lost the written names, as a reply that went through JSON does.
fn without_names(part: &StdPart) -> archkeel_facts::envelope::Reply {
    let mut reply = std_reply(part);
    crate::evidence_scope_tests::state_all_names(&mut reply, None);
    reply
}

/// Q20, Q21: lost names never make a verdict stronger. A PASS without them is a PASS with them.
#[test]
fn lost_builtin_names_never_make_a_verdict_stronger() {
    let (mut wrong, mut weaker) = (Vec::new(), 0);
    for (label, rule, inside, outside, _) in form_cases().into_iter().chain(package_cases()) {
        let stated = judge_case(rule, inside, outside);
        let parts = [
            typescript("lang", "py", inside.0, inside.1),
            typescript("other", "rs", outside.0, outside.1),
        ];
        for (value, (with, _)) in typescript_values().into_iter().zip(stated) {
            let mut scope = scope_rule(rule, &["lang.a"]);
            if let Some(value) = &value {
                scope["ecosystem"] = value.clone();
            }
            let replies = parts.iter().map(|part| (without_names(part), part));
            let lost = observable_tests::judge_replies(json!([scope]), "SCOPE", replies.collect());
            if lost.0 == "PASS" && with != "PASS" {
                wrong.push(format!("{label} {value:?}: {with} -> {lost:?}"));
            }
            weaker += usize::from(lost.0 == "UNKNOWN" && with != "UNKNOWN");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // The clean rows without a value and with the standard value lose their PASS.
    assert!(weaker >= 2, "{weaker}");
}

/// Name each target as an older producer does: the written form, not the canonical name.
fn name_targets(reply: &mut archkeel_facts::envelope::Reply, written: &str) {
    for target in &mut reply.facts.imports {
        if let archkeel_facts::envelope::Target::Builtin { name, .. } = target {
            *name = written.to_owned();
        }
    }
    for section in &mut reply.facts.sections {
        if let archkeel_facts::Section::Imports(records) = section {
            for record in records {
                record.import_mut().target_module = ModuleName::new(written);
            }
        }
    }
}

/// The rule names `events`; the import outside writes `node:events` and states no names.
#[test]
fn a_builtin_outside_without_its_names_is_never_a_pass() {
    use Form::{Builtin, External};
    let inside = typescript("lang", "py", "events", Builtin);
    let cause = "does not state the written names";
    for (written, form) in [("node:events", Builtin), ("alias", External)] {
        let outside = typescript("other", "rs", written, form);
        let mut reply = without_names(&outside);
        name_targets(&mut reply, written);
        let scope = json!([scope_rule("events", &["lang.a"])]);
        let replies = vec![(std_reply(&inside), &inside), (reply.clone(), &outside)];
        let (word, holds) = observable_tests::judge_replies(scope, "SCOPE", replies);
        assert_eq!(word, "UNKNOWN", "{written}: {holds:?}");
        assert!(holds.iter().any(|hold| hold.contains(cause)), "{holds:?}");
        let ban = observable_tests::ban("other", "events", "import_namespace");
        let replies = vec![(std_reply(&inside), &inside), (reply, &outside)];
        let (word, holds) = observable_tests::judge_replies(json!([ban]), "BAN", replies);
        assert_eq!(word, "UNKNOWN", "{written}: {holds:?}");
        assert!(holds.iter().any(|hold| hold.contains(cause)), "{holds:?}");
    }
}

/// Counter-example (c) of the lead, 24 December 2026: sources of Rust and TypeScript, and only the
/// TypeScript builtin `events` is imported inside them. The rule names one library. The evidence
/// names each written form, so no other form can hide (#3088): PASS, not the UNKNOWN of the #3085
/// hold. Each other row changes one fact and loses the PASS.
#[test]
fn sources_of_two_languages_pass_only_for_the_one_builtin_use() {
    use Form::{Builtin, External, Unresolved};
    let rust = |imports, form| StdPart {
        imports,
        form,
        ..RUST_TEMPFILE
    };
    let inside = typescript("lang", "py", "events", Builtin);
    let unread = StdPart {
        unread: true,
        ..typescript("lang", "py", "events", Builtin)
    };
    let both: &[&str] = &["native.a", "lang.a"];
    let mut wrong = Vec::new();
    for (label, sources, native, lang, expected) in [
        ("one use", both, rust("tempfile", External), inside, "PASS"),
        (
            "the prefix form is the one use",
            both,
            rust("tempfile", External),
            typescript("lang", "py", "node:events", Builtin),
            "PASS",
        ),
        (
            "a crate of the name too",
            both,
            rust("events", External),
            typescript("lang", "py", "events", Builtin),
            "UNKNOWN",
        ),
        (
            "an unresolved Rust use of the name",
            both,
            rust("events", Unresolved),
            typescript("lang", "py", "events", Builtin),
            "UNKNOWN",
        ),
        (
            "an unread source",
            both,
            rust("tempfile", External),
            unread,
            "UNKNOWN",
        ),
        (
            "the use is outside, and the rule does not say which ecosystem it means",
            &["native.a"],
            rust("tempfile", External),
            typescript("lang", "py", "node:events", Builtin),
            "UNKNOWN",
        ),
    ] {
        let parts = [native, lang];
        let scope = vec![scope_rule("events", sources)];
        let (word, holds) = judge_rules(scope, "SCOPE", node("py"), node("rs"), &parts);
        if word != expected {
            wrong.push(format!("{label}: {word}, expected {expected}: {holds:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let mut scope = scope_rule("events", &["native.a"]);
    scope["ecosystem"] = json!({"standard": "typescript"});
    let parts = [
        rust("tempfile", External),
        typescript("lang", "py", "node:events", Builtin),
    ];
    let (word, holds) = judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &parts);
    assert_eq!(word, "FAIL", "{holds:?}");
}

/// Review row `x5` (probe 11): sources of Python and TypeScript, and only npm uses `foo`, inside
/// them. The rule names the npm package and declares the import: PASS for both rules.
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
