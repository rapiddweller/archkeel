// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The per-kind evidence matrix over the FLAT contract of H-typescript: components with declared packages (`app`,
//! `presentation`, `data`, `domain`). The TypeScript reply states every import and every owner, so no unrelated hold
//! masks the coverage: each case reaches PASS or FAIL at the full roots. Each case asserts the verdict and the exact
//! hold text of rule `R`.

use serde_json::{json, Value};

use crate::rule_kind_tests::rule;
// hold masks the coverage: each case reaches PASS or FAIL at the full roots.

use crate::rule_kind_tests::{with_import, LOCAL, REMOTE, REPO};

/// The text of the common coverage hold (`receipts::covered`) and of the cycle receipt, which has its own.
const DOMAIN_OUTSIDE: &str = "a component domain lies outside the scan roots";
const CYCLE_OUTSIDE: &str = "a component lies outside the scan roots";

/// The word and the holds of rule `R` over the flat contract with exactly `rules`, the scan roots `roots` (the reply
/// keeps only the files below them) and, when given, one more import `(from, to)`.
fn flat(
    rules: &[Value],
    change: fn(&mut Vec<(&'static str, Value)>),
    roots: &str,
    edge: Option<(&str, &str)>,
) -> (String, Vec<String>) {
    use crate::tests::{contract, reply, shop_settings};
    let rules = rules.to_vec();
    let mut source = String::new();
    let Some(contract) = contract(|value| {
        value[0].1["rules"] = json!(rules);
        change(value);
        source = value[0].1.to_string();
    }) else {
        return ("CONTRACT".to_owned(), Vec::new());
    };
    let Some(reply) = reply(|value| {
        if roots != "src" {
            crate::directory_tree_tests::narrowed(value, roots);
        }
        if let Some((from, to)) = edge {
            with_import(value, from, to);
        }
    }) else {
        return ("REPLY".to_owned(), Vec::new());
    };
    let settings = shop_settings()
        .with_roots(roots.split(',').map(str::to_owned).collect())
        .with_contract_source(".archkeel.json", source.as_bytes());
    let Ok(model) = archkeel_model::Model::derive(&contract, &reply, settings) else {
        return ("MODEL".to_owned(), Vec::new());
    };
    let outcomes = crate::evaluate(&model, None);
    let holds = outcomes
        .iter()
        .find(|outcome| outcome.rule() == "R")
        .map(|outcome| {
            outcome
                .result()
                .holds()
                .iter()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    (crate::tree_tests::verdict(&outcomes, "R").0, holds)
}

struct Row {
    kind: &'static str,
    /// Rules that reach PASS at the full roots, and rules that reach FAIL (with `edge` when the violation is an import).
    pass: Vec<Value>,
    fail: Vec<Value>,
    /// The change of the contract that each of the two sides needs (a layer, a package, a requirement).
    pass_change: fn(&mut Vec<(&'static str, Value)>),
    fail_change: fn(&mut Vec<(&'static str, Value)>),
    edge: Option<(&'static str, &'static str)>,
    /// The roots that keep the subject of the rule in the evidence and put `presentation` and `app` outside.
    irrelevant: &'static str,
    /// The roots that put a component of the rule's subject outside the evidence.
    relevant: &'static str,
    /// The hold text of the missing component, and whether the kind states a narrower need than the whole contract.
    reason: &'static str,
    exact: bool,
}

fn one(kind: &str, fields: Value) -> Vec<Value> {
    vec![rule("R", kind, fields)]
}

/// A row with no change of the contract on either side.
fn row(
    kind: &'static str,
    (pass, fail): (Vec<Value>, Vec<Value>),
    edge: Option<(&'static str, &'static str)>,
    (irrelevant, relevant): (&'static str, &'static str),
    exact: bool,
) -> Row {
    Row {
        kind,
        pass,
        fail,
        pass_change: keep,
        fail_change: keep,
        edge,
        irrelevant,
        relevant,
        reason: if kind == "no_component_cycles" {
            CYCLE_OUTSIDE
        } else {
            DOMAIN_OUTSIDE
        },
        exact,
    }
}

const BOTH: &str = "src/data,src/domain";

/// Kinds with an exact need: the components that claim the packages of the rule.
fn exact_rows() -> Vec<Row> {
    let scope = |from: &str| {
        rule(
            "SCOPE",
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": [from]}),
        )
    };
    let members = json!({"members": [LOCAL_NAME, REMOTE_NAME]});
    let forbid = json!({"source": "shop.src.domain", "target": "shop.src.data", "include_type_checking": true});
    let layout = |children: &[&str]| json!({"root": "shop.src.data", "allowed_children": children});
    let declared = vec![
        rule(
            "R",
            "complete_external_scope",
            json!({"source": "shop.src.data"}),
        ),
        scope("shop.src.data"),
    ];
    let both = |kind, fields: Value| (one(kind, fields.clone()), one(kind, fields));
    vec![
        row(
            "sibling_isolation",
            both("sibling_isolation", members),
            Some((LOCAL, REMOTE)),
            (BOTH, "src/domain"),
            true,
        ),
        row(
            "forbidden_dependency",
            both("forbidden_dependency", forbid),
            Some((REPO, LOCAL)),
            (BOTH, "src/domain"),
            true,
        ),
        row(
            "root_layout",
            (
                one("root_layout", layout(&[LOCAL_NAME, REMOTE_NAME])),
                one("root_layout", layout(&[LOCAL_NAME])),
            ),
            None,
            (BOTH, "src/domain"),
            true,
        ),
        row(
            "complete_external_scope",
            // No declaration of `@shop/transport`: the import of `data` is undeclared.
            (
                declared,
                one(
                    "complete_external_scope",
                    json!({"source": "shop.src.data"}),
                ),
            ),
            None,
            (BOTH, "src/domain"),
            true,
        ),
        Row {
            fail_change: data_owns_only_local,
            ..row(
                "complete_assignment",
                both("complete_assignment", json!({"source": "shop.src.data"})),
                None,
                (BOTH, "src/domain"),
                true,
            )
        },
    ]
}

/// Kinds that need the whole contract: a cycle, an importer, a layer edge or a requirement can be in any component.
fn whole_rows() -> Vec<Row> {
    let dependency = |from: &str| {
        one(
            "external_dependency_scope",
            json!({"dependency": "@shop/transport", "allowed_sources": [from]}),
        )
    };
    let order = |layers: [&str; 4]| one("layer_order", json!({"layers": layers}));
    vec![
        row(
            "external_dependency_scope",
            (dependency("shop.src.data"), dependency("shop.src.domain")),
            None,
            (BOTH, BOTH),
            false,
        ),
        row(
            "no_component_cycles",
            (
                one("no_component_cycles", json!({})),
                one("no_component_cycles", json!({})),
            ),
            Some((REPO, LOCAL)),
            (BOTH, BOTH),
            false,
        ),
        Row {
            pass_change: layered,
            fail_change: layered,
            ..row(
                "layer_order",
                (
                    order(["domain", "data", "presentation", "app"]),
                    order(["app", "presentation", "data", "domain"]),
                ),
                None,
                (BOTH, BOTH),
                false,
            )
        },
        Row {
            fail_change: data_requires_nothing,
            ..row(
                "complete_requires",
                (
                    one("complete_requires", json!({})),
                    one("complete_requires", json!({})),
                ),
                None,
                (BOTH, BOTH),
                false,
            )
        },
    ]
}

fn rows() -> Vec<Row> {
    let mut all = exact_rows();
    all.extend(whole_rows());
    all
}

fn keep<T>(_: &mut T) {}

fn component<'a>(nodes: &'a mut [(&'static str, Value)], label: &str) -> &'a mut Value {
    crate::tests::node_of(nodes, label).expect("the component of the fixture")
}

/// `remote` has no owner: `complete_assignment` over `shop.src.data` fails.
fn data_owns_only_local(value: &mut Vec<(&'static str, Value)>) {
    component(value, "data")["modules"] = json!([LOCAL_NAME]);
}

fn data_requires_nothing(value: &mut Vec<(&'static str, Value)>) {
    component(value, "data")["requires"] = json!([]);
}

/// One layer for each component, named like it, from `domain` (inner) to `app` (outer).
fn layered(value: &mut Vec<(&'static str, Value)>) {
    for label in ["domain", "data", "presentation", "app"] {
        component(value, label)["layer"] = json!(label);
    }
}

const LOCAL_NAME: &str = "shop.src.data.local_x2e_ts";
const REMOTE_NAME: &str = "shop.src.data.remote_x2e_ts";

fn has(holds: &[String], reason: &str) -> bool {
    holds.iter().any(|hold| hold.contains(reason))
}

#[test]
fn the_flat_matrix_states_what_each_kind_needs() {
    let mut failures = Vec::new();
    let mut check =
        |label: String, got: (String, Vec<String>), want: &str, hold: Option<(&str, bool)>| {
            let (word, holds) = got;
            let named = hold.is_none_or(|(reason, present)| has(&holds, reason) == present);
            if word != want || !named {
                failures.push(format!("{label}: {word} (want {want}), holds {holds:?}"));
            }
        };
    for row in rows() {
        let kind = row.kind;
        // 1. complete PASS and 2. complete FAIL at the full roots.
        check(
            format!("{kind} complete PASS"),
            flat(&row.pass, row.pass_change, "src", None),
            "PASS",
            Some((row.reason, false)),
        );
        check(
            format!("{kind} complete FAIL"),
            flat(&row.fail, row.fail_change, "src", row.edge),
            "FAIL",
            Some((row.reason, false)),
        );
        // 3. irrelevant missing evidence: PASS where the need is exact, the named hold where it is the whole contract.
        let want = if row.exact { "PASS" } else { "UNKNOWN" };
        check(
            format!("{kind} irrelevant missing"),
            flat(&row.pass, row.pass_change, row.irrelevant, None),
            want,
            Some((row.reason, !row.exact)),
        );
        // 4. relevant missing evidence: UNKNOWN with the exact hold.
        check(
            format!("{kind} relevant missing"),
            flat(&row.pass, row.pass_change, row.relevant, None),
            "UNKNOWN",
            Some((row.reason, true)),
        );
        // 5. a proven violation inside the evidence stays FAIL; the hold is visible exactly when the need is not met.
        check(
            format!("{kind} FAIL in irrelevant evidence"),
            flat(&row.fail, row.fail_change, row.irrelevant, row.edge),
            "FAIL",
            Some((row.reason, !row.exact)),
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A proven violation stays FAIL when a relevant component is outside the evidence, and the hold stays visible: the
/// members of the rule are `local`, `remote` (in the evidence, with the violating import) and `presentation` (outside).
#[test]
fn a_proven_violation_stays_fail_beside_the_hold_of_a_missing_relevant_component() {
    let rules = vec![rule(
        "R",
        "sibling_isolation",
        json!({"members": [LOCAL_NAME, REMOTE_NAME, "shop.src.presentation"]}),
    )];
    let (word, holds) = flat(&rules, keep, "src/data,src/domain", Some((LOCAL, REMOTE)));
    assert_eq!(word, "FAIL", "{holds:?}");
    assert!(has(&holds, DOMAIN_OUTSIDE), "{holds:?}");
}
