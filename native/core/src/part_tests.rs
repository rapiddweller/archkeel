// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{ParsedContract, Rule};
use serde_json::{json, Value};

use super::{place as place_with, Part, Placement};

/// The placement of a rule in a contract that declares no external dependency.
fn place(rule: &Rule, parts: &[Part]) -> Placement {
    place_with(rule, parts, false)
}

fn parts() -> Vec<Part> {
    let part = |id: &str, dir: &str, namespace: &str| Part {
        id: id.to_owned(),
        dir: dir.to_owned(),
        namespace: namespace.to_owned(),
    };
    vec![
        part("shell", "src/archkeel", "archkeel"),
        part("core", "native", "native"),
        part("studio", "studio", "studio"),
        part("browser", "native/report/assets", "browser"),
    ]
}

/// One rule, parsed by the contract reader: the placement reads the typed rule, never the JSON.
fn rule(kind: &str, fields: Value) -> Rule {
    let mut item = json!({"id": "R", "kind": kind, "rationale": "Keep it.", "provenance": ["docs/a.md"], "decided_by": "architect"});
    for (key, value) in fields.as_object().into_iter().flatten() {
        item[key] = value.clone();
    }
    let contract = json!({
        "schema_version": "3.26.0",
        "components": [{"id": "A", "label": "a", "packages": ["archkeel"], "responsibilities": ["Do it."],
            "forbidden_responsibilities": [], "provenance": ["docs/a.md"]}],
        "rules": [item]
    });
    let rule = match archkeel_contract::parse(contract.to_string().as_bytes()) {
        Ok(ParsedContract::Complete(contract)) => contract.rules().first().cloned(),
        _ => None,
    };
    rule.expect("the rule parses")
}

fn depends(source: &str, target: &str) -> Rule {
    rule(
        "forbidden_dependency",
        json!({"source": source, "target": target, "include_type_checking": true}),
    )
}

#[test]
fn a_rule_inside_one_namespace_is_judged_by_that_part() {
    assert_eq!(
        place(&depends("archkeel.cli", "archkeel.render"), &parts()),
        Placement::Part(0)
    );
    assert_eq!(
        place(
            &rule("complete_assignment", json!({"source": "native"})),
            &parts()
        ),
        Placement::Part(1)
    );
    assert_eq!(
        place(
            &rule(
                "forbidden_construct",
                json!({"source": "studio.app", "constructs": ["eval"]})
            ),
            &parts()
        ),
        Placement::Part(2)
    );
    let members = json!({"members": ["native.archkeel_wire.stream", "native.archkeel_wire.typed"]});
    assert_eq!(
        place(&rule("sibling_isolation", members), &parts()),
        Placement::Part(1)
    );
}

#[test]
fn a_rule_that_crosses_a_part_is_judged_on_the_joined_frame() {
    assert_eq!(
        place(&depends("archkeel.cli", "native.archkeel_core"), &parts()),
        Placement::Joined
    );
    let members = json!({"members": ["native.archkeel_wire", "studio.app"]});
    assert_eq!(
        place(&rule("sibling_isolation", members), &parts()),
        Placement::Joined
    );
    let scope = json!({"dependency": "serde", "allowed_sources": ["native.a", "studio.b"]});
    assert_eq!(
        place(&rule("external_dependency_scope", scope), &parts()),
        Placement::Joined
    );
}

#[test]
fn a_rule_with_no_subject_of_its_own_is_judged_once_on_the_joined_frame() {
    for kind in [
        "complete_requires",
        "no_component_cycles",
        "interface_boundary",
    ] {
        assert_eq!(
            place(&rule(kind, json!({})), &parts()),
            Placement::Joined,
            "{kind}"
        );
    }
    assert_eq!(
        place(
            &rule("layer_order", json!({"layers": ["Core", "Edge"]})),
            &parts()
        ),
        Placement::Joined
    );
}

