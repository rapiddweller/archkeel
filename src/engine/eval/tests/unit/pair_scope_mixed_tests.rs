// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Pair-gap scope across compiler profiles.

use archkeel_contract::testing::{node, tree};
use archkeel_facts::data::GapData;
use archkeel_facts::door::{Site, Use};
use archkeel_facts::envelope::Profile;
use archkeel_facts::ids::ModuleName;
use archkeel_facts::language::Ecosystem;
use archkeel_facts::sections::{GapFact, Section};
use archkeel_facts::Record;
use archkeel_model::{Graph, Model, Producer, Settings};

use crate::standard_libraries::StandardLibraries;
use crate::Violation;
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
    /// How the collector resolved the import.
    form: Form,
    /// The collector did not read the files of this part: a whole-scope coverage gap.
    unread: bool,
    /// A use of the name comes from a module that the part does not list: the Python import, or a
    /// second Rust written site beside the one of the listed module.
    ghost: bool,
    /// The builtin list that the reply states (#3085).
    listed: Listed,
}

/// The builtin list of a reply of a language with several written forms of a builtin.
#[derive(Clone, Copy)]
enum Listed {
    /// The list of `base_reply`, as the TypeScript collector states it.
    Compiler,
    /// No list: a reply that did not come from the linked compiler.
    Missing,
    /// A list without the name of any rule of the tests: the reading before #3085.
    Unrelated,
}

#[derive(Clone, Copy)]
enum Form {
    External,
    Builtin,
    /// The collector did not resolve the import: the name can exist in that part.
    Unresolved,
}

