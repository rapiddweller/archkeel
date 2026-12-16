// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use crate::graph::Graph;
use crate::settings::Settings;

use super::ComponentRelationship;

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
