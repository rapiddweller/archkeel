// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! AD-2260 rule 12: an unresolved written site stays listed when the same rule has a violation.

use archkeel_contract::head_of;
use archkeel_facts::door::{Binding, Configuration, Site, UnresolvedCause, Use, WrittenSites};

use super::Policy;
use crate::direction_types::Judged;
use crate::gap_effects::tests::{contract, facts, APP, STORE};
use crate::{Cause, Graph, Model, Producer, Reason, Settings};

#[test]
fn a_rule_with_a_violation_still_lists_its_unresolved_written_site(
) -> Result<(), Box<dyn std::error::Error>> {
    let contract = contract()?;
    let facts = facts()?;
    // `store` reaches into `app` and requires nothing from it: a violation. The held site is a call
    // that the compiler did not resolve.
    let violation = Site {
        source: STORE.to_owned(),
        evidence: "EVD-violation".to_owned(),
        identity: None,
        used: Use::Entry {
            module: APP.to_owned(),
            name: Some("x".to_owned()),
            identity: "id".to_owned(),
            prefix: false,
        },
    };
    let held = Site {
        source: APP.to_owned(),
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
    let model = Model::of(&contract, graph).map_err(|refused| refused.1.to_string())?;
    let rule = contract
        .rules()
        .iter()
        .find(|rule| head_of(rule).id().as_text() == "REQUIRES")
        .ok_or("REQUIRES")?;
    let doors = model.graph().written_doors().ok_or("written doors")?;
    let judged: Vec<_> = doors
        .crossings(&model, Policy::Requires)
        .iter()
        .map(|crossing| crossing.judged)
        .collect();
    assert_eq!(
        judged.iter().filter(|j| **j == Judged::Fail).count(),
        1,
        "the rule has one violation"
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
