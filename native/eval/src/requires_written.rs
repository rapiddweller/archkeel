// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Requires decisions for compiler-written sites and their binding routes.

use std::collections::{BTreeSet, HashMap};

use archkeel_contract::{Component, MemberUse, Selector};
use archkeel_facts::door::Binding;
use archkeel_model::{
    owner_of, Cause, DoorInventory, Import, Model, OwnedImport, Reason, WrittenCrossing,
    WrittenRoute,
};

use crate::crossing::{has_grants, permits_written, publishes_nothing, Crossing};
use crate::violation::{Cited, Violation};

pub(super) fn check_uses(
    rule_id: &str,
    model: &Model,
    doors: &DoorInventory,
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    held_uses: &mut HashMap<String, &'static str>,
) {
    for site in doors.owned_sites(model) {
        let source = site.owned.source;
        let target = site.owned.target;
        if source.id() == target.id() {
            continue;
        }
        let Some(req) = source
            .requires()
            .iter()
            .flat_map(|list| list.iter())
            .find(|r| r.component() == target.label() && !r.uses().is_empty())
        else {
            continue;
        };
        match site.route {
            WrittenRoute::Operation { bindings, .. } => check_written_op(
                rule_id,
                site.owned.import,
                (source, target, req.uses(), req.through()),
                bindings,
                violations,
                holds,
                held_uses,
            ),
            WrittenRoute::Entry {
                module,
                name: Some(member),
                ..
            } => check_written_entry(
                rule_id,
                site.owned.import,
                (source, target, req.uses()),
                (module, member),
                violations,
            ),
            _ => {}
        }
    }
}

fn check_written_op(
    rule_id: &str,
    import: &Import,
    (source, target, uses, through): (&Component, &Component, &[MemberUse], &[Selector]),
    bindings: &[Binding],
    violations: &mut Vec<Violation>,
    holds: &mut Vec<Reason>,
    held_uses: &mut HashMap<String, &'static str>,
) {
    for used in uses {
        let Some(type_binding) = used.type_binding.as_deref() else {
            continue;
        };
        let type_qual = type_binding.replacen(':', ".", 1);
        let touches_type = bindings
            .iter()
            .any(|b| format!("{}:{}", b.module, b.name) == type_binding || b.module == type_qual)
            || import.symbol() == Some(used.type_name.as_str());
        if !touches_type {
            continue;
        }
        let members: Vec<&str> = bindings
            .iter()
            .filter(|b| b.module == type_qual)
            .map(|b| b.name.as_str())
            .collect();
        if members.is_empty() {
            let reason = "written site does not identify accessed member for grant.uses";
            holds.push(Cause::Receipt(reason).into());
            held_uses
                .entry(source.label().as_text().to_owned())
                .or_insert(reason);
            continue;
        }
        for member in members {
            let allowed = used.members.iter().any(|u| u == member)
                || through
                    .iter()
                    .any(|p| p.as_text() == format!("{type_qual}:{member}"));
            if !allowed {
                violations.push(written_use_violation(
                    rule_id,
                    import,
                    source,
                    target,
                    format!("uses:{}.{member}", used.type_name),
                ));
            }
        }
    }
}

fn check_written_entry(
    rule_id: &str,
    import: &Import,
    (source, target, uses): (&Component, &Component, &[MemberUse]),
    (module, member): (&str, &str),
    violations: &mut Vec<Violation>,
) {
    for used in uses {
        let Some(type_binding) = used.type_binding.as_deref() else {
            continue;
        };
        let type_qual = type_binding.replacen(':', ".", 1);
        if module == type_qual && !used.members.iter().any(|m| m == member) {
            violations.push(written_use_violation(
                rule_id,
                import,
                source,
                target,
                format!("uses:{}.{member}", used.type_name),
            ));
        }
    }
}

fn written_use_violation(
    rule_id: &str,
    import: &Import,
    source: &Component,
    target: &Component,
    symbol: String,
) -> Violation {
    let (vid, rule, cited) = Cited::of(rule_id, import);
    Violation::Unrequired {
        id: vid,
        rule,
        cited,
        source_component: source.label().as_text().to_owned(),
        target_component: target.label().as_text().to_owned(),
        has_grant: true,
        symbol: Some(symbol),
    }
}

pub(super) fn grant<'m>(
    model: &'m Model,
    crossing: &Crossing<'m>,
) -> Option<(&'m Component, Option<String>, bool)> {
    let (source, target) = (crossing.source, crossing.target);
    let (module, symbol) = (crossing.import.target_module(), crossing.import.symbol());
    if let Some((op, u)) = crate::requires::find_req_match(source, target, |port| {
        crate::crossing::port_matches(port, module, symbol, true).or_else(|| {
            symbol
                .is_none()
                .then(|| port.split_once(':').is_some_and(|(m, _)| m == module))
        })
    })
    .or_else(|| {
        crate::crossing::published_names(target, module).find_map(|pub_name| {
            crate::requires::find_req_match(source, target, |p| {
                crate::crossing::port_matches(p, module, Some(pub_name), true)
            })
        })
    }) {
        return Some((target, op, u));
    }
    let doors = model
        .graph()
        .evidence_all()
        .into_iter()
        .filter_map(|g| g.written_doors());
    for door_inv in doors {
        for site in door_inv.owned_sites(model) {
            if site.owned.import.id() != crossing.import.id() {
                continue;
            }
            if let Some(found) = site_route_grant(model, source, target, module, site.route) {
                return Some(found);
            }
        }
    }
    None
}

