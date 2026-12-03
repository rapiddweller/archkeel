// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::ParsedContract;
use archkeel_facts::envelope::Target;

use crate::graph::Graph;
use crate::settings::Settings;

use super::ModelTree;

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
