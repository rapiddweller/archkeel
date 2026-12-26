// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! The direction kinds of slice S5 (AD-380) over the frozen H-typescript reply.
//!
//! Each test changes the contract or the reply and checks the verdict, the reason and the
//! violations of one rule. Each doubt source of a direction kind has a test where exactly that
//! doubt turns PASS into UNKNOWN.

use crate::Verdict;
use archkeel_model::{Cause, Part, Reason, Settings, Unsupported};
use serde_json::{json, Value};

use crate::tests::{contract, reply, shop_settings};
use crate::{evaluate, Outcome, Violation};

/// The contract file of H-typescript as the shell names it.
pub(crate) const CONTRACT_PATH: &str = ".archkeel.json";

/// The shop settings with the source of the contract (its root node) after `change`.
pub(crate) fn sourced(change: impl FnOnce(&mut Vec<(&'static str, Value)>)) -> Settings {
    let nodes = crate::tests::shop_nodes(change);
    shop_settings().with_contract_source(CONTRACT_PATH, nodes[0].1.to_string().as_bytes())
}

/// The verdict word, the reason and the violation ids of one rule.
pub(crate) type Seen = (String, Option<Reason>, Vec<String>);

/// The outcome of `rule` after the changes. With `source`, the settings carry the source of
/// the changed contract (its path and bytes).
pub(crate) fn seen(
    rule: &str,
    contract_change: impl FnOnce(&mut Vec<(&'static str, Value)>) + Clone,
    reply_change: impl FnOnce(&mut Value),
    source: bool,
) -> Option<Seen> {
    let settings = if source {
        sourced(contract_change.clone())
    } else {
        shop_settings()
    };
    seen_with(settings, rule, contract_change, reply_change)
}

/// The same run for settings with no scan roots: no rule that reads the roots can state its coverage.
pub(crate) fn seen_unrooted(
    rule: &str,
    contract_change: impl FnOnce(&mut Vec<(&'static str, Value)>),
    reply_change: impl FnOnce(&mut Value),
) -> Option<Seen> {
    seen_with(
        crate::tests::unrooted_settings(),
        rule,
        contract_change,
        reply_change,
    )
}

fn seen_with(
    settings: Settings,
    rule: &str,
    contract_change: impl FnOnce(&mut Vec<(&'static str, Value)>),
    reply_change: impl FnOnce(&mut Value),
) -> Option<Seen> {
    let contract = contract(contract_change)?;
    let reply = reply(reply_change)?;
    let model = crate::tests::derive_model(&contract, &reply, settings).ok()?;
    let outcomes = evaluate(&model, None);
    let outcome = outcomes.iter().find(|o| o.rule() == rule)?;
    Some(word_of(outcome))
}

fn word_of(outcome: &Outcome) -> Seen {
    let ids = outcome.violations().iter().map(describe).collect();
    let decision = outcome.decision();
    let word = match decision.verdict() {
        Verdict::Pass(_) => "PASS",
        Verdict::Fail => "FAIL",
        Verdict::Unknown => "UNKNOWN",
    };
    (word.to_owned(), decision.reason().cloned(), ids)
}

fn describe(violation: &Violation) -> String {
    match violation {
        Violation::Forbidden { cited, .. }
        | Violation::Peer { cited, .. }
        | Violation::Unrequired { cited, .. }
        | Violation::PrivateImport { cited, .. } => {
            format!("{} -> {}", cited.source_module, cited.target_module)
        }
        Violation::OuterLayer(layered) => {
            format!(
                "{} -> {}",
                layered.source_component, layered.target_component
            )
        }
        other => other.id().to_owned(),
    }
}

/// The settings without a contract source.
pub(crate) const PLAIN: bool = false;
/// The settings with the source of the contract.
pub(crate) const SOURCED: bool = true;

pub(crate) fn unchanged<T>(_: &mut T) {}

/// Point import `index` of `facts.imports` at the module of `file`, and set its type-only flag.
/// The typed target is the local target of that file.
pub(crate) fn point(
    index: usize,
    module: &'static str,
    file: &'static str,
    type_only: bool,
) -> impl FnOnce(&mut Value) + Clone {
    move |value: &mut Value| {
        let id = value["facts"]["imports"][index]["import_id"].clone();
        value["facts"]["imports"][index] = json!({"declaration_file": null, "file": file,
            "import_id": id.clone(), "kind": "local", "module": module, "runtime_file": file});
        let package = module.rsplit_once('.').map_or("", |(head, _)| head);
        for record in records(value).iter_mut().filter(|r| r["id"] == id) {
            record["data"]["target_module"] = json!(module);
            record["data"]["target_package"] = json!(package);
            record["data"]["under_type_checking"] = json!(type_only);
            record["data"]["type_only"] = json!(type_only);
            let source = record["data"]["source_module"].clone();
            let mut subjects = vec![source.as_str().unwrap_or("").to_owned(), module.to_owned()];
            subjects.sort();
            record["subjects"] = json!(subjects);
        }
    }
}

/// The module and the file of `data.local`, `data.remote` and `main`.
pub(crate) const LOCAL: (&str, &str) = ("shop.src.data.local_x2e_ts", "src/data/local.ts");
pub(crate) const REMOTE: (&str, &str) = ("shop.src.data.remote_x2e_ts", "src/data/remote.ts");
pub(crate) const MAIN: (&str, &str) = ("shop.src.main_x2e_ts", "src/main.ts");

/// The import records of the reply.
pub(crate) fn records(value: &mut Value) -> &mut Vec<Value> {
    let index = value["facts"]["sections"]
        .as_array()
        .and_then(|sections| sections.iter().position(|s| s["name"] == "imports"))
        .unwrap_or(0);
    let section = &mut value["facts"]["sections"][index]["records"];
    if !section.is_array() {
        *section = json!([]);
    }
    section.as_array_mut().unwrap()
}

/// The imports of `facts.imports` by index (H-typescript): 0 `data.local -> domain.repository`,
/// 1 `data.remote -> domain.repository`, 2 `domain.index -> domain.order`, 3 `domain.index ->
/// domain.repository` (a type-only re-export), 7 `presentation.page -> domain.index`.
pub(crate) const PAGE_IMPORT: usize = 7;

pub(crate) fn rule(contract: &mut [(&'static str, Value)], id: &str) -> Option<usize> {
    contract[0].1["rules"]
        .as_array()?
        .iter()
        .position(|rule| rule["id"] == id)
}

pub(crate) fn set_rule(
    id: &'static str,
    field: &'static str,
    value: Value,
) -> impl FnOnce(&mut Vec<(&'static str, Value)>) + Clone {
    move |contract: &mut Vec<(&'static str, Value)>| {
        if let Some(index) = rule(contract, id) {
            contract[0].1["rules"][index][field] = value;
        }
    }
}

pub(crate) fn both<T>(
    first: impl FnOnce(&mut T) + Clone,
    second: impl FnOnce(&mut T) + Clone,
) -> impl FnOnce(&mut T) + Clone {
    move |value: &mut T| {
        first(value);
        second(value);
    }
}

pub(crate) fn not_complete(cause: Cause) -> Option<Reason> {
    Some(Reason::NotComplete(cause))
}

pub(crate) fn unread(part: Part) -> Option<Reason> {
    Some(Reason::Unsupported(Unsupported::ScopeProof(part)))
}

fn pass() -> Seen {
    ("PASS".to_owned(), None, Vec::new())
}

#[test]
fn a_clean_run_passes_the_forbidden_and_the_sibling_rule() {
    for id in ["DOMAIN-NO-DATA", "DATA-PEERS"] {
        assert_eq!(seen(id, unchanged, unchanged, PLAIN), Some(pass()), "{id}");
    }
}

const OPEN_RULE: &str = "DOMAIN-NO-DATA";
const OPEN_SOURCE: &str = "shop.src.presentation.page_x2e_ts";
const OPEN_TARGET: &str = "shop.src.domain.repository_x2e_ts";

const LINKED: &str = "shop.src.domain.repository_x2e_ts.Repository.find";

fn open_rule() -> impl FnOnce(&mut Vec<(&'static str, Value)>) + Clone {
    both(
        set_rule(OPEN_RULE, "source", json!(OPEN_SOURCE)),
        set_rule(OPEN_RULE, "target", json!(OPEN_TARGET)),
    )
}

fn rows<'a>(reply: &'a mut Value, name: &str) -> &'a mut Vec<Value> {
    let sections = reply["facts"]["sections"].as_array_mut().unwrap();
    let section = sections.iter_mut().find(|row| row["name"] == name).unwrap();
    section["records"].as_array_mut().unwrap()
}

/// Leave the call `expression` open under `name`, with the link `targets` of a resolver.
fn open_call(
    expression: &'static str,
    name: &'static str,
    targets: &'static [&'static str],
) -> impl Fn(&mut Value) + Clone {
    move |reply: &mut Value| {
        let mut calls = rows(reply, "calls").iter_mut();
        let call = calls
            .find(|row| row["data"]["expression"] == expression)
            .unwrap();
        call["data"]["open_name"] = json!(name);
        call["data"]["targets"] = json!(targets);
        call["data"]["candidate_count"] = json!(targets.len());
        call["data"]["status"] = json!(["unresolved", "resolved"][targets.len()]);
        call["data"]["reason"] = json!(targets.first().map(|name| format!("linked to {name}")));
    }
}

fn open_hold(site: &str, why: &str) -> Seen {
    let (place, name, evidence) = match site {
        "load" => ("src/presentation/page.ts:7", "load", "EVD-8747d4c5a1206a41"),
        _ => ("src/presentation/page.ts:7", "map", "EVD-6313ebf9c481031d"),
    };
    let text = format!(
        "{place}: written call {name} can reach {OPEN_TARGET} without a written import: \
         {why} ({evidence})"
    );
    let cause = Cause::InputHold(archkeel_facts::reason::GapKind::ScopeProof, text);
    ("UNKNOWN".to_owned(), not_complete(cause), Vec::new())
}

#[test]
fn an_open_call_holds_a_dependency_on_the_module_that_declares_the_name() {
    let run = |reply: &dyn Fn(&mut Value)| seen(OPEN_RULE, open_rule(), reply, PLAIN);
    let map = open_call("(await repository.load()).map", "map", &[]);
    assert_eq!(run(&unchanged), Some(pass()));
    assert_eq!(run(&map), Some(pass()));
    let load = open_call("repository.load", "load", &[]);
    assert_eq!(run(&load), Some(open_hold("load", "no static target")));

    let macro_declaration = |reply: &mut Value| {
        map(reply);
        let declarations = rows(reply, "symbols");
        let mut declaration = declarations
            .iter()
            .find(|record| record["kind"] == "method" && record["data"]["name"] == "load")
            .unwrap()
            .clone();
        let visibility = declaration["data"]["visibility_detail"].clone();
        declaration["id"] = json!("TSDEF-0000000000000001");
        declaration["kind"] = json!("macro");
        declaration["data"] = json!({
            "module": OPEN_TARGET,
            "name": "map",
            "parent": null,
            "qualified_name": format!("{OPEN_TARGET}.map"),
            "source_binding_unique": true,
            "symbol_category": "macro",
            "visibility_detail": visibility,
        });
        declaration["subjects"] = json!([format!("{OPEN_TARGET}.map")]);
        declarations.push(declaration);
    };
    let held = open_hold("map", "no static target");
    assert_eq!(run(&macro_declaration), Some(held));
}

#[test]
fn a_linked_call_holds_only_the_rule_that_forbids_the_linked_module() {
    let run = |reply: &dyn Fn(&mut Value)| seen(OPEN_RULE, open_rule(), reply, PLAIN);
    // The link decides, not the name: `map` is no declaration of the module, `load` is one.
    let linked = open_call("(await repository.load()).map", "map", &[LINKED]);
    let held = open_hold("map", &format!("linked to {LINKED}"));
    assert_eq!(run(&linked), Some(held));
    let elsewhere = open_call(
        "repository.load",
        "load",
        &["shop.src.domain.index_x2e_ts.load"],
    );
    assert_eq!(run(&elsewhere), Some(pass()));
}

#[test]
fn a_forbidden_import_fails_also_with_an_open_call() {
    let direct = point(PAGE_IMPORT, OPEN_TARGET, "src/domain/repository.ts", false);
    let load = open_call("repository.load", "load", &[]);
    let edge = vec![format!("{OPEN_SOURCE} -> {OPEN_TARGET}")];
    assert_eq!(
        seen(OPEN_RULE, open_rule(), both(direct, load), PLAIN),
        Some(("FAIL".to_owned(), None, edge))
    );
}

#[test]
fn a_forbidden_import_fails_also_when_it_is_a_type_only_re_export() {
    // Import 3 is a type-only re-export of `domain.index`; import 2 is a value import.
    let reply = both(
        point(3, LOCAL.0, LOCAL.1, true),
        point(2, LOCAL.0, LOCAL.1, false),
    );
    let found = seen("DOMAIN-NO-DATA", unchanged, reply.clone(), PLAIN);
    let edge = "shop.src.domain.index_x2e_ts -> shop.src.data.local_x2e_ts".to_owned();
    assert_eq!(
        found,
        Some(("FAIL".to_owned(), None, vec![edge.clone(), edge.clone()]))
    );
    // Without type-only imports the rule sees the value import only.
    let value_only = set_rule("DOMAIN-NO-DATA", "include_type_checking", json!(false));
    let found = seen("DOMAIN-NO-DATA", value_only, reply, PLAIN);
    assert_eq!(found, Some(("FAIL".to_owned(), None, vec![edge])));
}

#[test]
fn a_rule_that_leaves_out_type_only_imports_passes_a_type_only_import() {
    let value_only = set_rule("DOMAIN-NO-DATA", "include_type_checking", json!(false));
    let reply = point(3, LOCAL.0, LOCAL.1, true);
    assert_eq!(
        seen("DOMAIN-NO-DATA", value_only, reply, PLAIN),
        Some(pass())
    );
}

#[test]
fn an_allowed_source_is_an_exact_module_not_a_prefix() {
    let reply = point(2, LOCAL.0, LOCAL.1, false);
    let exact = set_rule(
        "DOMAIN-NO-DATA",
        "allowed_sources",
        json!(["shop.src.domain.index_x2e_ts"]),
    );
    assert_eq!(
        seen("DOMAIN-NO-DATA", exact, reply.clone(), PLAIN),
        Some(pass())
    );
    let prefix = set_rule(
        "DOMAIN-NO-DATA",
        "allowed_sources",
        json!(["shop.src.domain"]),
    );
    let found = seen("DOMAIN-NO-DATA", prefix, reply, PLAIN).map(|s| s.0);
    assert_eq!(found.as_deref(), Some("FAIL"));
}

#[test]
fn a_symbol_rule_leaves_an_import_with_unknown_names_undecided() {
    // `presentation.page` imports `domain.index` (type-only, names unknown): the rule cannot
    // tell whether it uses `Order`.
    let symbol = |c: &mut Vec<(&'static str, Value)>| {
        if let Some(rules) = c[0].1["rules"].as_array_mut() {
            rules.push(json!({"id": "SYMBOL", "kind": "forbidden_dependency",
                "rationale": "r", "provenance": ["p"], "decided_by": "architect",
                "source": "shop.src.presentation", "target": "shop.src.domain",
                "target_symbol": "Order", "include_type_checking": true, "allowed_sources": []}));
        }
    };
    let found = seen("SYMBOL", symbol, unchanged, PLAIN);
    assert_eq!(
        found,
        Some((
            "UNKNOWN".to_owned(),
            not_complete(Cause::Undecided(1)),
            Vec::new()
        ))
    );
    // The same rule leaves type-only imports out: no position is undecided, and the profile
    // limit of a symbol selector names the part that the core cannot read.
    let value_only = both(
        symbol,
        set_rule("SYMBOL", "include_type_checking", json!(false)),
    );
    let found = seen("SYMBOL", value_only, unchanged, PLAIN).map(|s| s.1);
    assert_eq!(found, Some(unread(Part::ProfileLimit("SYMBOL".to_owned()))));
}

#[test]
fn the_matcher_judges_a_named_symbol_as_fail_and_another_known_name_as_pass() {
    let symbol = |target: &'static str| {
        move |c: &mut Vec<(&'static str, Value)>| {
            if let Some(rules) = c[0].1["rules"].as_array_mut() {
                rules.push(json!({"id": "SYMBOL", "kind": "forbidden_dependency",
                    "rationale": "r", "provenance": ["p"], "decided_by": "architect",
                    "source": "shop.src", "target": "shop.src.data",
                    "target_symbol": target, "include_type_checking": true,
                    "allowed_sources": []}));
            }
        }
    };
    // `main` imports `data.local` by the known name `local`.
    for (target, violations) in [("local", 1), ("other", 0)] {
        let (Some(own), Some(reply)) = (contract(symbol(target)), reply(unchanged)) else {
            return assert_eq!("the inputs load", "");
        };
        let Ok(model) = crate::tests::derive_model(&own, &reply, shop_settings()) else {
            return assert_eq!("the model derives", "");
        };
        let Some(archkeel_contract::Rule::ForbiddenDependency(rule)) = own.rules().last() else {
            return assert_eq!("the rule loads", "");
        };
        let (found, _, _) = crate::direction::forbidden("SYMBOL", rule, &model);
        assert_eq!(found.len(), violations, "{target}");
    }
}

#[test]
fn supported_profile_does_not_remove_the_per_import_symbol_check() {
    use archkeel_facts::envelope::{LimitSupport, ProfileLimits};
    let source = "shop.src.presentation.page_x2e_ts";
    let target = "shop.src.domain.index_x2e_ts";
    let own = contract(|contract| {
        contract[0].1["rules"].as_array_mut().unwrap().push(json!({
            "id": "SYMBOL", "kind": "forbidden_dependency",
            "rationale": "r", "provenance": ["p"], "decided_by": "architect",
            "source": source, "target": target, "target_symbol": "Order",
            "include_type_checking": true
        }));
    })
    .unwrap();
    let archkeel_contract::Rule::ForbiddenDependency(rule) = own.rules().last().unwrap() else {
        return assert_eq!("expected a forbidden dependency rule", "");
    };
    for known in [true, false] {
        let reply = crate::tests::reply_or_refusal(|value| {
            let import = records(value)
                .iter_mut()
                .find(|row| row["data"]["source_module"] == source)
                .unwrap();
            import["data"]["symbol"] = Value::Null;
            import["data"]["symbols_known"] = json!(known);
        })
        .expect("record the profile and import evidence");
        let mut reply = reply.reply().clone();
        reply.facts.profile_limits = Some(ProfileLimits {
            dependency_symbols: LimitSupport::Supported,
            interface_boundary: LimitSupport::Supported,
            publication_surface: LimitSupport::Unsupported,
        });
        let reply = archkeel_admission::ingest_typed(reply).unwrap();
        let model = crate::tests::derive_model(&own, &reply, shop_settings()).unwrap();
        let matches = crate::dependency_match::named_imports(&model, rule);
        assert_eq!(
            matches.iter().filter(|(_, named)| named.is_none()).count(),
            usize::from(!known)
        );
    }
}

#[test]
fn incomplete_routes_and_unread_names_both_hold_a_forbidden_symbol_rule() {
    let rule = json!({
        "id": "SYMBOL", "kind": "forbidden_dependency", "rationale": "r",
        "provenance": ["p"], "decided_by": "architect",
        "source": "shop.src", "target": "shop.src.domain", "target_symbol": "Order",
        "include_type_checking": true,
    });
    let contract = contract(|contract| contract[0].1["rules"] = json!([rule])).unwrap();
    for (extra_route, proven) in [(false, false), (false, true), (true, true)] {
        let reply = crate::tests::reply_or_refusal(|value| {
            let imports = records(value);
            let sets = [crate::gap_scope_tests::PAGE, LOCAL.0];
            imports.retain(|row| {
                let source = row["data"]["source_module"].as_str().unwrap();
                sets.contains(&source)
                    || (extra_route && source == REMOTE.0)
                    || (proven && source == crate::tree_tests::REPO)
            });
            imports
                .iter_mut()
                .for_each(|row| open_route_or_name(&mut row["data"]));
            let ids: Vec<_> = imports.iter().map(|row| row["id"].clone()).collect();
            value["facts"]["imports"]
                .as_array_mut()
                .unwrap()
                .retain(|target| ids.contains(&target["import_id"]));
        })
        .expect("validated bound imports");
        let model = crate::tests::derive_model(&contract, &reply, shop_settings()).unwrap();
        let outcomes = evaluate(&model, None);
        let outcome = &outcomes[0];
        let holds = outcome.result().holds();
        assert!(holds.contains(&Cause::Undecided(1).into()), "{holds:?}");
        let mut routes = holds.iter().filter_map(|hold| match hold {
            Reason::NotComplete(Cause::ItemRoute(route)) => Some(route.as_ref()),
            _ => None,
        });
        for source in [crate::gap_scope_tests::PAGE]
            .into_iter()
            .chain(extra_route.then_some(REMOTE.0))
        {
            let route = routes
                .find(|route| route.source == source)
                .expect("route hold for selected import");
            let import = model
                .graph()
                .imports()
                .iter()
                .find(|import| import.source_module() == source)
                .unwrap();
            assert_eq!(route.evidence, import.evidence());
        }
        assert_eq!(outcome.violations().len(), usize::from(proven));
        assert_eq!(
            outcome.result().conformity(),
            if proven {
                crate::Conformity::Fail
            } else {
                crate::Conformity::Unknown
            }
        );
    }
}

#[test]
fn a_peer_import_fails_the_sibling_rule_and_a_type_only_peer_does_not() {
    // Import 0 is `data.local -> domain.repository`; point it at `data.remote`.
    let peer = point(0, REMOTE.0, REMOTE.1, true);
    let found = seen("DATA-PEERS", unchanged, peer.clone(), PLAIN);
    let edge = "shop.src.data.local_x2e_ts -> shop.src.data.remote_x2e_ts".to_owned();
    assert_eq!(found, Some(("FAIL".to_owned(), None, vec![edge])));
    // A rule that leaves out type-only imports does not see it.
    let value_only = set_rule("DATA-PEERS", "include_type_checking", json!(false));
    assert_eq!(seen("DATA-PEERS", value_only, peer, PLAIN), Some(pass()));
}

#[test]
fn a_self_edge_inside_one_member_is_no_peer_import() {
    // `data.* -> domain.repository` crosses two members; `domain.index -> domain.order` and
    // `domain.repository -> domain.order` stay inside one member.
    let members = set_rule(
        "DATA-PEERS",
        "members",
        json!(["shop.src.data", "shop.src.domain"]),
    );
    let mut found = seen("DATA-PEERS", members, unchanged, PLAIN)
        .map(|s| s.2)
        .unwrap_or_default();
    found.sort();
    let expected = vec![
        "shop.src.data.local_x2e_ts -> shop.src.domain.repository_x2e_ts".to_owned(),
        "shop.src.data.remote_x2e_ts -> shop.src.domain.repository_x2e_ts".to_owned(),
    ];
    assert_eq!(found, expected);
}

/// The page and the remote route lose route completeness; the local import loses its name.
fn open_route_or_name(data: &mut Value) {
    match data["source_module"].as_str().unwrap() {
        source if [crate::gap_scope_tests::PAGE, REMOTE.0].contains(&source) => {
            data["route_complete"] = json!(false);
        }
        source if source == LOCAL.0 => {
            data["symbol"] = Value::Null;
            data["symbols_known"] = json!(false);
        }
        _ => {}
    }
}