#[test]
fn a_file_size_rule_belongs_to_the_deepest_part_directory_that_holds_its_files() {
    let size = |glob: &str| {
        rule(
            "file_size",
            json!({"source": {"include": [glob]}, "max_lines": 500}),
        )
    };
    assert_eq!(
        place(&size("src/archkeel/**"), &parts()),
        Placement::Part(0)
    );
    // A glob that also reaches the nested part is joined: judged on part of its domain, it would be wrong.
    assert_eq!(place(&size("native/**/*.rs"), &parts()), Placement::Joined);
    assert_eq!(
        place(&size("native/*/src/*.rs"), &parts()),
        Placement::Part(1)
    );
    assert_eq!(place(&size("native/*.rs"), &parts()), Placement::Part(1));
    // Two globs of one rule in two parts: joined. A glob in no part: refused.
    let two = rule(
        "file_size",
        json!({"source": {"include": ["src/archkeel/**", "studio/**"]}, "max_lines": 500}),
    );
    assert_eq!(place(&two, &parts()), Placement::Joined);
    assert_eq!(
        place(&size("native/report/assets/**"), &parts()),
        Placement::Part(3)
    );
}

#[test]
fn a_rule_that_no_part_owns_is_refused_by_the_subject_and_never_dropped() {
    // A rule that is not refused gives an empty text, and the `contains` below fails.
    let refused = |rule: Rule| match place(&rule, &parts()) {
        Placement::Refused(why) => why,
        _ => String::new(),
    };
    assert!(refused(rule("complete_assignment", json!({"source": "unknown"}))).contains("unknown"));
    assert!(refused(depends("archkeel.cli", "elsewhere.x")).contains("elsewhere.x"));
    let size = rule(
        "file_size",
        json!({"source": {"include": ["docs/**"]}, "max_lines": 500}),
    );
    assert!(refused(size).contains("docs/**"));
}

#[test]
fn a_namespace_matches_at_a_dot_only() {
    // `nativeX` is not below `native`.
    assert!(matches!(
        place(&depends("nativeX.a", "nativeX.b"), &parts()),
        Placement::Refused(_)
    ));
}

// --- the parts of a tree ----------------------------------------------------------------------------

use std::collections::BTreeMap;

use archkeel_contract::policy::{ReadFailure, TreeReader};

#[derive(Default)]
struct Repo(BTreeMap<String, Vec<u8>>);

impl TreeReader for Repo {
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
        Ok(self.0.get(path).cloned())
    }

    fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let found: std::collections::BTreeSet<String> = self
            .0
            .keys()
            .filter_map(|file| file.strip_suffix("/.archkeel.json"))
            .filter_map(|path| path.strip_prefix(&prefix))
            .filter_map(|rest| rest.split('/').next())
            .map(|name| format!("{prefix}{name}"))
            .collect();
        Ok(found.into_iter().collect())
    }
}

fn node(id: &str) -> Value {
    json!({"schema": "archkeel-contract-6", "id": id, "responsibilities": ["Own its directory."]})
}

fn toml(namespace: &str) -> Vec<u8> {
    format!("[scan]\nroots = [\".\"]\nnamespace = \"{namespace}\"\ncontract = \".archkeel.json\"\n")
        .into_bytes()
}

/// A system of two parts, `alpha` (namespace `a`) and `beta` (`b`), and a documentation component with no
/// configuration. The root holds the rules: one for each part, a cross-part one and one with no subject.
fn system(rules: Vec<Value>) -> Repo {
    let rule = |id: &str, kind: &str, fields: Value| {
        let mut item = json!({"id": id, "kind": kind, "rationale": "Keep it.", "provenance": ["docs/a.md"], "decided_by": "architect"});
        for (key, value) in fields.as_object().into_iter().flatten() {
            item[key] = value.clone();
        }
        item
    };
    let mut root = node("system");
    root["rules"] = json!(if rules.is_empty() {
        vec![
            rule("IN-ALPHA", "complete_assignment", json!({"source": "a"})),
            rule("IN-BETA", "complete_assignment", json!({"source": "b"})),
            rule(
                "ACROSS",
                "forbidden_dependency",
                json!({"source": "a", "target": "b", "include_type_checking": true}),
            ),
            rule("NO-SUBJECT", "complete_requires", json!({})),
        ]
    } else {
        rules
            .iter()
            .map(|r| {
                rule(
                    r["id"].as_str().unwrap(),
                    r["kind"].as_str().unwrap(),
                    r.clone(),
                )
            })
            .collect()
    });
    let mut repo = Repo::default();
    for (dir, value) in [
        ("", root),
        ("alpha", node("alpha")),
        ("beta", node("beta")),
        ("docs", node("docs")),
    ] {
        let file = if dir.is_empty() {
            ".archkeel.json".to_owned()
        } else {
            format!("{dir}/.archkeel.json")
        };
        repo.0.insert(file, value.to_string().into_bytes());
    }
    repo.0.insert("alpha/archkeel.toml".to_owned(), toml("a"));
    repo.0.insert("beta/archkeel.toml".to_owned(), toml("b"));
    repo
}