fn std_reply(part: &StdPart) -> archkeel_facts::envelope::Reply {
    let module = format!("{}.a", part.namespace);
    let path = format!("{}/a", part.dir);
    let (other, other_path) = (format!("{}.b", part.namespace), format!("{}/b", part.dir));
    let source = if part.ghost {
        format!("{}.ghost", part.namespace)
    } else {
        module.clone()
    };
    let mut reply = crate::evidence_scope_tests::base_reply(
        part.profile,
        part.dir,
        &[
            ("A", &path, &module, part.namespace),
            ("B", &other_path, &other, part.namespace),
        ],
    );
    reply.facts.validation.standard_library = part.key.to_owned();
    match part.listed {
        Listed::Compiler => {}
        Listed::Missing => reply.facts.builtin_modules.clear(),
        Listed::Unrelated => reply.facts.builtin_modules = vec!["zzz_unrelated".to_owned()],
    }
    // A Rust reply reads its imports from the compiler's written sites, not from the import section.
    if let Some(written) = &mut reply.facts.written_sites {
        let sources = if part.ghost {
            vec![module.clone(), source]
        } else {
            vec![module.clone()]
        };
        for source in sources {
            written.configurations[0].sites.push(Site {
                source,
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
        }
        let evidence = crate::evidence_scope_tests::evidence_for("EVD-ext", &path);
        reply.facts.evidence.push(evidence);
    } else {
        let id = archkeel_facts::ids::FactId::new("IMP-ext");
        let target = match part.form {
            Form::Builtin => archkeel_facts::envelope::Target::Builtin {
                import_id: id,
                name: part.imports.to_owned(),
            },
            Form::External => archkeel_facts::envelope::Target::External {
                import_id: id,
                package: archkeel_facts::ids::PackageName::new(part.imports),
            },
            Form::Unresolved => archkeel_facts::envelope::Target::Unresolved {
                import_id: id,
                specifier: part.imports.to_owned(),
                reason: "not found".to_owned(),
            },
        };
        crate::evidence_scope_tests::add_import(
            &mut reply,
            "IMP-ext",
            "EVD-ext",
            &path,
            &source,
            part.imports,
            part.imports,
            target,
        );
    }
    if part.unread {
        crate::evidence_scope_tests::add_whole_scope_gap(&mut reply, "EVD-gap", &path, &module);
    }
    reply
}

fn std_part(part: &StdPart, canonical: &[u8]) -> Graph {
    std_graph(std_reply(part), part, canonical)
}

fn std_graph(
    reply: archkeel_facts::envelope::Reply,
    part: &StdPart,
    canonical: &[u8],
) -> Graph {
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
    form: Form::External,
    unread: false,
    ghost: false,
    listed: Listed::Compiler,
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
        form: Form::External,
        unread: false,
        ghost: false,
        listed: Listed::Compiler,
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
        form: Form::Builtin,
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

/// #3055, lead decision of 24 December 2026 after probe 9: sources of two languages, and only
/// Cargo uses the name. The PyPI reading has no use, so the rule names the crate.
#[test]
fn a_rule_of_two_languages_reads_the_one_ecosystem_that_uses_its_name() {
    let joined = [RUST_TOML, python_importing("tempfile")];
    // (b) `native.a` imports `toml` outside the allowed sources: FAIL.
    let scope = scope_rule("toml", &["pyapp", "native.b"]);
    assert_eq!(with_scope(scope.clone(), "SCOPE", &joined), "FAIL");
    // (a) One Python and one Rust module, the one use inside: PASS.
    let both = scope_rule("toml", &["pyapp.a", "native.a"]);
    let (word, holds) = judge_rules(vec![both.clone()], "SCOPE", node("py"), node("rs"), &joined);
    assert_eq!(word, "PASS", "{holds:?}");
    // (e) The rule declares the Cargo import for `complete_external_scope`: PASS.
    assert_eq!(with_scope(both.clone(), "R", &joined), "PASS");
    // (d) An unresolved Python import of `toml`: a second ecosystem can use the name, no PASS.
    let unresolved = StdPart {
        form: Form::Unresolved,
        ..python_importing("toml")
    };
    let open = [RUST_TOML, unresolved];
    let (word, holds) = judge_rules(vec![both.clone()], "SCOPE", node("py"), node("rs"), &open);
    assert_eq!(word, "UNKNOWN", "{holds:?}");
    assert!(
        holds.iter().any(|reason| unnamed(reason, "toml")),
        "{holds:?}"
    );
    assert_ne!(with_scope(both, "R", &open), "PASS");
}

/// #3055 condition (b) of the owner: the rule names no ecosystem, and the project uses `ext_pkg`
/// in two. Python uses it inside the rule's sources, Rust as a Cargo crate outside them. The Cargo
/// reading has a violation, and the PyPI reading does not declare the Rust crate: both rules FAIL,
/// and the reason stays beside the finding.
#[test]
fn a_rule_without_an_ecosystem_is_open_when_two_ecosystems_use_its_name() {
    let rust_ext = StdPart {
        imports: "ext_pkg",
        ..RUST_TEMPFILE
    };
    let joined = [rust_ext, python_importing("ext_pkg")];
    let open = |reason: &archkeel_model::Reason| unnamed(reason, "ext_pkg");
    let scope = scope_rule("ext_pkg", &["pyapp.a"]);
    let (word, holds) = judge_rules(
        vec![scope.clone()],
        "SCOPE",
        node("py"),
        node("rs"),
        &joined,
    );
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(holds.iter().any(open), "{holds:?}");
    let complete = rule("R", "complete_external_scope", json!({"source": "native"}));
    let (word, holds) = judge_rules(vec![complete, scope], "R", node("py"), node("rs"), &joined);
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(holds.iter().any(open), "{holds:?}");
    // A finding in the ecosystem of the sources stays a FAIL: `pyapp.a` lies outside `pyapp.b`.
    let outside = scope_rule("ext_pkg", &["pyapp.b"]);
    assert_eq!(with_scope(outside, "SCOPE", &joined), "FAIL");
}

/// #3055: an unresolved import of the name in another part can be that name. The absence of a
/// second ecosystem is not proven, so the rule gives no PASS.
#[test]
fn an_unresolved_import_of_the_name_keeps_the_rule_open() {
    let rust_toml = RUST_TOML;
    let python = StdPart {
        form: Form::Unresolved,
        ..python_importing("toml")
    };
    let scope = scope_rule("toml", &["native.a"]);
    // Control: the Python part imports another name, so only Cargo uses `toml`.
    let other = [RUST_TOML, python_importing("tempfile")];
    let alone = judge_rules(vec![scope.clone()], "SCOPE", node("py"), node("rs"), &other);
    assert_eq!(alone.0, "PASS", "{alone:?}");
    let (word, holds) = judge_rules(
        vec![scope],
        "SCOPE",
        node("py"),
        node("rs"),
        &[rust_toml, python],
    );
    assert_eq!(word, "UNKNOWN", "{holds:?}");
    assert!(
        holds.iter().any(|reason| unnamed(reason, "toml")),
        "{holds:?}"
    );
}

/// True for the typed reason of a rule that names `name` without an ecosystem, with a next action.
fn unnamed(reason: &archkeel_model::Reason, name: &str) -> bool {
    matches!(
        reason,
        archkeel_model::Reason::NotComplete(archkeel_model::Cause::EcosystemUnnamed(_))
    ) && reason
        .to_string()
        .contains(&format!("names {name} without an ecosystem"))
        && reason.to_string().contains("next:")
}

/// #3055, the case of the self-check: the Rust runner uses the Cargo crate `tempfile`, and the
/// Python shell imports the standard module `tempfile`. A rule without an ecosystem is open, and
/// its reason names both uses. The Python-standard reading has a use outside the sources, so the
/// rule FAILs; without an ecosystem on the rule it cannot pass.
#[test]
fn a_standard_module_counts_as_a_second_ecosystem_of_its_name() {
    let python = StdPart {
        form: Form::Builtin,
        ..python_importing("tempfile")
    };
    let joined = [RUST_TEMPFILE, python];
    let scope = scope_rule("tempfile", &["native.a"]);
    let (word, holds) = judge_rules(
        vec![scope.clone()],
        "SCOPE",
        node("py"),
        node("rs"),
        &joined,
    );
    assert_eq!(word, "FAIL", "{holds:?}");
    let text = holds
        .iter()
        .find(|reason| unnamed(reason, "tempfile"))
        .map(ToString::to_string);
    let text = text.unwrap_or_default();
    assert!(text.contains(r#""cargo" uses it in rs/a"#), "{text}");
    assert!(
        text.contains(r#"{"standard":"python"} uses it in py/a"#),
        "{text}"
    );
    assert_eq!(with_scope(scope, "R", &joined), "FAIL");
}

/// #3055, merge condition of the owner: the Python part is complete and correct, and the Rust part
/// has files that the collector did not read. A Rust use of the name can hide there: no PASS.
#[test]
fn a_part_with_unread_files_keeps_the_rule_from_passing() {
    let joined = [RUST_TEMPFILE, python_importing("ext_pkg")];
    let scope = scope_rule("ext_pkg", &["pyapp.a"]);
    let alone = judge_rules(
        vec![scope.clone()],
        "SCOPE",
        node("py"),
        node("rs"),
        &joined,
    );
    assert_eq!(alone.0, "PASS", "{alone:?}");
    let unread = StdPart {
        unread: true,
        ..RUST_TEMPFILE
    };
    let gap = [unread, python_importing("ext_pkg")];
    let (word, holds) = judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &gap);
    assert_ne!(word, "PASS", "{holds:?}");
}

/// The model of the joined Rust and Python parts under the component nodes `nodes`.
fn joined_model(nodes: &[(&str, serde_json::Value)]) -> Model {
    let root = node("sys");
    let bytes = root.to_string().into_bytes();
    let mut all = vec![("", root)];
    all.extend(nodes.iter().cloned());
    let tree = tree(&all).unwrap();
    let parts = [RUST_TEMPFILE, python_importing("tempfile")];
    let graph = Graph::join(parts.iter().map(|part| std_part(part, &bytes)).collect()).unwrap();
    Model::of_directories(tree.comparison(), graph, None)
        .map_err(|error| error.1)
        .unwrap()
}

/// #3055, Q02: an import (`Library::standard`) and a type binding (`StandardLibraries::holds`)
/// end in one decision, `Settings::standard` of the part of the module. A component with modules
/// in two languages is standard only where both parts say so.
#[test]
fn imports_and_type_bindings_ask_one_standard_library_decision() {
    let model = joined_model(&[("py", node("py")), ("rs", node("rs"))]);
    let (graph, standard) = (model.graph(), StandardLibraries::of(&model, model.graph()));
    for (component, module) in [("py", "pyapp.a"), ("rs", "native.a")] {
        for root in ["tempfile", "alloc"] {
            // No proven target kind: the name list of the part decides.
            let import = graph
                .library(module, root, &archkeel_model::Resolved::Local)
                .is_some_and(|l| l.standard());
            assert_eq!(
                standard.holds(component, root),
                import,
                "{component} {root}"
            );
        }
    }
    assert!(standard.holds("py", "tempfile") && standard.holds("rs", "alloc"));
    assert!(!standard.holds("py", "alloc") && !standard.holds("rs", "tempfile"));
    // The root alone owns the modules of both parts: no root is standard in both.
    let mixed = joined_model(&[]);
    let owners = mixed.module_owners();
    for module in ["pyapp.a", "native.a"] {
        let owner = owners.get(module).and_then(|id| mixed.component_by_id(*id));
        assert_eq!(owner.map(|c| c.id().as_text()), Some("sys"), "{module}");
    }
    let standard = StandardLibraries::of(&mixed, mixed.graph());
    assert!(!standard.holds("sys", "tempfile") && !standard.holds("sys", "alloc"));
}

/// #3055: a rule that names its ecosystem names one library. Only the Cargo crate `tempfile` is
/// governed and declared; the Python standard module of the same name is another library.
#[test]
fn a_named_ecosystem_makes_the_rule_definite() {
    let python = StdPart {
        form: Form::Builtin,
        ..python_importing("tempfile")
    };
    let joined = [RUST_TEMPFILE, python];
    let named = |ecosystem: serde_json::Value, allowed: &[&str]| {
        rule(
            "SCOPE",
            "external_dependency_scope",
            json!({"dependency": "tempfile", "ecosystem": ecosystem, "allowed_sources": allowed}),
        )
    };
    let judge = |scope| judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &joined);
    assert_eq!(judge(named(json!("cargo"), &["native.a"])).0, "PASS");
    assert_eq!(
        with_scope(named(json!("cargo"), &["native.a"]), "R", &joined),
        "PASS"
    );
    // Counter-example: the Rust import outside the allowed sources.
    assert_eq!(judge(named(json!("cargo"), &["native.b"])).0, "FAIL");
    // The standard module is governed only when the rule names it.
    let standard = json!({"standard": "python"});
    assert_eq!(judge(named(standard.clone(), &["pyapp.a"])).0, "PASS");
    assert_eq!(judge(named(standard, &["pyapp.b"])).0, "FAIL");
}

/// #3055, the guard of the owner: a named ecosystem that matches no import of the name gives
/// UNKNOWN, never a PASS without subjects. `pypi` does not name the standard module `tempfile`.
#[test]
fn a_named_ecosystem_without_a_subject_is_unknown() {
    let python = StdPart {
        form: Form::Builtin,
        ..python_importing("tempfile")
    };
    let joined = [RUST_TEMPFILE, python];
    for (ecosystem, cause) in [
        (
            json!("npm"),
            "no module can import a library of the named ecosystem",
        ),
        (
            json!({"standard": "typescript"}),
            "no module can import a library of the named ecosystem",
        ),
        (json!("pypi"), "the named package matches no import"),
    ] {
        let scope = rule(
            "SCOPE",
            "external_dependency_scope",
            json!({"dependency": "tempfile", "ecosystem": ecosystem, "allowed_sources": ["native.a"]}),
        );
        let (word, holds) = judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &joined);
        assert_eq!(word, "UNKNOWN", "{ecosystem}: {holds:?}");
        assert!(
            holds.iter().any(|hold| hold.to_string().contains(cause)),
            "{ecosystem}: {holds:?}"
        );
    }
}

/// #3055: sources that select no module name no ecosystem. One use of the name decides the library.
/// With a use in a second ecosystem the rule is open, and its reason names both uses. It still
/// FAILs: no module is a source, so in each reading the use of that ecosystem is outside.
#[test]
fn a_rule_whose_sources_have_no_language_reads_the_one_use_of_its_name() {
    let scope = scope_rule("tempfile", &["native.none"]);
    let rust_only = [RUST_TEMPFILE, python_importing("ext_pkg")];
    let (word, holds) = judge_rules(
        vec![scope.clone()],
        "SCOPE",
        node("py"),
        node("rs"),
        &rust_only,
    );
    assert_eq!(word, "FAIL", "{holds:?}");
    let python = StdPart {
        form: Form::Builtin,
        ..python_importing("tempfile")
    };
    let both = [RUST_TEMPFILE, python];
    let (word, holds) = judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &both);
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(
        holds.iter().any(|reason| unnamed(reason, "tempfile")),
        "{holds:?}"
    );
}

/// #3055, condition (b): never PASS; FAIL when one reading has a violation; UNKNOWN when none has.
/// Each case gives the verdict of the rule without an ecosystem, and the definite verdict with
/// `ecosystem`. A FAIL keeps its reason.
#[test]
fn condition_b_keeps_a_finding_and_the_field_gives_the_definite_answer() {
    let python = StdPart {
        form: Form::Builtin,
        ..python_importing("tempfile")
    };
    let both = [RUST_TEMPFILE, python];
    let scope = |allowed: &[&str], ecosystem: Option<serde_json::Value>| {
        let mut fields = json!({"dependency": "tempfile", "allowed_sources": allowed});
        if let Some(ecosystem) = ecosystem {
            fields["ecosystem"] = ecosystem;
        }
        rule("SCOPE", "external_dependency_scope", fields)
    };
    let judge =
        |scope, parts: &[StdPart]| judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), parts);
    // (c) Sources of two languages. The Cargo reading has no finding, the Python reading has one.
    let (word, holds) = judge(scope(&["native.a", "pyapp.b"], None), &both);
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(
        holds.iter().any(|reason| unnamed(reason, "tempfile")),
        "{holds:?}"
    );
    let cargo = Some(json!("cargo"));
    let standard = Some(json!({"standard": "python"}));
    assert_eq!(
        judge(scope(&["native.a", "pyapp.b"], cargo.clone()), &both).0,
        "PASS"
    );
    assert_eq!(
        judge(scope(&["native.a", "pyapp.b"], standard.clone()), &both).0,
        "FAIL"
    );
    // (b) Sources without a language, uses in two ecosystems: FAIL in each reading.
    assert_eq!(
        judge(scope(&["native.none"], cargo.clone()), &both).0,
        "FAIL"
    );
    assert_eq!(judge(scope(&["native.none"], standard), &both).0, "FAIL");
    // (a) Sources without a language, one use: definite, no open reason.
    let rust_only = [RUST_TEMPFILE, python_importing("ext_pkg")];
    let (word, holds) = judge(scope(&["native.none"], None), &rust_only);
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(
        !holds.iter().any(|reason| unnamed(reason, "tempfile")),
        "{holds:?}"
    );
    assert_eq!(judge(scope(&["native.none"], cargo), &rust_only).0, "FAIL");
}

