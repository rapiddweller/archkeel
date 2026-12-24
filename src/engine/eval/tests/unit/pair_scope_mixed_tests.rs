// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Pair-gap scope across compiler profiles.

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::GapData;
use archkeel_facts::door::{Site, Use};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};
use serde_json::json;

use crate::evidence_scope_tests::base_reply;
use crate::rule_kind_tests::rule;
use crate::tree_tests::verdict;

#[test]
fn mixed_profiles_keep_a_pair_in_its_measured_source() {
    let mut root = node("sys");
    root["rules"] = json!([
        rule(
            "PY",
            "forbidden_dependency",
            json!({"source":"pyapp.a", "target":"pyapp.b", "include_type_checking":true})
        ),
        rule(
            "RUST",
            "forbidden_dependency",
            json!({"source":"native.crate_a", "target":"pyapp.b", "include_type_checking":true})
        )
    ]);
    let bytes = root.to_string().into_bytes();
    let tree = tree(&[("", root), ("py", node("py")), ("rs", node("rs"))]).unwrap();
    let parts = [
        (
            Profile::Python,
            "pyapp",
            "py",
            vec![
                ("A", "py/a.py", "pyapp.a", "pyapp"),
                ("B", "py/b.py", "pyapp.b", "pyapp"),
            ],
        ),
        (
            Profile::Rust,
            "native",
            "rs",
            vec![("R", "rs/lib.rs", "native.crate_a", "native")],
        ),
    ];
    let graphs = parts
        .into_iter()
        .map(|(profile, name, dir, specs)| {
            let mut reply = base_reply(profile, dir, &specs);
            if profile == Profile::Rust {
                let mut data = GapData::at("unread expansion", "");
                data.source_module = Some(ModuleName::new("native.crate_a"));
                let (_, gap) = Record::<GapFact>::unknown_gap(
                    "unread expansion",
                    None,
                    "",
                    GapFact::CollectionGap(data),
                );
                reply.facts.coverage.gaps.push(gap.clone());
                reply.facts.coverage.full_scope = false;
                if let Some(Section::Unknowns(rows)) = reply
                    .facts
                    .sections
                    .iter_mut()
                    .find(|s| matches!(s, Section::Unknowns(_)))
                {
                    rows.push(gap);
                }
            }
            let ingested = archkeel_admission::ingest_typed(reply).unwrap();
            let settings = Settings::new(name.into(), profile.as_str().into(), Vec::new())
                .with_roots(vec![dir.into()])
                .with_producer(Producer::Trusted)
                .with_contract_source(".archkeel.json", &bytes);
            crate::tests::derive_graph(&ingested, settings).unwrap()
        })
        .collect();
    let model = Model::of_directories(tree.comparison(), Graph::join(graphs).unwrap(), None)
        .map_err(|error| error.1)
        .unwrap();
    let out = crate::evaluate(&model, None);
    assert_eq!(verdict(&out, "PY").0, "PASS");
    let (word, reason) = verdict(&out, "RUST");
    assert_eq!(word, "UNKNOWN");
    assert!(matches!(
        reason,
        Some(archkeel_model::Reason::NotComplete(
            archkeel_model::Cause::PairGaps(_)
        ))
    ));
}

/// One part of a joined system: its profile, the key and names of its standard library, its
/// namespace and directory, and the one external package that its only module imports.
struct StdPart {
    profile: Profile,
    key: &'static str,
    standard: &'static [&'static str],
    namespace: &'static str,
    dir: &'static str,
    imports: &'static str,
    /// The collector resolved the import to a builtin target, not to an external package.
    builtin: bool,
}

