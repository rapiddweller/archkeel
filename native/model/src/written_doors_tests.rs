// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-2260 rule 12: an unresolved written site stays listed when the same rule has a violation.

use std::sync::Arc;

use archkeel_facts::door::{Binding, Configuration, Site, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::ids::{ModuleName, PackageName};

use super::Policy;
use crate::domain::Domain;
use crate::{Cause, Graph, Model, Producer, Reason, Settings};

const APP: &str = "shop.app.orders";
const STORE: &str = "shop.store.sqlite";

fn facts() -> Result<archkeel_facts::envelope::Facts, String> {
    crate::edges::tests::golden()
        .map(|reply| reply.facts)
        .ok_or("golden reply".to_owned())
}

fn contract() -> Result<archkeel_contract::Contract, Box<dyn std::error::Error>> {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../fixtures/F-architecture/architecture-contract.json"
    ))?;
    for component in value["components"].as_array_mut().ok_or("components")? {
        component
            .as_object_mut()
            .ok_or("component")?
            .remove("inside");
    }
    value["schema_version"] = serde_json::json!("3.21.0");
    let rules = value["rules"].as_array_mut().ok_or("rules")?;
    rules.extend([
        serde_json::json!({"id": "REQUIRES", "kind": "complete_requires",
            "rationale": "Require written grants.", "provenance": ["test"], "decided_by": "architect"}),
        serde_json::json!({"id": "MODULE-CYCLES", "kind": "no_component_cycles", "level": "module",
            "rationale": "Check observed cycles.", "provenance": ["test"], "decided_by": "architect"}),
    ]);
    match archkeel_contract::parse(value.to_string().as_bytes())? {
        archkeel_contract::ParsedContract::Complete(contract) => Ok(contract),
        _ => Err("complete contract".into()),
    }
}

fn cycle_site(source: &str, target: &str) -> Site {
    Site {
        source: source.to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-compiler".to_owned(),
        identity: None,
        used: Use::Entry {
            module: target.to_owned(),
            name: None,
            identity: target.to_owned(),
            prefix: false,
            origin: None,
        },
    }
}

#[test]
fn rust_cycles_require_doors_from_one_configuration() -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let mut facts = facts()?;
    for (file, module, package) in [(0, APP, "shop.app"), (1, STORE, "shop.store")] {
        facts.files[file].module = ModuleName::new(module);
        facts.files[file].package = PackageName::new(package);
    }
    let configuration = |sites| Configuration {
        sites,
        ..Configuration::default()
    };
    let mut analysis = facts.analysis_capabilities();
    analysis.written_sites_required = true;
    let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
        .with_producer(Producer::Trusted);
    for (configurations, expected) in [
        (
            vec![
                configuration(vec![cycle_site(APP, STORE)]),
                configuration(vec![cycle_site(STORE, APP)]),
            ],
            0,
        ),
        (
            vec![configuration(vec![
                cycle_site(APP, STORE),
                cycle_site(STORE, APP),
            ])],
            1,
        ),
    ] {
        facts.written_sites = Some(WrittenSites {
            complete: true,
            configurations,
            ..WrittenSites::default()
        });
        let graph = Graph::from_facts(
            &facts,
            analysis,
            settings.clone(),
            crate::TrojanHorses::default(),
            true,
        )
        .map_err(|reason| reason.to_string())?;
        assert_eq!(graph.imports().len(), 2);
        assert_eq!(
            graph
                .cycles()
                .iter()
                .filter(|cycle| cycle.level() == crate::Level::Module)
                .count(),
            expected,
        );
        let held = graph
            .module_rows()
            .find(|(_, module)| module.name() == STORE)
            .map(|(id, _)| id)
            .ok_or("store module")?;
        let graph = Arc::new(graph);
        let components = Model::components_of(&contract).map_err(|reason| reason.to_string())?;
        let model = Model::made(
            contract.clone(),
            components.clone(),
            Arc::clone(&graph),
            None,
            None,
            None,
        );
        assert_eq!(crate::cycles_of_components(&model).len(), expected);
        // Keep the claims and the imports fixed. Only the held modules change.
        let domain = Domain::new(
            vec![held],
            [STORE.to_owned()].into(),
            (vec!["shop.store".to_owned()], Vec::new()),
        );
        let mounted = Model::made(
            contract.clone(),
            components,
            graph,
            None,
            Some(domain),
            None,
        );
        assert!(model.module_owners().contains_key(APP));
        assert!(!mounted.module_owners().contains_key(APP));
        assert_eq!(
            mounted.module_owners().get(STORE),
            model.module_owners().get(STORE)
        );
        assert!(crate::cycles_of_components(&mounted).is_empty());
    }
    Ok(())
}