/// #3055, counter-example for condition (b): a use of the name from a module that no part lists
/// has no ecosystem in a joined system, so a rule would drop it. Admission refuses the part reply:
/// the Python import record and the Rust written site alike.
#[test]
fn admission_refuses_a_use_from_a_module_that_the_part_does_not_list() {
    let python = [Form::Builtin, Form::External, Form::Unresolved].map(|form| StdPart {
        form,
        ghost: true,
        ..python_importing("tempfile")
    });
    let rust = StdPart {
        ghost: true,
        ..RUST_TEMPFILE
    };
    for part in python.iter().chain([&rust]) {
        let refused = archkeel_admission::ingest_typed(std_reply(part)).map(|_| ());
        let error = refused.expect_err("a use from an unlisted module must be refused");
        let expected = format!(
            "source record names an unobserved module: {}.ghost at {}/a:",
            part.namespace, part.dir
        );
        assert!(error.starts_with(&expected), "{error}");
    }
}

/// #3055, rows 1 and 3 of the owner table side by side. A Python rule for `ext_pkg` in `pyapp.a`.
/// Only a Rust crate uses the name: the rule means the PyPI library, the crate is another library,
/// and no PyPI import exists, so the rule is UNKNOWN. A second, allowed Python use makes the name
/// open: the Cargo reading has a use outside the sources, so the rule FAILs, and its reason names
/// the way out, `ecosystem: "pypi"`.
#[test]
fn an_allowed_second_use_makes_the_name_open_and_the_other_reading_fail() {
    let rust_ext = StdPart {
        imports: "ext_pkg",
        ..RUST_TEMPFILE
    };
    let scope = scope_rule("ext_pkg", &["pyapp.a"]);
    let rust_only = [rust_ext, python_importing("other_pkg")];
    let (word, holds) = judge_rules(
        vec![scope.clone()],
        "SCOPE",
        node("py"),
        node("rs"),
        &rust_only,
    );
    // Only Cargo uses the name of the Python rule: the hold names the field (owner, 21:10).
    assert_eq!(word, "UNKNOWN", "{holds:?}");
    assert!(
        holds.iter().any(|reason| unnamed(reason, "ext_pkg")),
        "{holds:?}"
    );
    let rust_ext = StdPart {
        imports: "ext_pkg",
        ..RUST_TEMPFILE
    };
    let both = [rust_ext, python_importing("ext_pkg")];
    let (word, holds) = judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &both);
    assert_eq!(word, "FAIL", "{holds:?}");
    let text = holds
        .iter()
        .find(|reason| unnamed(reason, "ext_pkg"))
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(
        text.ends_with("next: set the rule field `ecosystem` to the library that the rule means: \"cargo\" or \"pypi\" (#3055)"),
        "{text}"
    );
    println!("ROW3-REASON {text}");
}

