// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! Symbol-level contract items are refused before an import-only collector starts.

use serde_json::{json, Value};

use super::tests::{repository, request};
use super::work_tests::{assert_refusal, empty_contract, mount, write_contract};

#[test]
fn symbol_capabilities_are_refused_before_collection() {
    let root = repository("symbol-preflight");
    let mut components = json!([
        {
            "id": "C-ONE", "label": "one", "packages": ["shop.a.one"],
            "responsibilities": ["Own one."], "forbidden_responsibilities": [],
            "provenance": ["README.md"],
            "requires": [{"component": "two", "rationale": "Use two."}]
        },
        {
            "id": "C-TWO", "label": "two", "packages": ["shop.a.two"],
            "responsibilities": ["Own two."], "forbidden_responsibilities": [],
            "provenance": ["README.md"], "public": ["shop.a.two"]
        }
    ]);
    let mut cases: Vec<(&str, Value)> = Vec::new();
    let mut selector = empty_contract();
    selector["rules"] = json!([{
        "id": "SYMBOL", "kind": "forbidden_dependency", "source": "shop.a.one",
        "target": "shop.a.two", "target_symbol": "Item", "include_type_checking": true,
        "rationale": "Keep the boundary.", "provenance": ["README.md"], "decided_by": "architect"
    }]);
    cases.push(("SYMBOL", selector));
    let mut public = empty_contract();
    components[1]["public"] = json!(["shop.a.two:Item"]);
    public["components"] = components.clone();
    cases.push(("public entry shop.a.two:Item", public.clone()));
    public["rules"] = json!([{
        "id": "INTERFACE", "kind": "interface_boundary", "rationale": "Use the public interface.",
        "provenance": ["README.md"], "decided_by": "architect"
    }]);
    cases.push(("INTERFACE", public));
    components[1]["public"] = json!(["shop.a.two"]);
    components[0]["requires"][0]["through"] = json!(["shop.a.two:Item"]);
    let mut through = empty_contract();
    through["components"] = components;
    cases.push(("symbol-level through port", through));
    let mut uml = empty_contract();
    uml["declarations"] = json!({"uml": {
        "schema_version": "1.1.0", "entities": [{
            "id": "E-ITEM", "kind": "symbol", "qualified_name": "String",
            "language": "typescript", "presence": "referenced", "provenance": ["README.md"]
        }], "relationships": [], "scopes": []
    }});
    cases.push(("symbol-level UML target", uml));

    for (language, display) in [("typescript", "TypeScript"), ("dart", "Dart")] {
        let tsconfig = if language == "typescript" {
            "tsconfig = \"tsconfig.json\"\n"
        } else {
            ""
        };
        std::fs::write(
            root.join("archkeel.toml"),
            format!("[scan]\nlanguage = \"{language}\"\nroots = [\"src\"]\nnamespace = \"shop\"\ncontract = \"architecture-contract.json\"\n{tsconfig}"),
        )
        .unwrap();
        for (expected, body) in &cases {
            write_contract(&root, "architecture-contract.json", body);
            let before = crate::scan_contracts::CAPABILITY_DECISIONS.get();
            let reason = assert_refusal(&request(&root), "contract", expected);
            assert!(reason.contains(display), "{language} root: {reason}");
            assert_eq!(
                crate::scan_contracts::CAPABILITY_DECISIONS.get(),
                before + 1
            );

            let mut mounted = empty_contract();
            mounted["components"] = json!([mount("inside.json")]);
            write_contract(&root, "architecture-contract.json", &mounted);
            write_contract(&root, "inside.json", body);
            let before = crate::scan_contracts::CAPABILITY_DECISIONS.get();
            let reason = assert_refusal(&request(&root), "contract", expected);
            assert!(reason.contains(display), "{language} mount: {reason}");
            assert_eq!(
                crate::scan_contracts::CAPABILITY_DECISIONS.get(),
                before + 1
            );
        }
    }
}
