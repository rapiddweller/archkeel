// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_facade_requires_one_public_declaration_in_every_build() {
    use archkeel_facts::door::Configuration;
    use archkeel_facts::ids::FactId;

    let item = Binding {
        module: "app.api".into(),
        name: "Published".into(),
        exposed: true,
        identity: "nominal".into(),
        original_identity: Some("alias".into()),
        reexport_definition: Some(Ok(FactId::new("declaration".to_owned()))),
    };
    let read = |second: Vec<Binding>, complete| {
        let sites = WrittenSites {
            complete,
            unavailable: None,
            platform_coverage: Vec::new(),
            configurations: vec![
                Configuration {
                    bindings: vec![item.clone()],
                    ..Default::default()
                },
                Configuration {
                    bindings: second,
                    ..Default::default()
                },
            ],
        };
        DoorInventory::read(&sites).publications.names["app.api:Published"]
            .as_ref()
            .ok()
            .cloned()
    };
    let alternate = Binding {
        original_identity: Some("release".into()),
        ..item.clone()
    };
    assert_eq!(
        read(vec![alternate.clone()], true),
        Some(FactId::new("declaration".to_owned()))
    );
    assert_eq!(read(vec![alternate, item.clone()], true), None);
    assert_eq!(read(vec![item.clone()], false), None);
    assert_eq!(read(vec![], true), None);
    for invalid in [
        Binding {
            exposed: false,
            ..item.clone()
        },
        Binding {
            original_identity: None,
            ..item.clone()
        },
        Binding {
            reexport_definition: None,
            ..item.clone()
        },
        Binding {
            reexport_definition: Some(Ok(FactId::new("other".to_owned()))),
            ..item.clone()
        },
    ] {
        assert_eq!(read(vec![invalid], true), None);
    }
}

#[test]
fn a_reexport_keeps_its_compiler_origin() {
    let site = Site {
        source: "app.consumer".to_owned(),
        target_kind: None,
        other_crate: true,
        evidence: "EVD-alias".to_owned(),
        identity: None,
        used: Use::Entry {
            module: "app.provider".to_owned(),
            name: Some("Lang".to_owned()),
            identity: "profile".to_owned(),
            member: None,
            prefix: false,
            origin: Some(("app.provider.vocab".to_owned(), "Profile".to_owned())),
        },
    };
    assert_eq!(
        imports(&site)[0].reexport_chain(),
        ["app.provider.vocab.Profile"]
    );
    let binding = |identity: &str, module: &str, exposed| Binding {
        original_identity: None,
        reexport_definition: None,
        module: module.to_owned(),
        name: "Lang".to_owned(),
        identity: identity.to_owned(),
        exposed,
    };
    let doors = DoorInventory::read(&WrittenSites {
        complete: true,
        unavailable: None,
        platform_coverage: Vec::new(),
        configurations: vec![archkeel_facts::door::Configuration {
            sites: vec![site],
            bindings: vec![
                binding("profile", "app.first", true),
                binding("another", "app.other", true),
                binding("profile", "app.private", false),
                binding("profile", "app.second", true),
            ],
            ..Default::default()
        }],
    });
    let modules: Vec<_> = doors
        .possible_reexport_names("Lang")
        .into_iter()
        .map(|(_, module)| module)
        .collect();
    assert_eq!(modules, ["app.first", "app.second"]);
    assert!(doors.possible_reexport_names("Profile").is_empty());
}

#[test]
fn unlocated_sites_with_the_same_evidence_keep_distinct_ids() {
    let site = |identity: &str| Site {
        source: "app.caller".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-module".to_owned(),
        identity: Some(identity.to_owned()),
        used: Use::Unresolved(archkeel_facts::door::UnresolvedCause::UnlocatedSpan),
    };
    let first = imports(&site("owner:1"));
    let second = imports(&site("owner:2"));
    assert_ne!(first[0].id(), second[0].id());
    assert_eq!(first[0].id(), imports(&site("owner:1"))[0].id());
}