/// The readings of each finding of rule `id`: empty for a definite rule (#3055).
fn readings_of(rules: Vec<serde_json::Value>, id: &str, parts: &[StdPart]) -> Vec<Vec<Ecosystem>> {
    let mut root = node("sys");
    root["rules"] = json!(rules);
    let bytes = root.to_string().into_bytes();
    let tree = tree(&[("", root), ("py", node("py")), ("rs", node("rs"))]).unwrap();
    let graphs: Vec<Graph> = parts.iter().map(|part| std_part(part, &bytes)).collect();
    let model = Model::of_directories(tree.comparison(), Graph::join(graphs).unwrap(), None)
        .map_err(|error| error.1)
        .unwrap();
    let outcomes = crate::evaluate(&model, None);
    let outcome = crate::tree_tests::find(&outcomes, id).expect("the rule has an outcome");
    let readings: Vec<Vec<Ecosystem>> = outcome
        .violations()
        .iter()
        .filter_map(|violation| match violation {
            Violation::OutsideScope { readings, .. } | Violation::Undeclared { readings, .. } => {
                Some(readings.clone())
            }
            _ => None,
        })
        .collect();
    // Every finding of a scope rule is one of the two kinds.
    assert_eq!(
        readings.len(),
        outcome.violations().len(),
        "{:?}",
        outcome.violations()
    );
    readings
}

