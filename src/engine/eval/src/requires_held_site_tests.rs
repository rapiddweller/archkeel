// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A held site keeps the producer's diagnosis on every row at that site (#2612).

use super::*;

const HELD: &str =
    "unresolved member reference cannot verify grant.uses: a class projection prevents proof";

fn shared_site(diagnosis: Option<&str>) -> Vec<crate::Outcome> {
    let grant = json!([{
        "component": "provider",
        "rationale": "Read Order.total only.",
        "through": [],
        "uses": [{"type": "Order", "members": ["total"]}]
    }]);
    eval_python_requires(grant, |reply| {
        push_python_provider_symbols(reply);
        push_ref_edge(
            reply,
            "REF-granted",
            Some("app.provider.Order.total"),
            Status::Resolved,
        );
        push_ref_edge(reply, "REF-held", None, Status::Unresolved);
        let held = reply.facts.sections.iter_mut().find_map(|s| match s {
            Section::References(list) => list.last_mut(),
            _ => None,
        });
        if let Some(ReferenceFact::Reference(data)) = held.map(|r| &mut r.data) {
            data.reason = diagnosis.map(str::to_owned);
        }
    })
}

fn row(out: &[crate::Outcome], id: &str) -> (crate::AccessVerdict, Option<String>) {
    let rows: Vec<_> = out
        .iter()
        .flat_map(|o| o.access_decisions())
        .filter(|row| row.fact_id.as_deref() == Some(id))
        .collect();
    assert_eq!(rows.len(), 1, "{id}: {rows:?}");
    (rows[0].verdict, rows[0].reason.clone())
}

#[test]
fn a_granted_read_at_a_held_site_keeps_the_diagnosis() {
    let out = shared_site(Some("a class projection prevents proof"));
    assert_eq!(verdict(&out, "REQ").0, "UNKNOWN");
    for id in ["REF-granted", "REF-held"] {
        assert_eq!(
            row(&out, id),
            (crate::AccessVerdict::Undecided, Some(HELD.to_owned()))
        );
    }
}

#[test]
fn a_held_site_without_a_diagnosis_keeps_the_receipt() {
    let out = shared_site(None);
    assert_eq!(verdict(&out, "REQ").0, "UNKNOWN");
    let receipt = "unresolved member reference cannot verify grant.uses";
    for id in ["REF-granted", "REF-held"] {
        assert_eq!(
            row(&out, id),
            (crate::AccessVerdict::Undecided, Some(receipt.to_owned()))
        );
    }
}
