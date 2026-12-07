// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::ParsedContract;
use archkeel_facts::envelope::{Facts, Target};

use crate::graph::Graph;
use crate::settings::Settings;

use super::{ComponentRelationship, ModelTree};

#[test]
fn directory_nodes_keep_their_component_rows_but_do_not_claim_modules() {
    use archkeel_contract::policy::{assemble_directory_tree, ReadFailure, TreeReader};

    struct DirectoryNodes;

    impl TreeReader for DirectoryNodes {
        fn read(&self, path: &str) -> Result<Option<Vec<u8>>, ReadFailure> {
            let id = match path {
                ".archkeel.json" => "shop",
                "src/.archkeel.json" => "source",
                _ => return Ok(None),
            };
            let node = serde_json::json!({
                "schema": archkeel_contract::NODE6_SCHEMA, "id": id,
                "responsibilities": [], "forbidden_responsibilities": []
            });
            Ok(Some(node.to_string().into_bytes()))
        }

        fn child_dirs(&self, dir: &str) -> Result<Vec<String>, ReadFailure> {
            Ok(if dir.is_empty() {
                vec!["src".to_owned()]
            } else {
                Vec::new()
            })
        }
    }

    let tree = assemble_directory_tree(&DirectoryNodes).expect("the directory tree");
    let reply = crate::edges::tests::golden().expect("the golden reply");
    let graph = Graph::recorded(&reply.facts, Settings::default()).expect("the graph");
    let (module, _) = graph
        .module_rows()
        .find(|(_, row)| row.file().starts_with("src/"))
        .expect("an observed module inside the declared directory");
    let model = ModelTree::tree(&tree, graph, None, |_| None).expect("the model");
    let mount = model.mounts().first().expect("the source mount");
    assert_eq!(model.component_parents().get("source"), Some(&"shop"));
    assert_eq!(mount.component_rows().count(), 1);
    // The clipping uses package and exact-module claims until Slice 4.
    assert!(!mount.holds(module));
    assert!(mount.owner(module).is_none());
    assert!(model.root().owner(module).is_none());
}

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
fn component_relationships_keep_resolved_imports_and_their_evidence() -> Result<(), &'static str> {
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
        return Err("a complete contract");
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
    Ok(())
}

fn mounted_relationship_fixture() -> (Facts, ModelTree) {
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
        (0, "shop.app.worker.leaf", "shop.app.worker"),
        (1, "shop.store.db", "shop.store"),
        (2, "shop.other", "shop"),
    ] {
        facts.files[index].module = ModuleName::new(module);
        facts.files[index].package = PackageName::new(package);
    }
    let site = |source: &str, target: &str, identity: &str| Site {
        source: source.to_owned(),
        target_kind: None,
        other_crate: false,
        evidence: "EVD-site".to_owned(),
        identity: Some(identity.to_owned()),
        used: Use::Entry {
            module: target.to_owned(),
            name: None,
            identity: "db".to_owned(),
            prefix: false,
            origin: None,
        },
    };
    let config = || Configuration {
        sites: vec![
            site("shop.app.worker.leaf", "shop.store.db", "one"),
            site("shop.app.worker.leaf", "shop.store.db", "two"),
            site("shop.app.worker.leaf", "shop.app.worker.leaf", "self"),
            site("shop.other", "shop.store.db", "unowned"),
        ],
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
    let mut worker = component("COMP-WORKER", "worker", vec!["shop.app.worker"]);
    worker["inside"] = serde_json::json!("nested.json");
    let inside = serde_json::json!({
        "schema_version": "3.26.0",
        "components": [worker],
        "rules": []
    });
    let nested = serde_json::json!({
        "schema_version": "3.26.0",
        "components": [component("COMP-LEAF", "leaf", vec!["shop.app.worker.leaf"])],
        "rules": []
    });
    let inside_bytes = serde_json::to_vec(&inside).expect("inside bytes");
    let nested_bytes = serde_json::to_vec(&nested).expect("nested bytes");
    let contracts = archkeel_contract::policy::assemble_tree(
        "architecture-contract.json",
        archkeel_contract::parse(root.to_string().as_bytes()).expect("root contract"),
        &[
            ("inside.json", "inside.json", &inside_bytes),
            ("nested.json", "nested.json", &nested_bytes),
        ],
    )
    .expect("contract tree");
    let settings = Settings::new("shop".to_owned(), facts.profile.as_str().to_owned(), vec![])
        .with_producer(Producer::Trusted);
    let graph = Graph::recorded(&facts, settings).expect("graph");
    let tree = ModelTree::tree(&contracts, graph, None, |_| None).expect("model tree");
    (facts, tree)
}

#[test]
fn mounted_relationship_counts_match_the_report_rollup() {
    use std::collections::BTreeMap;

    let (facts, tree) = mounted_relationship_fixture();
    let direct = tree.observed_component_relationships(&facts);
    assert_eq!(tree.root().graph().imports().len(), 8);
    assert_eq!(direct.len(), 2);
    assert_eq!(
        direct.iter().map(|edge| edge.imports.len()).sum::<usize>(),
        6
    );
    let outward = direct
        .iter()
        .find(|edge| edge.target == "COMP-STORE")
        .unwrap();
    assert_eq!(outward.imports.len(), 4);
    assert_eq!(outward.count(), 2);
    assert_eq!(outward.imports[0].id(), outward.imports[2].id());
    assert_ne!(outward.imports[0].id(), outward.imports[1].id());
    assert_eq!(outward.imports[0].evidence(), outward.imports[1].evidence());
    let parents = BTreeMap::from([
        ("app:COMP-WORKER", "COMP-APP"),
        ("app:worker:COMP-LEAF", "app:COMP-WORKER"),
    ]);
    assert_eq!(tree.component_parents(), parents);
    let mut old = BTreeMap::new();
    fn chain<'a>(id: &'a str, parents: &BTreeMap<&'a str, &'a str>) -> [Option<&'a str>; 3] {
        let parent = parents.get(id).copied();
        [
            Some(id),
            parent,
            parent.and_then(|id| parents.get(id).copied()),
        ]
    }
    for edge in &direct {
        for source in chain(edge.source, &parents).into_iter().flatten() {
            for target in chain(edge.target, &parents)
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
            (("COMP-APP", "COMP-STORE"), 2),
            (("app:COMP-WORKER", "COMP-STORE"), 2),
            (("app:worker:COMP-LEAF", "COMP-STORE"), 2),
            (("app:worker:COMP-LEAF", "app:COMP-WORKER"), 1),
            (("app:worker:COMP-LEAF", "COMP-APP"), 1),
            (("app:COMP-WORKER", "app:worker:COMP-LEAF"), 1),
            (("app:COMP-WORKER", "COMP-APP"), 1),
            (("COMP-APP", "app:worker:COMP-LEAF"), 1),
            (("COMP-APP", "app:COMP-WORKER"), 1),
        ])
    );
    assert_eq!(tree.observed_component_relationship_counts(&direct), old);
}
