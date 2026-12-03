// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-2260 rule 12: an unresolved written site stays listed when the same rule has a violation.

use archkeel_contract::head_of;
use archkeel_facts::door::{Binding, Configuration, Site, UnresolvedCause, Use, WrittenSites};
use archkeel_facts::ids::{ModuleName, PackageName};

use super::Policy;
use crate::gap_effects::tests::{contract, facts, APP, STORE};
use crate::{Cause, Graph, Model, Producer, Reason, Settings};

#[test]
fn rust_cycles_require_doors_from_one_configuration() -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let mut facts = facts()?;
    for (file, module, package) in [(0, APP, "shop.app"), (1, STORE, "shop.store")] {
        facts.files[file].module = ModuleName::new(module);
        facts.files[file].package = PackageName::new(package);
    }
    let site = |source: &str, target: &str| Site {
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
    };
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
                configuration(vec![site(APP, STORE)]),
                configuration(vec![site(STORE, APP)]),
            ],
            0,
        ),
        (
            vec![configuration(vec![site(APP, STORE), site(STORE, APP)])],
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
        let model = Model::of(&contract, graph, None).map_err(|refused| refused.1.to_string())?;
        assert_eq!(crate::cycles_of_components(&model).len(), expected);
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
    let rule = contract
        .rules()
        .iter()
        .find(|rule| head_of(rule).id().as_text() == "REQUIRES")
        .ok_or("REQUIRES")?;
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
    let Some(Reason::NotComplete(Cause::WrittenSites(sites))) = model.written_site_holds(rule)
    else {
        return Err("the unresolved site is not listed".into());
    };
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].source, APP);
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
    for id in ["MODULE-CYCLES", "REQUIRES"] {
        let rule = contract
            .rules()
            .iter()
            .find(|rule| head_of(rule).id().as_text() == id)
            .ok_or(id)?;
        let Some(Reason::NotComplete(Cause::WrittenSites(sites))) = model.written_site_holds(rule)
        else {
            return Err("unresolved sites are not listed".into());
        };
        assert_eq!(sites.len(), 4, "{id}");
        let ids: std::collections::BTreeSet<_> = sites
            .iter()
            .filter_map(|site| site.site_id.as_ref())
            .collect();
        assert_eq!(ids.len(), 2, "{id}");
    }
    Ok(())
}
