// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A rule on a target outside the project reads PASS only when the evidence can show the target
//! (#3088, #3090). An import inside the target is FAIL. An import that ends above the target is
//! UNKNOWN, because the source can use the target through it. Another name proves nothing.

use archkeel_facts::envelope::Reply;

use super::*;

/// One import of module `<namespace>.a`: its target and the imported name.
type Written = (&'static str, Option<&'static str>);

const PYTHON_PART: StdPart = StdPart {
    profile: Profile::Python,
    key: "archkeel-python-analyzer",
    standard: &["os"],
    namespace: "pyapp",
    dir: "py",
    imports: "os",
    form: Form::External,
    unread: false,
    ghost: false,
};

const NPM_PART: StdPart = StdPart {
    profile: Profile::TypeScript,
    key: "archkeel-typescript-imports",
    standard: &[],
    ..PYTHON_PART
};

const RUST_PART: StdPart = StdPart {
    standard: &["std"],
    dir: "py",
    namespace: "pyapp",
    ..RUST_TEMPFILE
};

/// The reply of a part whose import binds `symbol`.
pub(super) fn reply_of(part: &StdPart, symbol: Option<&str>) -> Reply {
    let mut reply = std_reply(part);
    for section in &mut reply.facts.sections {
        let Section::Imports(records) = section else {
            continue;
        };
        for record in records {
            let archkeel_facts::ImportFact::Import(data) = &mut record.data else {
                continue;
            };
            data.symbol = symbol.map(str::to_owned);
            data.binding = symbol.map(str::to_owned);
            data.symbols_known = true;
        }
    }
    reply
}

/// The word and the reason texts of `rule` over one part.
pub(super) fn judge_reply(
    rule: serde_json::Value,
    reply: Reply,
    part: &StdPart,
) -> (String, Vec<String>) {
    let id = rule["id"].as_str().unwrap().to_owned();
    judge_all(json!([rule]), &id, reply, part)
}

/// The word and the reason texts of rule `id` among `rules` over one part.
fn judge_all(
    rules: serde_json::Value,
    id: &str,
    reply: Reply,
    part: &StdPart,
) -> (String, Vec<String>) {
    judge_replies(rules, id, vec![(reply, part)])
}

/// The same over the joined parts of these replies. The scan roots are `py` and `rs`.
pub(super) fn judge_replies(
    rules: serde_json::Value,
    id: &str,
    replies: Vec<(Reply, &StdPart)>,
) -> (String, Vec<String>) {
    let mut root = node("sys");
    root["rules"] = rules;
    let bytes = root.to_string().into_bytes();
    let mut nodes = vec![("", root), ("py", node("py"))];
    if replies.len() > 1 {
        nodes.push(("rs", node("rs")));
    }
    let tree = tree(&nodes).unwrap();
    let mut graphs: Vec<Graph> = (replies.into_iter())
        .map(|(reply, part)| std_graph(reply, part, &bytes))
        .collect();
    let graph = if graphs.len() == 1 {
        graphs.remove(0)
    } else {
        Graph::join(graphs).unwrap()
    };
    let model = Model::of_directories(tree.comparison(), graph, None)
        .map_err(|error| error.1)
        .unwrap();
    let outcomes = crate::evaluate(&model, None);
    let holds = crate::tree_tests::find(&outcomes, id)
        .map(|outcome| outcome.result().holds())
        .unwrap_or_default()
        .iter()
        .map(ToString::to_string)
        .collect();
    (verdict(&outcomes, id).0, holds)
}

pub(super) fn ban(source: &str, target: &str, kind: &str) -> serde_json::Value {
    rule(
        "BAN",
        "forbidden_dependency",
        json!({"source": source, "target": target, "target_kind": kind,
            "include_type_checking": true}),
    )
}

fn word(rule: serde_json::Value, part: &StdPart, (target, symbol): Written) -> String {
    let part = StdPart {
        imports: target,
        ..*part
    };
    judge_reply(rule, reply_of(&part, symbol), &part).0
}