fn rule_ids(usable: &crate::contract::Usable) -> Vec<String> {
    usable
        .root
        .rules()
        .iter()
        .map(|rule| archkeel_contract::head_of(rule).id().as_text().to_owned())
        .collect()
}

fn component_ids(usable: &crate::contract::Usable) -> Vec<String> {
    usable
        .root
        .components()
        .iter()
        .map(|c| c.id().as_text().to_owned())
        .collect()
}

fn withheld_ids(usable: &crate::contract::Usable) -> Vec<String> {
    usable.withheld.iter().map(|(id, _)| id.clone()).collect()
}

#[test]
fn a_part_judges_its_own_rules_and_withholds_the_joined_ones_by_name() {
    let repo = system(Vec::new());
    let alpha = crate::contract::directory_tree(&repo, "alpha").unwrap();
    assert_eq!(component_ids(&alpha), ["alpha"]);
    // Its own rule is judged. The cross-part rule and the rule with no subject are named, never judged here.
    assert_eq!(rule_ids(&alpha), ["IN-ALPHA"]);
    let mut held = withheld_ids(&alpha);
    held.sort();
    assert_eq!(held, ["ACROSS", "NO-SUBJECT"]);
    assert!(alpha
        .withheld
        .iter()
        .all(|(_, why)| why.contains("system frame, not by this part")));
    let beta = crate::contract::directory_tree(&repo, "beta").unwrap();
    assert_eq!(rule_ids(&beta), ["IN-BETA"]);
}

#[test]
fn every_rule_is_judged_by_a_part_or_named_as_withheld_and_none_is_lost() {
    let repo = system(Vec::new());
    let mut seen: Vec<String> = Vec::new();
    for dir in ["alpha", "beta"] {
        let usable = crate::contract::directory_tree(&repo, dir).unwrap();
        seen.extend(rule_ids(&usable));
        seen.extend(withheld_ids(&usable));
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen, ["ACROSS", "IN-ALPHA", "IN-BETA", "NO-SUBJECT"]);
}

#[test]
fn a_configuration_in_a_directory_that_is_no_part_is_refused_by_name() {
    let repo = system(Vec::new());
    for dir in ["docs", "nowhere"] {
        let why = crate::contract::directory_tree(&repo, dir).err().unwrap();
        assert!(
            why.contains(&format!("in {dir} belongs to no part")),
            "{why}"
        );
    }
}

#[test]
fn a_rule_that_no_part_owns_refuses_the_scan_of_every_part_by_its_id() {
    let repo = system(vec![
        json!({"id": "LOST", "kind": "complete_assignment", "source": "nowhere"}),
    ]);
    for dir in ["alpha", "beta"] {
        let why = crate::contract::directory_tree(&repo, dir).err().unwrap();
        assert!(
            why.contains("the rule LOST has no place") && why.contains("nowhere"),
            "{why}"
        );
    }
}

#[test]
fn a_configuration_in_the_repository_root_reads_the_whole_tree() {
    let repo = system(Vec::new());
    let whole = crate::contract::directory_tree(&repo, "").unwrap();
    assert_eq!(component_ids(&whole).len(), 4);
    assert_eq!(
        rule_ids(&whole).len(),
        4,
        "a configuration in the root judges every rule"
    );
    assert!(whole.withheld.is_empty());
}

#[test]
fn a_part_nested_in_another_part_takes_its_own_directory_out_of_the_part_around_it() {
    let mut repo = system(Vec::new());
    repo.0.insert(
        "alpha/inner/.archkeel.json".to_owned(),
        node("inner").to_string().into_bytes(),
    );
    repo.0
        .insert("alpha/inner/archkeel.toml".to_owned(), toml("ai"));
    repo.0.insert(
        "alpha/plain/.archkeel.json".to_owned(),
        node("plain").to_string().into_bytes(),
    );
    let alpha = crate::contract::directory_tree(&repo, "alpha").unwrap();
    // `plain` has no configuration: it belongs to `alpha`. `inner` is a part of its own.
    assert_eq!(component_ids(&alpha), ["alpha", "plain"]);
    assert_eq!(
        component_ids(&crate::contract::directory_tree(&repo, "alpha/inner").unwrap()),
        ["inner"]
    );
}