/// #3055: Eval marks a finding of an open rule with the ecosystems that use the name, for both
/// rule kinds; a finding of a definite rule has none, so its text stays.
#[test]
fn a_finding_carries_the_readings_only_when_its_rule_is_open() {
    let open = vec![Ecosystem::Cargo, Ecosystem::PyPI];
    let rust_ext = || StdPart {
        imports: "ext_pkg",
        ..RUST_TEMPFILE
    };
    let both = [rust_ext(), python_importing("ext_pkg")];
    let scope = scope_rule("ext_pkg", &["pyapp.a"]);
    assert_eq!(
        readings_of(vec![scope.clone()], "SCOPE", &both),
        vec![open.clone()]
    );
    let complete = rule("R", "complete_external_scope", json!({"source": "native"}));
    assert_eq!(
        readings_of(vec![complete.clone(), scope], "R", &both),
        vec![open]
    );
    // The same name with the ecosystem named: definite, and the findings carry no readings.
    let mut exact = scope_rule("ext_pkg", &["pyapp.a"]);
    exact["ecosystem"] = json!("pypi");
    assert_eq!(
        readings_of(vec![complete.clone(), exact], "R", &both),
        vec![Vec::<Ecosystem>::new()]
    );
    let mut cargo = scope_rule("ext_pkg", &["native.b"]);
    cargo["ecosystem"] = json!("cargo");
    assert_eq!(
        readings_of(vec![cargo], "SCOPE", &both),
        vec![Vec::<Ecosystem>::new()]
    );
    // Sources of two languages, and only Cargo uses the name: definite.
    let joined = [RUST_TOML, python_importing("tempfile")];
    let scope = scope_rule("toml", &["pyapp", "native.b"]);
    assert_eq!(
        readings_of(vec![scope], "SCOPE", &joined),
        vec![Vec::<Ecosystem>::new()]
    );
}

