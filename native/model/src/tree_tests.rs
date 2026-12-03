// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::ParsedContract;
use archkeel_facts::envelope::Target;

use crate::graph::Graph;
use crate::settings::Settings;

use super::{ComponentRelationship, ModelTree};

#[test]
fn relationship_count_uses_ids_without_discarding_configuration_evidence() {
    let reply = crate::edges::tests::golden().expect("the golden reply");
    let graph = Graph::recorded(&reply.facts, Settings::default()).expect("the graph");
    let first = graph.imports().first().expect("an import").clone();
    let mut repeated = first.clone();
    repeated.evidence.push("EVD-other-configuration".to_owned());
    let mut other = first.clone();
    other.id = "SITE-another".to_owned();
    let relationship = ComponentRelationship {
        source: "COMP-SOURCE",
        target: "COMP-TARGET",
        imports: vec![&first, &repeated, &other],
    };
    assert_eq!(relationship.count(), 2);
    assert_eq!(relationship.imports.len(), 3);
    assert!(relationship.imports[1]
        .evidence()
        .iter()
        .any(|id| id == "EVD-other-configuration"));
    assert_eq!(
        relationship.imports[0].evidence(),
        relationship.imports[2].evidence()
    );
}

#[test]
fn component_relationships_keep_resolved_imports_and_their_evidence() {
    let reply = crate::edges::tests::golden().expect("the golden reply");
    let facts = &reply.facts;
    let graph = Graph::recorded(facts, Settings::default()).expect("the graph");
    let (source, target) = graph
        .imports()
        .iter()
        .filter_map(|import| {
            let target = facts
                .imports
                .iter()
                .find(|target| target.import_id().as_str() == import.id())?;
            let Target::Local { module, .. } = target else {
                return None;
            };
            (import.source_module() != module.as_str()
                && graph
                    .module_rows()
                    .any(|(_, row)| row.name() == import.source_module())
                && graph
                    .module_rows()
                    .any(|(_, row)| row.name() == module.as_str()))
            .then(|| {
                (
                    import.source_module().to_owned(),
                    module.as_str().to_owned(),
                )
            })
        })
        .next()
        .expect("a local import between observed modules");
    let component = |id, label, name| {
        serde_json::json!({
            "id": id, "label": label, "packages": [], "exact_modules": [name],
            "responsibilities": ["Own the module."], "forbidden_responsibilities": [],
            "provenance": ["test"], "decided_by": "architect"
        })
    };
    let contract = serde_json::json!({
        "schema_version": "3.26.0",
        "components": [component("COMP-SOURCE", "source", &source),
                       component("COMP-TARGET", "target", &target)],
        "rules": []
    });
    let ParsedContract::Complete(contract) =
        archkeel_contract::parse(contract.to_string().as_bytes()).expect("the contract")
    else {
        panic!("a complete contract");
    };
    let tree = ModelTree::of(&contract, graph, None).expect("the model");
    let relationships = tree.observed_component_relationships(facts);
    let relationship = relationships
        .iter()
        .find(|row| row.source == "COMP-SOURCE" && row.target == "COMP-TARGET")
        .expect("the observed relationship");
    let expected: Vec<_> = tree
        .root()
        .graph()
        .imports()
        .iter()
        .filter(|import| {
            import.source_module() == source
                && facts.imports.iter().any(|value| {
                    matches!(value, Target::Local { import_id, module, .. }
                if import_id.as_str() == import.id() && module.as_str() == target)
                })
        })
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(relationship.imports, expected);
}

#[test]
fn mounted_relationship_counts_match_the_report_rollup() {
    use std::collections::BTreeMap;

    use crate::settings::Producer;
    use archkeel_facts::door::{Configuration, Site, Use, WrittenSites};
    use archkeel_facts::envelope::Profile;
    use archkeel_facts::ids::{ModuleName, PackageName};

    let mut facts = crate::edges::tests::golden()
        .expect("the golden reply")
        .facts;
    facts.profile = Profile::Rust;
    facts.adapter.name = facts.profile.as_str().to_owned();
    for (index, module, package) in [
        (0, "shop.app.worker", "shop.app"),
        (1, "shop.store.db", "shop.store"),
        (2, "shop.other", "shop"),
    ] {
        facts.files[index].module = ModuleName::new(module);
        facts.files[index].package = PackageName::new(package);
    }
    let site = |source: &str| Site {
        source: source.to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-site".to_owned(),
        identity: None,
        used: Use::Entry {
            module: "shop.store.db".to_owned(),
            name: None,
            identity: "db".to_owned(),
            prefix: false,
            origin: None,
        },
    };
    let config = || Configuration {
        sites: vec![site("shop.app.worker"), site("shop.other")],
        ..Configuration::default()
    };
    facts.written_sites = Some(WrittenSites {
        complete: true,
        configurations: vec![config(), config()],
        ..WrittenSites::default()
    });
    let component = |id, label, packages| {
        serde_json::json!({
            "id": id, "label": label, "packages": packages,
            "responsibilities": ["Own the module."], "forbidden_responsibilities": [],
            "provenance": ["test"], "decided_by": "architect"
        })
    };
    let mut app = component("COMP-APP", "app", vec!["shop.app"]);
    app["inside"] = serde_json::json!("inside.json");
    let root = serde_json::json!({
        "schema_version": "3.26.0",
        "components": [app, component("COMP-STORE", "store", vec!["shop.store"])],
        "rules": []
    });
    let inside = serde_json::json!({
        "schema_version": "3.26.0",
        "components": [component("COMP-WORKER", "worker", vec!["shop.app.worker"])],
        "rules": []
    });
    let inside_bytes = serde_json::to_vec(&inside).expect("inside bytes");
    let contracts = archkeel_contract::policy::assemble_tree(
        "architecture-contract.json",
        archkeel_contract::parse(root.to_string().as_bytes()).expect("root contract"),
        &[("inside.json", "inside.json", &inside_bytes)],
    )
    .expect("contract tree");
    let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
        .with_producer(Producer::Trusted);
    let graph = Graph::recorded(&facts, settings).expect("graph");
    let tree = ModelTree::tree(&contracts, graph, None, |_| None).expect("model tree");
    let direct = tree.observed_component_relationships(&facts);
    assert_eq!(direct.len(), 1);
    assert_eq!(direct[0].imports.len(), 2);
    assert_eq!(direct[0].imports[0].id(), direct[0].imports[1].id());
    assert_eq!(direct[0].count(), 1);
    let parents = BTreeMap::from([("app:COMP-WORKER", "COMP-APP")]);
    let mut old = BTreeMap::new();
    for edge in &direct {
        for source in [Some(edge.source), parents.get(edge.source).copied()]
            .into_iter()
            .flatten()
        {
            for target in [Some(edge.target), parents.get(edge.target).copied()]
                .into_iter()
                .flatten()
                .filter(|target| *target != source)
            {
                *old.entry((source, target)).or_default() += edge.count();
            }
        }
    }
    assert_eq!(
        old,
        BTreeMap::from([
            (("COMP-APP", "COMP-STORE"), 1),
            (("app:COMP-WORKER", "COMP-STORE"), 1)
        ])
    );
    assert_eq!(tree.observed_component_relationship_counts(&facts), old);
}