// --- the closed placement table: the soundness cases of the review of #2520 ---------------------------------

/// Codex P1: an external dependency scope is checked on EVERY selected module, not only on the allowed sources:
/// an import outside the allowed part must stay subject to the rule. It is never a rule of the allowed part.
#[test]
fn an_external_dependency_scope_is_joined_even_when_one_part_is_allowed() {
    let scope = json!({"dependency": "serde", "allowed_sources": ["native.a", "native.b"]});
    assert_eq!(
        place(&rule("external_dependency_scope", scope), &parts()),
        Placement::Joined
    );
}

/// Codex P2: an empty namespace is valid for a Python part and holds every module. A selector that no longer
/// namespace holds belongs to it; a selector that a longer namespace holds belongs to that part.
#[test]
fn an_empty_namespace_holds_every_module_that_no_longer_namespace_holds() {
    let mut with_python = parts();
    with_python.push(Part {
        id: "py".to_owned(),
        dir: "py".to_owned(),
        namespace: String::new(),
    });
    let at = with_python.len() - 1;
    let assign = |source: &str| rule("complete_assignment", json!({"source": source}));
    assert_eq!(place(&assign("shop"), &with_python), Placement::Part(at));
    assert_eq!(
        place(&assign("studio.app"), &with_python),
        Placement::Part(2),
        "the longer namespace owns it"
    );
    let alone = [Part {
        id: "py".to_owned(),
        dir: String::new(),
        namespace: String::new(),
    }];
    assert_eq!(place(&assign("shop"), &alone), Placement::Part(0));
}

/// Codex P1: a selector spans every part whose namespace lies below it. Parts `shop` and `shop.beta`: the selector
/// `shop` also holds the modules of `shop.beta`; `shop.beta.x` belongs to beta alone.
#[test]
fn a_selector_that_holds_a_descendant_part_is_joined() {
    let nested = vec![
        Part {
            id: "shop".to_owned(),
            dir: "shop".to_owned(),
            namespace: "shop".to_owned(),
        },
        Part {
            id: "beta".to_owned(),
            dir: "beta".to_owned(),
            namespace: "shop.beta".to_owned(),
        },
    ];
    let construct = |source: &str| {
        rule(
            "forbidden_construct",
            json!({"source": source, "constructs": ["eval"]}),
        )
    };
    assert_eq!(place(&construct("shop"), &nested), Placement::Joined);
    assert_eq!(
        place(&construct("shop.beta.x"), &nested),
        Placement::Part(1)
    );
    assert_eq!(place(&construct("shop.core"), &nested), Placement::Part(0));
    assert_eq!(
        place(&depends("shop", "shop.beta"), &nested),
        Placement::Joined
    );
}

/// Codex P2: the completeness check of external dependencies reads the declarations of the contract. While a
/// declaration exists, the completeness rule is judged where every declaration is: on the joined frame.
#[test]
fn a_completeness_rule_is_joined_while_declarations_exist() {
    let complete = rule("complete_external_scope", json!({"source": "native"}));
    assert_eq!(place_with(&complete, &parts(), false), Placement::Part(1));
    assert_eq!(place_with(&complete, &parts(), true), Placement::Joined);
}

/// Codex P2 on trees: the completeness rule and the declarations that it reads are both withheld from the part, so
/// no part reports a declared import as undeclared.
#[test]
fn a_part_withholds_a_completeness_rule_together_with_the_declarations_it_reads() {
    let repo = system(vec![
        json!({"id": "COMPLETE", "kind": "complete_external_scope", "source": "a"}),
        json!({"id": "DECL", "kind": "external_dependency_scope", "dependency": "serde", "allowed_sources": ["a.x", "b.y"]}),
    ]);
    let alpha = crate::contract::directory_tree(&repo, "alpha").unwrap();
    assert!(rule_ids(&alpha).is_empty());
    let mut held = withheld_ids(&alpha);
    held.sort();
    assert_eq!(held, ["COMPLETE", "DECL"]);
}