/// One row of the #3055 language table: a part whose module `lang.a` imports `name` in the form
/// that its collector writes, joined with a part of another language that imports another name.
struct LanguageRow {
    label: &'static str,
    part: StdPart,
    standard: serde_json::Value,
    package: &'static str,
    /// Inside and outside the sources: the standard value, the package value, no field.
    expected: [&'static str; 6],
}

/// The collector profile of a language, its standard key and names, and its contract word.
struct Language {
    profile: Profile,
    key: &'static str,
    names: &'static [&'static str],
    word: &'static str,
}

const PYTHON: Language = Language {
    profile: Profile::Python,
    key: "archkeel-python-analyzer",
    names: &["os", "tempfile", "typing"],
    word: "python",
};
const RUST: Language = Language {
    profile: Profile::Rust,
    key: "archkeel-rust-imports",
    names: &["alloc", "core", "std"],
    word: "rust",
};
const TYPESCRIPT: Language = Language {
    profile: Profile::TypeScript,
    key: "archkeel-typescript-imports",
    names: &[],
    word: "typescript",
};
const DART: Language = Language {
    profile: Profile::Dart,
    key: "archkeel-dart-analyzer",
    names: &["dart"],
    word: "dart",
};
const JAVA: Language = Language {
    profile: Profile::Java,
    key: "archkeel-java-syntax",
    names: &[],
    word: "java",
};
const KOTLIN: Language = Language {
    profile: Profile::Kotlin,
    key: "archkeel-kotlin-syntax",
    names: &[],
    word: "kotlin",
};

