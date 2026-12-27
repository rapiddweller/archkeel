// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::*;
use serde_json::json;

#[test]
fn only_a_bound_complete_operation_creates_a_callback_window() {
    let names = ["app::apply", "f()", "F"].map(String::from);
    let mut gaps = BTreeMap::new();
    let mut check = |row: Value| {
        let (used, site) = read_callback(
            Use::Unresolved(UnresolvedCause::GenericOrVirtual),
            &row,
            &names,
            "src/lib.rs",
        );
        observe(used, site.as_ref(), "app", "EVD-call", &mut gaps)
    };
    assert_eq!(
        check(json!({"callback":[0,1,2]})),
        Use::Unresolved(UnresolvedCause::GenericOrVirtual)
    );
    for row in [
        json!({"bound_callback":true}),
        json!({"bound_callback":true,"callback":[0,1,3]}),
    ] {
        assert_eq!(check(row), Use::Unresolved(UnresolvedCause::BoundCallback));
    }
    let live = check(json!({"bound_callback":true, "callback":[0,1,2]}));
    assert_eq!(live, Use::Unresolved(UnresolvedCause::WindowedCallback));
    assert_eq!(
        serde_json::to_value(live).unwrap(),
        json!({"Unresolved":"generic_or_virtual"})
    );
    assert_eq!(gaps.len(), 1);
    let gap = gaps.values().next().unwrap();
    assert_eq!(gap.evidence_ids[0].as_str(), "EVD-call");
    assert_eq!(
        gap.payload().data().runtime_site_kind,
        Some(RuntimeSiteKind::RustDispatch)
    );
    assert!(gap.payload().data().runtime_hazard);
    assert!(gap.payload().data().dispatch);
}