#[test]
fn a_python_import_below_or_above_the_banned_name_is_never_a_pass() {
    let mut wrong = Vec::new();
    for (written, target, expected) in [
        // The imported name is a part of the path (#3090).
        (("os", Some("path")), "os.path", "FAIL"),
        (("os.path", None), "os.path", "FAIL"),
        (("os.path", Some("join")), "os.path", "FAIL"),
        // `os.path` is in reach of the source.
        (("os", None), "os.path", "UNKNOWN"),
        (("os", Some("*")), "os.path", "UNKNOWN"),
        // `path.join` is in reach, not named.
        (("os", Some("path")), "os.path.join", "UNKNOWN"),
        // The whole library is banned.
        (("os", None), "os", "FAIL"),
        (("os", Some("path")), "os", "FAIL"),
        // Controls: another name, another part, a typo and an unused library keep PASS.
        (("os", Some("getcwd")), "os.path", "PASS"),
        (("os", Some("pathology")), "os.path", "PASS"),
        (("ossify", None), "os.path", "PASS"),
        (("os", None), "tokoi", "PASS"),
        (("os", None), "json", "PASS"),
    ] {
        let found = word(
            ban("pyapp", target, "import_namespace"),
            &PYTHON_PART,
            written,
        );
        if found != expected {
            wrong.push(format!(
                "{written:?} / {target}: {found}, expected {expected}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_module_target_outside_the_project_reads_the_imported_name() {
    let rule = |target: &str| ban("pyapp", target, "module");
    let from_os_path = ("os", Some("path"));
    assert_eq!(word(rule("os.path"), &PYTHON_PART, from_os_path), "FAIL");
    assert_eq!(word(rule("os.path"), &PYTHON_PART, ("os", None)), "UNKNOWN");
}

/// A `module` target of the project keeps its reading: an external name above it proves nothing.
#[test]
fn a_module_of_the_project_is_not_a_part_of_an_external_package() {
    let rule = ban("pyapp.a", "pyapp.b", "module");
    assert_eq!(word(rule, &NPM_PART, ("pyapp", None)), "PASS");
}

#[test]
fn a_typed_package_does_not_prove_that_a_part_of_it_is_unused() {
    let mut wrong = Vec::new();
    for (part, package, target, expected) in [
        (&NPM_PART, "lib", "lib/deep", "UNKNOWN"),
        (&NPM_PART, "lib", "lib.deep", "UNKNOWN"),
        (&NPM_PART, "@a/b", "@a/b/c", "UNKNOWN"),
        (&NPM_PART, "@a/b", "@a/b", "FAIL"),
        (&NPM_PART, "@a/b", "@a/bc", "PASS"),
        (&NPM_PART, "foobar", "foo/c", "PASS"),
        (&RUST_PART, "std", "std.process", "UNKNOWN"),
        (&RUST_PART, "std", "std", "FAIL"),
        (&RUST_PART, "std", "tokio.process", "PASS"),
        (&RUST_PART, "leaf_long", "leaf.inner", "PASS"),
    ] {
        let found = word(
            ban("pyapp", target, "import_namespace"),
            part,
            (package, None),
        );
        if found != expected {
            wrong.push(format!(
                "{package} / {target}: {found}, expected {expected}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Only the selected sources that the rule does not allow can hide a use.
#[test]
fn an_import_that_the_rule_does_not_judge_holds_nothing() {
    let os = ("os", None);
    let other = ban("pyapp.b", "os.path", "import_namespace");
    assert_eq!(word(other, &PYTHON_PART, os), "PASS");
    let mut allowed = ban("pyapp", "os.path", "import_namespace");
    allowed["allowed_sources"] = json!(["pyapp.a"]);
    assert_eq!(word(allowed, &PYTHON_PART, os), "PASS");
}

/// State the bound name and the bound module of the import record `id`.
fn state_binding(reply: &mut Reply, id: &str, binding: &str, stated: Option<&str>) {
    for section in &mut reply.facts.sections {
        let archkeel_facts::Section::Imports(records) = section else {
            continue;
        };
        for record in records.iter_mut().filter(|r| r.id.as_str() == id) {
            let data = record.import_mut();
            data.binding = Some(binding.to_owned());
            data.bound_module = stated.map(ModuleName::new);
        }
    }
}

/// `import os.path` binds `os`, so `os.system` is in reach. `import os.path as q` binds the target.
#[test]
fn an_import_that_binds_a_module_above_its_target_opens_that_module() {
    let mut wrong = Vec::new();
    for (stated, binding, target, expected) in [
        (Some("os"), "os", "os.system", "UNKNOWN"),
        (Some("os.path"), "q", "os.system", "PASS"),
        // The alias has the name of the parent, and the producer states the target.
        (Some("os.path"), "os", "os.system", "PASS"),
        // A reply that lost the statement never gives a stronger verdict.
        (None, "os", "os.system", "UNKNOWN"),
        (None, "q", "os.system", "PASS"),
        (Some("os"), "os", "os.path", "FAIL"),
        (Some("os"), "os", "os", "FAIL"),
        (Some("os"), "os", "osx.system", "PASS"),
    ] {
        let mut reply = reply_with(&[("pyapp.a", target, None), ("pyapp.b", "os.path", None)]);
        state_binding(&mut reply, "IMP-1", binding, stated);
        for rule in [
            ban("pyapp.b", target, "import_namespace"),
            scope_rule(target, &["pyapp.a"]),
        ] {
            let judged = judge_reply(rule, reply.clone(), &PYTHON_PART);
            let cause = "binds a module above";
            let explained = judged.1.iter().any(|hold| hold.contains(cause));
            if judged.0 != expected || (expected == "UNKNOWN") != explained {
                wrong.push(format!(
                    "{stated:?} {binding} / {target}: {judged:?}, {expected}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The npm package `foo.bar` is no part of npm `foo`. It says nothing about Python `import foo`.
#[test]
fn a_dotted_package_closes_no_import_of_another_ecosystem() {
    let npm = |namespace, dir, imports| StdPart {
        namespace,
        dir,
        imports,
        ..NPM_PART
    };
    let mut wrong = Vec::new();
    for (ecosystem, expected) in [(None, "UNKNOWN"), (Some("npm"), "PASS")] {
        let inside = npm("other", "rs", "foo.bar");
        let python = StdPart {
            imports: "foo",
            form: Form::Builtin,
            ..PYTHON_PART
        };
        let mut scope = scope_rule("foo.bar", &["other.a"]);
        if let Some(ecosystem) = ecosystem {
            scope["ecosystem"] = json!(ecosystem);
        }
        let judged = judge_rules(
            vec![scope],
            "SCOPE",
            node("py"),
            node("rs"),
            &[python, inside],
        );
        if judged.0 != expected {
            wrong.push(format!(
                "python {ecosystem:?}: {judged:?}, expected {expected}"
            ));
        }
    }
    // Control: npm `foo` beside npm `foo.bar`.
    let parts = [npm("lang", "py", "foo"), npm("other", "rs", "foo.bar")];
    let scope = scope_rule("foo.bar", &["other.a"]);
    let judged = judge_rules(vec![scope], "SCOPE", node("py"), node("rs"), &parts);
    if judged.0 != "PASS" {
        wrong.push(format!("npm: {judged:?}, expected PASS"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The name of the import is the banned module, so its own names are not in the evidence.
#[test]
fn a_banned_symbol_of_an_imported_module_stays_open() {
    let mut rule = ban("pyapp", "os.path", "import_namespace");
    rule["target_symbol"] = json!("join");
    for (written, expected) in [
        (("os", Some("path")), "UNKNOWN"),
        (("os", None), "UNKNOWN"),
        (("os.path", Some("join")), "FAIL"),
    ] {
        assert_eq!(word(rule.clone(), &PYTHON_PART, written), expected);
    }
}

/// A Python reply with the modules `pyapp.a`, `pyapp.b` and `pyapp.c` and these imports: the
/// importing module, the target and the imported name.
fn reply_with(imports: &[(&str, &str, Option<&str>)]) -> Reply {
    use archkeel_facts::envelope::Target;
    use archkeel_facts::ids::{FactId, PackageName};
    let specs = [
        ("A", "py/a", "pyapp.a", "pyapp"),
        ("B", "py/b", "pyapp.b", "pyapp"),
        ("C", "py/c", "pyapp.c", "pyapp"),
    ];
    let mut reply = crate::evidence_scope_tests::base_reply(Profile::Python, "py", &specs);
    reply.facts.validation.standard_library = PYTHON_PART.key.to_owned();
    let file = |module: &str| format!("py/{}", module.trim_start_matches("pyapp."));
    for (index, (source, target, symbol)) in imports.iter().enumerate() {
        let id = format!("IMP-{index}");
        let import_id = FactId::new(id.clone());
        let package = target.split('.').next().unwrap();
        let typed = if package == "pyapp" {
            Target::Local {
                import_id,
                module: ModuleName::new(*target),
                file: file(target),
                runtime_file: None,
                declaration_file: None,
            }
        } else {
            Target::Builtin {
                import_id,
                name: (*target).to_owned(),
            }
        };
        crate::evidence_scope_tests::add_import(
            &mut reply,
            &id,
            &format!("EVD-IMP-{index}"),
            &file(source),
            source,
            target,
            PackageName::new(package).as_str(),
            typed,
        );
        crate::evidence_scope_tests::state_names(&mut reply, &id, *symbol, &[]);
    }
    reply
}

/// `pyapp.b` reaches the library only through `pyapp.a`; `pyapp.c` makes `os.path` a known name.
#[test]
fn a_chain_ends_at_the_same_imports_as_a_direct_use() {
    let mut wrong = Vec::new();
    for (symbol, expected) in [
        (Some("path"), "FAIL"),
        (None, "UNKNOWN"),
        (Some("getcwd"), "PASS"),
    ] {
        let reply = reply_with(&[
            ("pyapp.b", "pyapp.a", None),
            ("pyapp.a", "os", symbol),
            ("pyapp.c", "os.path", None),
        ]);
        let mut rule = ban("pyapp.b", "os.path", "module");
        let direct = judge_reply(rule.clone(), reply.clone(), &PYTHON_PART);
        rule["indirect"] = json!(true);
        let chained = judge_reply(rule, reply, &PYTHON_PART);
        if (direct.0.as_str(), chained.0.as_str()) != ("PASS", expected) {
            wrong.push(format!(
                "{symbol:?}: direct {direct:?}, indirect {chained:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_scope_rule_reads_the_imported_name_and_the_open_import() {
    for (target, symbol, expected) in [
        ("os", Some("path"), "FAIL"),
        ("os", None, "UNKNOWN"),
        ("os", Some("*"), "UNKNOWN"),
        ("os", Some("getcwd"), "PASS"),
        ("ossify", None, "PASS"),
    ] {
        let reply = reply_with(&[("pyapp.a", "os.path", None), ("pyapp.b", target, symbol)]);
        let judged = judge_reply(scope_rule("os.path", &["pyapp.a"]), reply, &PYTHON_PART);
        assert_eq!(judged.0, expected, "{target} {symbol:?}: {judged:?}");
    }
}

/// The imported name declares no library for `complete_external_scope`: `cloud` can be a function of
/// `google/__init__.py`. Each form keeps its verdict from before #3088.
#[test]
fn an_imported_name_declares_no_library_for_the_complete_scope() {
    let import = |symbol| ("pyapp.a", "google", symbol);
    for imports in [
        // `from google import cloud`, also with `as x`: the evidence states the same name.
        vec![import(Some("cloud"))],
        vec![import(Some("cloud")), import(Some("auth"))],
        vec![import(Some("auth"))],
        vec![import(Some("*"))],
        vec![import(None)],
    ] {
        let reply = reply_with(&imports);
        assert_eq!(complete_beside_google_cloud(reply), "FAIL", "{imports:?}");
    }
    let unresolved = StdPart {
        imports: "google",
        form: Form::Unresolved,
        ..PYTHON_PART
    };
    let reply = reply_of(&unresolved, Some("cloud"));
    assert_ne!(complete_beside_google_cloud(reply), "PASS");
    let whole = reply_with(&[("pyapp.a", "google.cloud", None)]);
    assert_eq!(complete_beside_google_cloud(whole), "PASS");
}

/// The word of `complete_external_scope` beside a rule that declares `google.cloud`.
fn complete_beside_google_cloud(reply: Reply) -> String {
    let rules = json!([
        scope_rule("google.cloud", &["pyapp"]),
        rule("ALL", "complete_external_scope", json!({"source": "pyapp"})),
    ]);
    judge_all(rules, "ALL", reply, &PYTHON_PART).0
}

/// The word of a rule on `name` without `ecosystem`. `native.a` is allowed and uses the crate
/// `inside`; the TypeScript module `other.a` imports `outside`.
fn rust_rule(name: &str, inside: &'static str, outside: &'static str, form: Form) -> String {
    let rust = StdPart {
        imports: inside,
        ..RUST_TEMPFILE
    };
    let typescript = StdPart {
        namespace: "other",
        imports: outside,
        form,
        ..NPM_PART
    };
    let rules = vec![scope_rule(name, &["native.a"])];
    judge_rules(rules, "SCOPE", node("py"), node("rs"), &[rust, typescript]).0
}

/// A rule without `ecosystem` can mean the library of each ecosystem that uses its name (owner, 24
/// December 2026, 20:45), also when its sources are Rust modules only.
#[test]
fn a_rust_rule_without_an_ecosystem_reads_the_typescript_uses_of_its_name() {
    use Form::{Builtin, External};
    let mut wrong = Vec::new();
    for (name, inside, outside, form, expected) in [
        ("events", "events", "node:events", Builtin, "FAIL"),
        ("events", "events", "events", Builtin, "FAIL"),
        ("events", "events", "events", External, "FAIL"),
        ("serdex", "serdex", "serdex", External, "FAIL"),
        // Only the TypeScript part uses the name: the rule names no Rust import.
        ("serdex", "serde", "serdex", External, "UNKNOWN"),
        // Control: another name.
        ("serde", "serde", "serdex", External, "PASS"),
        ("events", "events", "node:fs", Builtin, "PASS"),
    ] {
        let found = rust_rule(name, inside, outside, form);
        if found != expected {
            wrong.push(format!(
                "{name}: {inside} / {outside}: {found}, expected {expected}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The TypeScript import writes `events` and resolves to the package `alias`. At run time it can load
/// the built-in module, which the rule without `ecosystem` can mean.
#[test]
fn a_rust_rule_without_an_ecosystem_is_open_for_a_possible_typescript_use() {
    let rust = StdPart {
        imports: "events",
        ..RUST_TEMPFILE
    };
    let typescript = StdPart {
        namespace: "other",
        imports: "alias",
        ..NPM_PART
    };
    let mut reply = std_reply(&typescript);
    let names = crate::evidence_scope_tests::node_names("events");
    crate::evidence_scope_tests::state_names(&mut reply, "IMP-ext", None, &names);
    for (ecosystem, expected) in [(None, "UNKNOWN"), (Some("cargo"), "PASS")] {
        let mut scope = scope_rule("events", &["native.a"]);
        if let Some(ecosystem) = ecosystem {
            scope["ecosystem"] = json!(ecosystem);
        }
        let replies = vec![(std_reply(&rust), &rust), (reply.clone(), &typescript)];
        let judged = judge_replies(json!([scope]), "SCOPE", replies);
        assert_eq!(judged.0, expected, "{ecosystem:?}: {:?}", judged.1);
    }
}