fn language_part(language: &Language, imports: &'static str, form: Form) -> StdPart {
    StdPart {
        profile: language.profile,
        key: language.key,
        standard: language.names,
        namespace: "lang",
        dir: if language.profile == Profile::Rust {
            "rs"
        } else {
            "py"
        },
        imports,
        form,
        unread: false,
        ghost: false,
        listed: Listed::Compiler,
    }
}

/// The row part and a second part in the other tree node, so that each node has a scan.
fn joined_with_other(part: &StdPart) -> [StdPart; 2] {
    let other = if part.profile == Profile::Rust {
        python_importing("zzz_other")
    } else {
        StdPart {
            imports: "zzz_other",
            ..RUST_TEMPFILE
        }
    };
    [StdPart { ..*part }, other]
}

/// The word of a scope rule for the import of `part`, with `value` in the field `ecosystem`. A
/// panic is a word, so one wrong row does not end the table.
fn judge_row(part: &StdPart, value: Option<&serde_json::Value>, allowed: &str) -> String {
    let mut scope = scope_rule(part.imports, &[allowed]);
    if let Some(value) = value {
        scope["ecosystem"] = value.clone();
    }
    let parts = joined_with_other(part);
    let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &parts).0
    }));
    judged.unwrap_or_else(|_| "PANIC".to_owned())
}

