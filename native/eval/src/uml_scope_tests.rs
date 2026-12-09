// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use serde_json::json;

use super::{compare, UmlOutcome};

#[test]
fn a_closed_uml_scope_keeps_extra_modules_beside_missing_rust_import_coverage() -> Result<(), String>
{
    let contract = crate::tests::contract(|raw| {
        raw[0].1["rules"] = json!([]);
        raw[0].1["declarations"] = json!({"uml": {
            "schema_version": "1.1.0", "relationships": [],
            "entities": [{"id": "scope-domain", "kind": "package", "qualified_name": "shop.src.domain",
                "language": "rust", "presence": "referenced", "provenance": ["target.md"],
                "responsibilities": ["Own these declarations."]}],
            "scopes": [{"scope_id": "scope-domain", "mode": "closed", "entity_kinds": ["module"],
                "relationship_kinds": ["imports"], "rationale": "List the domain modules.",
                "provenance": ["target.md"]}]
        }});
    }).ok_or("UML contract refused")?;
    let target = contract
        .declarations()
        .as_ref()
        .and_then(|d| d.uml().as_ref())
        .ok_or("UML target missing")?;
    let reply = crate::tests::reply_or_refusal(crate::gap_scope_tests::dropping)?;
    let model = crate::tests::derive_model(
        &contract,
        &reply,
        crate::gap_scope_tests::dropping_settings(),
    )
    .map_err(|why| why.to_string())?;
    let scope = crate::proof::Scope::of(&model, None);
    let (outcome, holds, _) = compare(&model, target, None, &scope);
    assert!(
        holds.iter().any(|reason| reason
            .to_string()
            .contains("missing Rust written site coverage")),
        "{holds:?}"
    );
    let UmlOutcome::Fail(violations) = outcome else {
        return Err("unlisted modules must fail the target".to_owned());
    };
    assert!(violations
        .iter()
        .any(|diff| diff.cause == "closed scope holds an unlisted module"
            && diff.fact == crate::gap_scope_tests::ORDER));
    Ok(())
}
