// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-2260 rule 12: an unresolved written site stays listed when the same rule has a violation.

use archkeel_facts::door::{Binding, Configuration, Site, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::ids::{ModuleName, PackageName};

use super::{route, WrittenRoute};
use crate::{Graph, Model, Producer, Settings};

const APP: &str = "shop.app.orders";
const STORE: &str = "shop.store.sqlite";

#[test]
fn field_without_an_owner_binding_is_unresolved() {
    let field = Use::Operation {
        module: Some(STORE.to_owned()),
        facade: None,
        name: "Account".to_owned(),
        owner: Some("account-type".to_owned()),
        callable: "balance-field".to_owned(),
        member: Some("balance".to_owned()),
        field: true,
        field_public: Some(true),
        nominal: false,
        implementation: None,
    };

    assert!(matches!(
        route(&field, STORE, &[], crate::ids::id_of(0), |_| None, &|_| {
            true
        }),
        Some(WrittenRoute::Unresolved(
            UnresolvedCause::UnresolvedOperation
        ))
    ));
}

fn facts() -> Result<archkeel_facts::envelope::Facts, String> {
    crate::edges::tests::golden()
        .map(|reply| reply.facts)
        .ok_or("golden reply".to_owned())
}

fn contract() -> Result<archkeel_contract::Contract, Box<dyn std::error::Error>> {
    archkeel_contract::testing::architecture_fixture_contract(&[
        serde_json::json!({"id": "REQUIRES", "kind": "complete_requires"}),
        serde_json::json!({"id": "MODULE-CYCLES", "kind": "no_component_cycles", "level": "module"}),
    ])
}

/// The first two files become the modules `APP` and `STORE` below the directories of their components: the
/// directory decides the owner (v6), so a module needs a file below the directory of its component.
fn place(facts: &mut archkeel_facts::envelope::Facts) {
    for (file, module, path) in [
        (0, APP, "shop/app/orders.py"),
        (1, STORE, "shop/store/sqlite.py"),
    ] {
        facts.files[file].module = ModuleName::new(module);
        facts.files[file].rel_path = path.to_owned();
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
            member: None,
            prefix: false,
            origin: None,
        },
    }
}

#[test]
fn rust_cycles_require_doors_from_one_configuration() -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let mut facts = facts()?;
    place(&mut facts);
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
    let settings = Settings::new(
        "shop".to_owned(),
        Some(facts.analysis_capabilities()),
        vec![],
    )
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
        let model = Model::of_directories(&contract, graph, None)
            .map_err(|refused| refused.1.to_string())?;
        assert_eq!(crate::cycles_of_components(&model).len(), expected);
    }
    Ok(())
}

#[test]
fn a_rule_with_a_violation_still_lists_its_unresolved_written_site(
) -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let mut facts = facts()?;
    place(&mut facts);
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
            member: None,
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
                original_identity: None,
                reexport_definition: None,
                module: APP.to_owned(),
                name: "x".to_owned(),
                identity: "id".to_owned(),
                exposed: true,
            }],
            sites: vec![violation, held],
        }],
    };
    let settings = Settings::new(
        "shop".to_owned(),
        Some(facts.analysis_capabilities()),
        vec![],
    )
    .with_producer(Producer::Trusted);
    let graph = Graph::recorded(&facts, settings)
        .map_err(|reason| reason.to_string())?
        .with_written(&written);
    let model =
        Model::of_directories(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
    let doors = model.graph().written_doors().ok_or("written doors")?;
    let sites: Vec<_> = doors.owned_sites(&model).collect();
    assert_eq!(
        sites
            .iter()
            .filter(|site| matches!(site.route, WrittenRoute::Entry { resolved: true, .. }))
            .count(),
        1,
        "one crossing has a bound entry"
    );
    let sites: Vec<_> = sites
        .into_iter()
        .filter(|site| matches!(site.route, WrittenRoute::Unresolved(_)))
        .collect();
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].owned.import.source_module(), APP);
    assert!(matches!(
        sites[0].route,
        WrittenRoute::Unresolved(UnresolvedCause::ClosureCall)
    ));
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
    let mut sites = vec![
        gap(None, UnresolvedCause::BoundCallback),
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
                sites: {
                    sites[0].used = Use::Unresolved(UnresolvedCause::GenericOrVirtual);
                    sites
                },
                ..Configuration::default()
            },
        ],
        ..WrittenSites::default()
    };
    let settings = Settings::new(
        "shop".to_owned(),
        Some(facts.analysis_capabilities()),
        vec![],
    )
    .with_producer(Producer::Trusted);
    let graph = Graph::recorded(&facts, settings)
        .map_err(|reason| reason.to_string())?
        .with_written(&written);
    let model =
        Model::of_directories(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
    let doors = model.graph().written_doors().ok_or("written doors")?;
    let sites: Vec<_> = doors.unresolved().collect();
    assert_eq!(sites.len(), 5);
    assert!(sites
        .iter()
        .any(|(cause, _)| *cause == UnresolvedCause::GenericOrVirtual));
    assert!(!sites
        .iter()
        .any(|(cause, _)| *cause == UnresolvedCause::BoundCallback));
    let ids: std::collections::BTreeSet<_> = sites
        .iter()
        .filter(|(cause, _)| *cause == UnresolvedCause::UnlocatedSpan)
        .map(|(_, site)| site.id())
        .collect();
    assert_eq!(ids.len(), 2);
    Ok(())
}