fn binding_req_match<'m>(
    caller: &'m Component,
    publisher: &'m Component,
    module: &str,
    binding: &Binding,
) -> Option<(&'m Component, Option<String>, bool)> {
    if !permits_written(
        caller,
        publisher,
        module,
        Some(&binding.name),
        false,
        binding.exposed,
    ) {
        return None;
    }
    crate::requires::find_req_match(caller, publisher, |port| {
        if !binding.exposed && !port.contains(':') {
            return Some(false);
        }
        crate::crossing::port_matches(port, module, Some(&binding.name), true)
    })
    .map(|(op, u)| (publisher, op, u))
}

fn site_route_grant<'m>(
    model: &'m Model,
    caller: &'m Component,
    provider: &'m Component,
    module: &str,
    route: WrittenRoute<'_>,
) -> Option<(&'m Component, Option<String>, bool)> {
    match route {
        WrittenRoute::Operation {
            facade, bindings, ..
        } => {
            let matches_wanted = |binding: &&Binding| match facade {
                Some(facade) if bindings.iter().any(|b| b.module == facade) => {
                    binding.module == facade
                }
                _ => binding.module == module,
            };
            bindings.iter().filter(matches_wanted).find_map(|binding| {
                let publisher =
                    owner_of(model, &binding.module).and_then(|id| model.component_by_id(id))?;
                binding_req_match(caller, publisher, &binding.module, binding)
            })
        }
        WrittenRoute::Implementation(bindings) => bindings
            .iter()
            .filter(|binding| binding.module == module)
            .find_map(|binding| binding_req_match(caller, provider, module, binding)),
        _ => None,
    }
}

pub(super) fn crossings<'m>(model: &'m Model, doors: &'m DoorInventory) -> Vec<Crossing<'m>> {
    let mut seen = BTreeSet::new();
    doors
        .owned_sites(model)
        .filter_map(|site| crossing(model, site))
        .filter(|site| seen.insert((site.import.id(), site.permission, site.written_cause)))
        .collect()
}

fn crossing<'m>(model: &Model, site: WrittenCrossing<'m>) -> Option<Crossing<'m>> {
    let OwnedImport {
        import,
        source,
        target,
    } = site.owned;
    if source == target && !matches!(site.route, WrittenRoute::Unresolved(_)) {
        return None;
    }
    let (permission, written_cause) = match site.route {
        WrittenRoute::Entry {
            module,
            name,
            prefix,
            resolved,
            exposed,
        } => (
            (resolved || publishes_nothing(target))
                .then(|| permits_written(source, target, module, name, prefix, exposed)),
            None,
        ),
        WrittenRoute::Implementation(bindings) => (
            Some(implementation(
                source,
                target,
                import.target_module(),
                bindings,
            )),
            None,
        ),
        WrittenRoute::Operation {
            facade,
            bindings,
            through_impl,
        } => (
            if through_impl
                && facade.is_none()
                && implementation(source, target, import.target_module(), bindings)
            {
                Some(true)
            } else {
                operation(
                    model,
                    source,
                    target,
                    import.target_module(),
                    facade,
                    bindings,
                )
            },
            None,
        ),
        WrittenRoute::Unresolved(cause) => (None, Some(cause)),
    };
    Some(Crossing {
        import,
        source,
        target,
        permission,
        written_cause,
        from_written_doors: true,
    })
}

fn implementation(
    caller: &Component,
    provider: &Component,
    module: &str,
    bindings: &[Binding],
) -> bool {
    permits_written(caller, provider, module, None, false, false)
        || bindings.iter().any(|binding| {
            binding.module == module
                && permits_written(
                    caller,
                    provider,
                    module,
                    Some(&binding.name),
                    false,
                    binding.exposed,
                )
        })
}