fn std_part(part: &StdPart, canonical: &[u8]) -> Graph {
    let module = format!("{}.a", part.namespace);
    let path = format!("{}/a", part.dir);
    let (other, other_path) = (format!("{}.b", part.namespace), format!("{}/b", part.dir));
    let mut reply = crate::evidence_scope_tests::base_reply(
        part.profile,
        part.dir,
        &[
            ("A", &path, &module, part.namespace),
            ("B", &other_path, &other, part.namespace),
        ],
    );
    reply.facts.validation.standard_library = part.key.to_owned();
    // A Rust reply reads its imports from the compiler's written sites, not from the import section.
    if let Some(written) = &mut reply.facts.written_sites {
        written.configurations[0].sites.push(Site {
            source: module.clone(),
            target_kind: None,
            other_crate: true,
            evidence: "EVD-ext".to_owned(),
            identity: None,
            used: Use::External {
                krate: part.imports.to_owned(),
                identity: format!("CRATE-{}", part.imports),
                macro_path: None,
            },
        });
        let evidence = crate::evidence_scope_tests::evidence_for("EVD-ext", &path);
        reply.facts.evidence.push(evidence);
    } else {
        let id = archkeel_facts::ids::FactId::new("IMP-ext");
        let target = if part.builtin {
            archkeel_facts::envelope::Target::Builtin {
                import_id: id,
                name: part.imports.to_owned(),
            }
        } else {
            archkeel_facts::envelope::Target::External {
                import_id: id,
                package: archkeel_facts::ids::PackageName::new(part.imports),
            }
        };
        crate::evidence_scope_tests::add_import(
            &mut reply,
            "IMP-ext",
            "EVD-ext",
            &path,
            &module,
            part.imports,
            part.imports,
            target,
        );
    }
    let ingested = archkeel_admission::ingest_typed(reply).unwrap();
    let standard = part
        .standard
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let settings = Settings::new(
        part.namespace.into(),
        part.profile.as_str().into(),
        standard,
    )
    .with_roots(vec![part.dir.into()])
    .with_producer(Producer::Trusted)
    .with_contract_source(".archkeel.json", canonical);
    crate::tests::derive_graph(&ingested, settings).unwrap()
}

const RUST_TEMPFILE: StdPart = StdPart {
    profile: Profile::Rust,
    key: "archkeel-rust-imports",
    standard: &["alloc"],
    namespace: "native",
    dir: "rs",
    imports: "tempfile",
    builtin: false,
};

fn python_importing(package: &'static str) -> StdPart {
    StdPart {
        profile: Profile::Python,
        // A versioned key must match the runtime of the reply; the family key holds every minor.
        key: "archkeel-python-analyzer",
        standard: &["os", "tempfile", "typing"],
        namespace: "pyapp",
        dir: "py",
        imports: package,
        builtin: false,
    }
}

/// The word of `complete_external_scope` over `source` in the system of `parts`.
fn complete_scope(source: &str, parts: &[StdPart]) -> String {
    let rule = rule("R", "complete_external_scope", json!({"source": source}));
    judge_parts(rule, node("py"), node("rs"), parts).0
}

/// The word and the holds of rule `R` in the system of `parts` under the nodes `py` and `rs`.
fn judge_parts(
    rule: serde_json::Value,
    py: serde_json::Value,
    rs: serde_json::Value,
    parts: &[StdPart],
) -> (String, Vec<archkeel_model::Reason>) {
    judge_rules(vec![rule], "R", py, rs, parts)
}

/// The word and the holds of rule `id` among `rules` in the system of `parts`.
fn judge_rules(
    rules: Vec<serde_json::Value>,
    id: &str,
    py: serde_json::Value,
    rs: serde_json::Value,
    parts: &[StdPart],
) -> (String, Vec<archkeel_model::Reason>) {
    let mut root = node("sys");
    root["rules"] = json!(rules);
    let bytes = root.to_string().into_bytes();
    let tree = tree(&[("", root), ("py", py), ("rs", rs)]).unwrap();
    let graphs: Vec<Graph> = parts.iter().map(|part| std_part(part, &bytes)).collect();
    let graph = if graphs.len() == 1 {
        graphs.into_iter().next().unwrap()
    } else {
        Graph::join(graphs).unwrap()
    };
    let model = Model::of_directories(tree.comparison(), graph, None)
        .map_err(|error| error.1)
        .unwrap();
    let outcomes = crate::evaluate(&model, None);
    let holds = crate::tree_tests::find(&outcomes, id)
        .map(|outcome| outcome.result().holds().to_vec())
        .unwrap_or_default();
    (verdict(&outcomes, id).0, holds)
}