/// One case of the language table: label, language, imported name, collector form, package value.
type Case = (&'static str, Language, &'static str, Form, &'static str);

/// The rows of one expected class: inside and outside the sources, for the standard value, the
/// package value and no field. The expected words are written before the run.
fn rows_of(expected: [&'static str; 6], cases: Vec<Case>) -> Vec<LanguageRow> {
    (cases.into_iter())
        .map(|(label, language, imports, form, package)| LanguageRow {
            label,
            part: language_part(&language, imports, form),
            standard: json!({ "standard": language.word }),
            package,
            expected,
        })
        .collect()
}

/// A proven builtin, or a name in the list of its language: of the standard library.
fn standard_rows() -> Vec<LanguageRow> {
    use Form::{Builtin, External};
    rows_of(
        ["PASS", "FAIL", "UNKNOWN", "UNKNOWN", "PASS", "FAIL"],
        vec![
            ("python os (builtin, listed)", PYTHON, "os", Builtin, "pypi"),
            (
                "python os.path (builtin, listed)",
                PYTHON,
                "os.path",
                Builtin,
                "pypi",
            ),
            (
                "python tempfile (builtin, listed)",
                PYTHON,
                "tempfile",
                Builtin,
                "pypi",
            ),
            ("rust std (compiler site)", RUST, "std", External, "cargo"),
            ("rust core (compiler site)", RUST, "core", External, "cargo"),
            (
                "rust alloc (compiler site)",
                RUST,
                "alloc",
                External,
                "cargo",
            ),
            (
                "dart dart.core (builtin, listed)",
                DART,
                "dart.core",
                Builtin,
                "pub",
            ),
        ],
    )
}

/// A builtin of a language that writes a builtin in more than one form (#3085, owner decision
/// of 24 December 2026, 19:45): never PASS, FAIL stays FAIL.
fn several_forms_rows() -> Vec<LanguageRow> {
    use Form::Builtin;
    rows_of(
        ["UNKNOWN", "FAIL", "UNKNOWN", "UNKNOWN", "UNKNOWN", "FAIL"],
        vec![(
            "typescript events (builtin)",
            TYPESCRIPT,
            "events",
            Builtin,
            "npm",
        )],
    )
}

/// A package of the ecosystem of its language.
fn package_rows() -> Vec<LanguageRow> {
    use Form::External;
    rows_of(
        ["UNKNOWN", "UNKNOWN", "PASS", "FAIL", "PASS", "FAIL"],
        vec![
            (
                "python requests (package)",
                PYTHON,
                "requests",
                External,
                "pypi",
            ),
            ("rust toml (compiler site)", RUST, "toml", External, "cargo"),
            (
                "typescript foo (package)",
                TYPESCRIPT,
                "foo",
                External,
                "npm",
            ),
            ("dart http (package)", DART, "http", External, "pub"),
        ],
    )
}

/// An import whose kind no collector proves and no list names: never a PASS.
fn unproven_rows() -> Vec<LanguageRow> {
    use Form::Unresolved;
    rows_of(
        ["UNKNOWN"; 6],
        vec![
            (
                "java java.util (no proof)",
                JAVA,
                "java.util",
                Unresolved,
                "maven",
            ),
            (
                "kotlin kotlin.collections (no proof)",
                KOTLIN,
                "kotlin.collections",
                Unresolved,
                "maven",
            ),
        ],
    )
}

/// #3055 review F1, all languages. A proven builtin, or a name in the list of its language, is of
/// the standard library: the standard value passes inside and fails outside, and the package value
/// names no import (UNKNOWN). A package is the reverse. The rule without the field has one reading
/// and stays as before. An import whose kind no collector proves (Java, Kotlin) is UNKNOWN.
#[test]
fn the_ecosystem_field_reads_the_proven_kind_of_an_import_in_each_language() {
    let mut wrong = Vec::new();
    let groups = [
        standard_rows(),
        several_forms_rows(),
        package_rows(),
        unproven_rows(),
    ];
    let rows: Vec<LanguageRow> = groups.into_iter().flatten().collect();
    assert_eq!(rows.len(), 14);
    for row in rows {
        let values = [Some(row.standard.clone()), Some(json!(row.package)), None];
        let words: Vec<String> = (values.iter())
            .flat_map(|value| {
                ["lang.a", "lang.b"].map(|allowed| judge_row(&row.part, value.as_ref(), allowed))
            })
            .collect();
        println!(
            "LANGUAGE-ROW {} | standard in {} out {} | {} in {} out {} | no field in {} out {}",
            row.label, words[0], words[1], row.package, words[2], words[3], words[4], words[5]
        );
        if words != row.expected {
            wrong.push(format!(
                "{}: {words:?}, expected {:?}",
                row.label, row.expected
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// #3055 review F1: a rule cannot name `node:path` (the grammar refuses it), so the
/// prefix form is checked by `complete_external_scope`: a proven builtin is declared by its
/// language, an undeclared npm package is not.
#[test]
fn a_node_builtin_with_the_prefix_is_standard_for_the_complete_scope() {
    let rows = [
        (
            "node:path (builtin)",
            language_part(&TYPESCRIPT, "node:path", Form::Builtin),
            "PASS",
        ),
        (
            "events (builtin)",
            language_part(&TYPESCRIPT, "events", Form::Builtin),
            "PASS",
        ),
        (
            "foo (package, no rule)",
            language_part(&TYPESCRIPT, "foo", Form::External),
            "FAIL",
        ),
    ];
    let mut wrong = Vec::new();
    for (label, part, expected) in rows {
        let complete = rule("R", "complete_external_scope", json!({"source": "lang"}));
        let parts = joined_with_other(&part);
        let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            judge_rules(vec![complete], "R", node("py"), node("rs"), &parts).0
        }));
        let word = judged.unwrap_or_else(|_| "PANIC".to_owned());
        println!("COMPLETE-ROW {label} | {word}");
        if word != expected {
            wrong.push(format!("{label}: {word}, expected {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[path = "builtin_forms_tests.rs"]
mod builtin_forms_tests;
#[path = "observable_tests.rs"]
mod observable_tests;