fn operation(
    model: &Model,
    caller: &Component,
    provider: &Component,
    module: &str,
    facade: Option<&str>,
    bindings: &[Binding],
) -> Option<bool> {
    let allowed = |binding: &Binding| {
        let publisher = owner_of(model, &binding.module).and_then(|id| model.component_by_id(id));
        publisher.is_some_and(|publisher| {
            permits_written(
                caller,
                publisher,
                &binding.module,
                Some(&binding.name),
                false,
                binding.exposed,
            )
        })
    };
    if let Some(facade) = facade {
        owner_of(model, facade)?;
        let at_facade = |binding: &&Binding| binding.module == facade;
        // A facade that binds none of the owner's names did not publish the owner (a returned `impl
        // Trait`, or a type that the facade does not re-export): the route is known, and the owner's
        // own module decides with its own grant. A binding elsewhere (an unrelated re-export) lends none.
        let wanted = |binding: &&Binding| {
            if bindings.iter().any(|b| b.module == facade) {
                at_facade(binding)
            } else {
                binding.module == module
            }
        };
        return Some(bindings.iter().filter(wanted).any(allowed));
    }
    if bindings
        .iter()
        .filter(|binding| binding.module == module)
        .any(allowed)
    {
        return Some(true);
    }
    if bindings.iter().any(allowed) {
        return None;
    }
    if bindings.is_empty() && !publishes_nothing(provider) && has_grants(caller) {
        None
    } else {
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use archkeel_contract::testing::{node, tree};
    use archkeel_facts::door::{Binding, Site, Use};
    use archkeel_facts::envelope::Profile;
    use archkeel_model::{Graph, Model, Needs, Producer, Settings};
    use serde_json::json;

    use crate::decide::AccessVerdict;
    use crate::evidence_scope_tests::{base_reply, evidence_for, CONTRACT_PATH};
    use crate::rule_kind_tests::rule;

    fn eval_facade_written_op() -> Vec<crate::Outcome> {
        let mut root = node("sys");
        root["rules"] = json!([rule("REQ", "complete_requires", json!({}))]);
        let mut facade = node("facade");
        facade["provides"] = json!([{
            "id": "api",
            "operations": [{"name": "ping", "binding": "native.facade:ping"}]
        }]);
        let mut consumer = node("consumer");
        consumer["requires"] = json!([{
            "component": "facade",
            "rationale": "Call facade ping.",
            "through": ["api.ping"]
        }]);
        let root_bytes = root.to_string().into_bytes();
        let built = tree(&[
            ("", root),
            ("crates/provider", node("provider")),
            ("crates/facade", facade),
            ("crates/consumer", consumer),
        ])
        .expect("tree");

        let mut reply = base_reply(
            Profile::Rust,
            "crates",
            &[
                (
                    "FILE-p",
                    "crates/provider/lib.rs",
                    "native.provider",
                    "native",
                ),
                ("FILE-f", "crates/facade/lib.rs", "native.facade", "native"),
                (
                    "FILE-c",
                    "crates/consumer/lib.rs",
                    "native.consumer",
                    "native",
                ),
            ],
        );
        reply
            .facts
            .evidence
            .push(evidence_for("EVD-op", "crates/consumer/lib.rs"));
        let cfg = &mut reply
            .facts
            .written_sites
            .as_mut()
            .expect("written")
            .configurations[0];
        cfg.bindings = vec![Binding {
            module: "native.facade".to_owned(),
            name: "ping".to_owned(),
            identity: "ID-ping".to_owned(),
            exposed: true,
        }];
        cfg.sites = vec![Site {
            source: "native.consumer".to_owned(),
            target_kind: None,
            other_crate: false,
            evidence: "EVD-op".to_owned(),
            identity: None,
            used: Use::Operation {
                module: Some("native.provider".to_owned()),
                facade: Some("native.facade".to_owned()),
                name: "ping".to_owned(),
                owner: Some("ID-ping".to_owned()),
                callable: "HASH-call".to_owned(),
                nominal: true,
                implementation: None,
            },
        }];
        let ingested = archkeel_store::ingest_typed(reply).expect("rust reply ingests");
        let settings = Settings::new(
            "native".to_owned(),
            Profile::Rust.as_str().to_owned(),
            Vec::new(),
        )
        .with_roots(vec!["crates".to_owned()])
        .with_producer(Producer::Trusted)
        .with_contract_source(CONTRACT_PATH, &root_bytes);
        let graph = Graph::derive_for(&ingested, settings, &Needs::default(), Default::default())
            .expect("graph");
        let model = Model::of_directories(built.comparison(), graph, None)
            .map_err(|r| r.1)
            .expect("model");
        crate::evaluate(&model, None)
    }

    #[test]
    fn facade_written_operation_emits_covered_access_decision_for_facade_grant() {
        let outcomes = eval_facade_written_op();
        let decisions = outcomes
            .iter()
            .find(|o| o.rule() == "REQ")
            .map_or(&[][..], |o| o.access_decisions());
        let covered: Vec<_> = decisions
            .iter()
            .filter(|d| d.verdict == AccessVerdict::Covered)
            .collect();
        assert_eq!(covered.len(), 1, "decisions: {decisions:?}");
        assert_eq!(
            covered[0].contract_declaration.as_deref(),
            Some("component:consumer#requires.facade")
        );
        assert_eq!(covered[0].granted_operation.as_deref(), Some("api.ping"));
    }
}