#[test]
fn a_rule_with_a_violation_still_lists_its_unresolved_written_site(
) -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let facts = facts()?;
    // `store` reaches into `app` and requires nothing from it: a violation. The held site is a call
    // that the compiler did not resolve.
    let violation = Site {
        source: STORE.to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-violation".to_owned(),
        identity: None,
        used: Use::Entry {
            module: APP.to_owned(),
            name: Some("x".to_owned()),
            identity: "id".to_owned(),
            prefix: false,
            origin: None,
        },
    };
    let held = Site {
        source: APP.to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-held".to_owned(),
        identity: None,
        used: Use::Unresolved(UnresolvedCause::ClosureCall),
    };
    let written = WrittenSites {
        platform_coverage: Vec::new(),
        complete: true,
        unavailable: None,
        configurations: vec![Configuration {
            name: "default".to_owned(),
            bindings: vec![Binding {
                module: APP.to_owned(),
                name: "x".to_owned(),
                identity: "id".to_owned(),
                exposed: true,
            }],
            sites: vec![violation, held],
        }],
    };
    let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
        .with_producer(Producer::Trusted);
    let graph = Graph::recorded(&facts, settings)
        .map_err(|reason| reason.to_string())?
        .with_written(&written);
    let model = Model::of(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
    let doors = model.graph().written_doors().ok_or("written doors")?;
    let permissions: Vec<_> = doors
        .crossings(&model, Policy::Requires)
        .iter()
        .map(|crossing| crossing.permission)
        .collect();
    assert_eq!(
        permissions
            .iter()
            .filter(|&&permission| permission == Some(false))
            .count(),
        1,
        "one crossing has evidence that it is outside the grant"
    );
    let sites: Vec<_> = doors
        .crossings(&model, Policy::Requires)
        .into_iter()
        .filter(|site| site.permission.is_none())
        .collect();
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].import.source_module(), APP);
    assert_eq!(sites[0].written_cause, Some(UnresolvedCause::ClosureCall));
    Ok(())
}

#[test]
fn repeated_configurations_keep_one_gap_per_site_and_cause(
) -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let facts = facts()?;
    let gap = |identity: Option<&str>, cause| Site {
        source: APP.to_owned(),
        evidence: "EVD-held".to_owned(),
        identity: identity.map(str::to_owned),
        target_kind: None,
        other_crate: false,
        used: Use::Unresolved(cause),
    };
    let sites = vec![
        gap(None, UnresolvedCause::ClosureCall),
        gap(None, UnresolvedCause::MissingCompilerBinding),
        gap(Some("owner:1"), UnresolvedCause::UnlocatedSpan),
        gap(Some("owner:2"), UnresolvedCause::UnlocatedSpan),
    ];
    let written = WrittenSites {
        complete: true,
        configurations: vec![
            Configuration {
                name: "default".to_owned(),
                sites: sites.clone(),
                ..Configuration::default()
            },
            Configuration {
                name: "all-features".to_owned(),
                sites,
                ..Configuration::default()
            },
        ],
        ..WrittenSites::default()
    };
    let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
        .with_producer(Producer::Trusted);
    let graph = Graph::recorded(&facts, settings)
        .map_err(|reason| reason.to_string())?
        .with_written(&written);
    let model = Model::of(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
    let doors = model.graph().written_doors().ok_or("written doors")?;
    let Err(Reason::NotComplete(Cause::WrittenSites(sites))) =
        super::unresolved_receipt(doors, |_| true)
    else {
        return Err("unresolved sites are not listed".into());
    };
    assert_eq!(sites.len(), 4);
    let ids: std::collections::BTreeSet<_> = sites
        .iter()
        .filter_map(|site| site.site_id.as_ref())
        .collect();
    assert_eq!(ids.len(), 2);
    Ok(())
}