/// #3055: a Rust crate without a scope rule fails alone, and a Python standard module of the
/// same name in another part of the system does not exempt it.
#[test]
fn a_rust_crate_is_not_standard_because_python_has_a_module_of_its_name() {
    assert_eq!(complete_scope("native", &[RUST_TEMPFILE]), "FAIL");
    let joined = [RUST_TEMPFILE, python_importing("tempfile")];
    assert_eq!(complete_scope("native", &joined), "FAIL");
    // The standard library of the importing part still exempts its own import.
    assert_eq!(complete_scope("pyapp", &joined), "PASS");
}

/// #3055, the reverse direction: a Python package with the name of a Rust standard crate.
#[test]
fn a_python_package_is_not_standard_because_rust_has_a_crate_of_its_name() {
    assert_eq!(
        complete_scope("pyapp", &[python_importing("alloc")]),
        "FAIL"
    );
    let joined = [RUST_TEMPFILE, python_importing("alloc")];
    assert_eq!(complete_scope("pyapp", &joined), "FAIL");
}

fn python_builtin(name: &'static str) -> StdPart {
    StdPart {
        builtin: true,
        ..python_importing(name)
    }
}

/// #3055 counter-example of the lead: the joined builtin targets. A Rust target that names no
/// module of the system is no rule subject, and a Python builtin of that name must not make it one.
#[test]
fn a_rust_target_is_no_builtin_because_python_imports_a_builtin_of_its_name() {
    let rule_of = |source: &str| {
        rule(
            "R",
            "forbidden_dependency",
            json!({"source": source, "target": "os", "include_type_checking": true}),
        )
    };
    let no_subjects =
        archkeel_model::Reason::from(archkeel_model::Cause::NoRuleSubjects("R".into()));
    let alone = judge_parts(rule_of("native"), node("py"), node("rs"), &[RUST_TEMPFILE]);
    assert_eq!(alone.0, "UNKNOWN");
    assert!(alone.1.contains(&no_subjects), "{alone:?}");
    let joined = [RUST_TEMPFILE, python_builtin("os")];
    // Control: the builtin of the Python part is a target of a Python source.
    assert_eq!(
        judge_parts(rule_of("pyapp"), node("py"), node("rs"), &joined).0,
        "FAIL"
    );
    // The Rust source still has no target: the Python builtin must not hide that cause.
    let rust = judge_parts(rule_of("native"), node("py"), node("rs"), &joined);
    assert_eq!(rust.0, "UNKNOWN");
    assert!(rust.1.contains(&no_subjects), "{rust:?}");
}

/// #3055, the type bindings of the contract: a standard type of Python is standard for the
/// Python component, and the same name is a foreign module for the Rust component.
#[test]
fn a_type_binding_is_standard_only_in_the_language_of_its_component() {
    let typed = |name: &str, binding: &str| {
        let mut value = node(name);
        value["types"] = json!([{"name": "Bound", "kind": "opaque", "binding": binding}]);
        value
    };
    let joined = [RUST_TEMPFILE, python_importing("tempfile")];
    let rule = || rule("R", "complete_requires", json!({}));
    let outside = |module: &str| {
        archkeel_model::Reason::from(archkeel_model::Cause::OutsideNamespace(module.into()))
    };
    let python = judge_parts(rule(), typed("py", "typing:Protocol"), node("rs"), &joined);
    assert!(!python.1.contains(&outside("typing")), "{python:?}");
    let rust = judge_parts(rule(), node("py"), typed("rs", "typing:Protocol"), &joined);
    assert_eq!(rust.0, "UNKNOWN", "{rust:?}");
    assert!(rust.1.contains(&outside("typing")), "{rust:?}");
}

const RUST_TOML: StdPart = StdPart {
    imports: "toml",
    ..RUST_TEMPFILE
};

fn scope_rule(dependency: &str, allowed: &[&str]) -> serde_json::Value {
    rule(
        "SCOPE",
        "external_dependency_scope",
        json!({"dependency": dependency, "allowed_sources": allowed}),
    )
}