#[test]
fn a_written_user_needs_an_unambiguous_binding_to_the_named_item() {
    let binding = |identity: &str| Binding {
        original_identity: None,
        reexport_definition: None,
        module: "app.provider".to_owned(),
        name: "read".to_owned(),
        identity: identity.to_owned(),
        exposed: true,
    };
    let mut facts = WrittenSites {
        platform_coverage: Vec::new(),
        unavailable: None,
        complete: true,
        configurations: vec![archkeel_facts::door::Configuration {
            bindings: vec![binding("function")],
            sites: vec![Site {
                source: "app.caller".to_owned(),
                target_kind: None,
                other_crate: false,
                evidence: "EVD-call".to_owned(),
                identity: None,
                used: Use::Entry {
                    module: "app.provider".to_owned(),
                    name: Some("read".to_owned()),
                    identity: "function".to_owned(),
                    member: None,
                    prefix: false,
                    origin: None,
                },
            }],
            ..archkeel_facts::door::Configuration::default()
        }],
    };
    assert_eq!(DoorInventory::read(&facts).named_uses().len(), 1);
    facts.configurations[0].bindings.push(binding("type_alias"));
    assert_eq!(DoorInventory::read(&facts).named_uses().len(), 0);
}

#[test]
fn a_written_operation_uses_its_compiler_owner() {
    let facts = WrittenSites {
        platform_coverage: Vec::new(),
        unavailable: None,
        complete: true,
        configurations: vec![archkeel_facts::door::Configuration {
            bindings: vec![Binding {
                original_identity: None,
                reexport_definition: None,
                module: "app.provider".to_owned(),
                name: "Value".to_owned(),
                identity: "type".to_owned(),
                exposed: true,
            }],
            sites: vec![Site {
                source: "app.caller".to_owned(),
                target_kind: None,
                other_crate: false,
                evidence: "EVD-field".to_owned(),
                identity: None,
                used: Use::Operation {
                    module: Some("app.provider".to_owned()),
                    facade: Some("app.provider".to_owned()),
                    name: "Value".to_owned(),
                    owner: Some("type".to_owned()),
                    member: None,
                    field: false,
                    field_public: None,
                    callable: "field".to_owned(),
                    nominal: true,
                    implementation: None,
                },
            }],
            ..archkeel_facts::door::Configuration::default()
        }],
    };
    assert_eq!(DoorInventory::read(&facts).named_uses().len(), 1);
}

/// A body without compiler type facts leaves the rules over its module UNKNOWN (AD-2260 rule 12).
#[test]
fn a_no_typeck_row_keeps_the_receipt_of_its_module_open() -> Result<(), Box<dyn std::error::Error>>
{
    use archkeel_contract::Contract;
    use archkeel_facts::door::UnresolvedCause;
    use serde_json::json;

    use crate::{Graph, Model, Producer, Settings};

    let contract: Contract = archkeel_contract::testing::architecture_fixture_contract(&[
        json!({"id": "REQUIRES", "kind": "complete_requires"}),
    ])?;
    let mut facts = crate::edges::tests::golden().ok_or("golden reply")?.facts;
    facts.files[0].module = archkeel_facts::ids::ModuleName::new("shop.app.orders");
    facts.files[0].rel_path = "shop/app/orders.py".to_owned();
    let receipt = |sites: Vec<Site>| -> Result<bool, Box<dyn std::error::Error>> {
        let settings = Settings::new(
            "shop".to_owned(),
            Some(facts.analysis_capabilities()),
            vec![],
        )
        .with_producer(Producer::Trusted);
        let mut graph = Graph::recorded(&facts, settings).map_err(|r| r.to_string())?;
        graph.written_doors = Some(DoorInventory::read(&WrittenSites {
            platform_coverage: Vec::new(),
            unavailable: None,
            complete: true,
            configurations: vec![archkeel_facts::door::Configuration {
                sites,
                ..archkeel_facts::door::Configuration::default()
            }],
        }));
        let model = Model::of_directories(&contract, graph, None)
            .map_err(|refused| refused.1.to_string())?;
        let doors = model.graph().written_doors().ok_or("written doors")?;
        let covered = doors
            .owned_sites(&model)
            .all(|site| !matches!(site.route, crate::WrittenRoute::Unresolved(_)));
        Ok(covered)
    };
    let site = |used| Site {
        source: "shop.app.orders".to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-body".to_owned(),
        identity: None,
        used,
    };
    assert!(!receipt(vec![site(Use::Unresolved(
        UnresolvedCause::NoTypeck
    ))])?);
    assert!(receipt(vec![])?);
    Ok(())
}
