// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_contract::{parse, ParsedContract};
use serde_json::json;

use super::*;

#[test]
fn whole_package_rules_decide_pairs_and_name_the_closed_world_defects() {
    let component = |label, package, requires| {
        json!({
            "id": format!("C-{label}"), "label": label, "packages": [package],
            "responsibilities": ["Own it."], "forbidden_responsibilities": [],
            "provenance": ["d.md"], "decided_by": "architect", "requires": requires,
        })
    };
    let forbid = |id, source, target| {
        json!({
            "id": id, "kind": "forbidden_dependency", "source": source, "target": target,
            "include_type_checking": true, "allowed_sources": [],
            "rationale": "Keep the layers apart.", "provenance": ["d.md"], "decided_by": "architect",
        })
    };
    let mut input = json!({
        "schema_version": "3.14.0",
        "components": [
            component("a", "app.a", json!([{"component": "b", "rationale": "Load the orders.", "through": []}])),
            component("b", "app.b", json!([])),
        ],
        "rules": [forbid("F1", "app.b", "app.a"), forbid("F2", "app.b", "app.a"),
                  forbid("PART", "app.a.x", "app.b")],
    });
    let observed = [("b".to_owned(), "a".to_owned())].into();
    let Ok(ParsedContract::Complete(contract)) = parse(input.to_string().as_bytes()) else {
        return assert_eq!("complete contract", "");
    };
    let (open, found) = closed_world(&contract, &observed);
    assert_eq!(
        open.as_deref(),
        Some(
            "1 open dependency decision: Component dependency directions remain undecided. a -> b"
        )
    );
    assert_eq!(
        found
            .into_iter()
            .map(|(code, subject, _)| format!("{code} {subject}"))
            .collect::<Vec<_>>(),
        [
            "closed_world.observed_forbidden b -> a",
            "closed_world.duplicate b -> a"
        ]
    );
    assert_eq!(
        declared_grants(&contract),
        [("a".to_owned(), "b".to_owned())].into()
    );

    input["rules"] = json!([{
        "id": "R", "kind": "complete_requires", "rationale": "Declare every dependency.",
        "provenance": ["d.md"], "decided_by": "architect",
    }]);
    let Ok(ParsedContract::Complete(contract)) = parse(input.to_string().as_bytes()) else {
        return assert_eq!("complete contract", "");
    };
    let (open, found) = closed_world(&contract, &BTreeSet::new());
    assert!(open.is_none() && found.is_empty());
}