/// The word of rule `id` with `complete_external_scope` over `native` beside `scope`.
fn with_scope(scope: serde_json::Value, id: &str, parts: &[StdPart]) -> String {
    let complete = rule("R", "complete_external_scope", json!({"source": "native"}));
    judge_rules(vec![complete, scope], id, node("py"), node("rs"), parts).0
}

/// #3055, the third defect: a scope rule for the Python package `toml` neither declares nor
/// governs the Rust crate `toml`.
#[test]
fn a_python_scope_rule_does_not_govern_a_rust_crate_of_its_name() {
    let joined = [RUST_TOML, python_importing("tempfile")];
    assert_eq!(
        with_scope(scope_rule("toml", &["native"]), "R", &joined),
        "PASS"
    );
    assert_eq!(
        with_scope(scope_rule("toml", &["pyapp"]), "R", &joined),
        "FAIL"
    );
    // No Python module imports `toml`: the rule names no import, and the Rust import is no finding.
    assert_eq!(
        with_scope(scope_rule("toml", &["pyapp"]), "SCOPE", &joined),
        "UNKNOWN"
    );
}

/// #3055: sources of two languages name no single ecosystem. A finding still fails the rule;
/// its absence, or a declaration by such a rule, is no PASS.
#[test]
fn a_rule_of_two_languages_keeps_its_finding_and_proves_no_absence() {
    let joined = [RUST_TOML, python_importing("tempfile")];
    let open = |reason: &archkeel_model::Reason| {
        reason
            .to_string()
            .contains("do not name one package ecosystem")
    };
    // `native.a` imports `toml` outside the allowed sources: the finding stays a FAIL.
    let scope = scope_rule("toml", &["pyapp", "native.b"]);
    assert_eq!(with_scope(scope.clone(), "SCOPE", &joined), "FAIL");
    // One Python and one Rust module: no single ecosystem, and no import outside the sources.
    let both = scope_rule("toml", &["pyapp.a", "native.a"]);
    let (word, holds) = judge_rules(vec![both.clone()], "SCOPE", node("py"), node("rs"), &joined);
    assert_eq!(word, "UNKNOWN", "{holds:?}");
    assert!(holds.iter().any(open), "{holds:?}");
    // The import is declared only in the Cargo reading of the rule.
    assert_eq!(with_scope(both, "R", &joined), "UNKNOWN");
}

/// Control 4 of `evidence_scope_tests` under the owner's option A (#3055): a Cargo crate `ext_pkg`
/// is no use of the Python package `ext_pkg`. The rule of the Rust part finds it.
#[test]
fn a_rust_crate_outside_a_python_scope_rule_fails_the_rule_of_the_rust_part() {
    use crate::evidence_scope_tests::{base_rules, evaluate_mixed, PythonOpts, RustOpts};
    let mut rules = base_rules();
    rules.push(rule(
        "NATIVE-EXT",
        "complete_external_scope",
        json!({"source": "native"}),
    ));
    let rust_outside = evaluate_mixed(
        &PythonOpts::default(),
        &RustOpts {
            ext_from_rust: true,
            unresolved_written: true,
            coverage_gap: false,
        },
        rules,
        false,
    );
    assert_eq!(verdict(&rust_outside, "NATIVE-EXT").0, "FAIL");
    assert_eq!(verdict(&rust_outside, "EXT-SCOPE").0, "UNKNOWN");
}

/// #3055 counter-example: Python uses `ext_pkg` inside its scope and Rust uses a Cargo crate
/// `ext_pkg`. The Python rule passes; only a rule of the Rust part governs the crate.
#[test]
fn a_python_rule_passes_beside_a_rust_crate_of_its_name() {
    let rust_ext = StdPart {
        imports: "ext_pkg",
        ..RUST_TEMPFILE
    };
    let joined = [rust_ext, python_importing("ext_pkg")];
    let scope = scope_rule("ext_pkg", &["pyapp.a"]);
    let (word, holds) = judge_rules(
        vec![scope.clone()],
        "SCOPE",
        node("py"),
        node("rs"),
        &joined,
    );
    assert_eq!(word, "PASS", "{holds:?}");
    assert_eq!(with_scope(scope, "R", &joined), "FAIL");
}
