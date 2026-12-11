// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{fs, json, node, request, root};
use crate::scan::tests::{fixture_repository, frame};

#[test]
fn python_written_constant_reexport_checks_exact_permit() {
    for (name, imported, permit, expected) in [
        ("facade", "LIMIT", true, "PASS"),
        ("sibling", "OTHER", true, "FAIL"),
        ("ungranted", "LIMIT", false, "FAIL"),
        ("absent", "MISSING", true, "FAIL"),
        ("unresolved", "LIMIT", true, "UNKNOWN"),
        ("unresolved-alias", "PUBLIC", true, "UNKNOWN"),
        ("ungranted-constant", "PUBLIC", true, "FAIL"),
        ("unrelated", "LIMIT", true, "FAIL"),
    ] {
        let repo = fixture_repository(name, "S-python-open-contract");
        let mut root = root();
        root["requires"] = json!([]);
        let mut provider = node("provider");
        provider["constants"] = json!([
            {"name": "LIMIT", "binding": "shop.provider.values:LIMIT", "type": "integer"},
            {"name": "OTHER", "binding": "shop.provider.values:OTHER", "type": "integer"}
        ]);
        let mut consumer = node("consumer");
        if permit {
            consumer["requires"] = json!([{
                "component": "provider", "rationale": "Read only the declared limit.", "through": [], "constants": ["LIMIT"]
            }]);
        }
        let mut direct = node("direct");
        direct["requires"] = json!([{
            "component": "provider", "rationale": "Read the same canonical limit directly.", "through": [], "constants": ["LIMIT"]
        }]);
        let operation_only = name == "unrelated";
        if operation_only {
            provider.as_object_mut().unwrap().remove("constants");
        }
        let direct_symbol = if matches!(name, "unrelated" | "ungranted-constant") {
            provider["provides"] = json!([{"id": "operations", "operations": [
                {"name": "read", "binding": "shop.provider.values:read"}
            ]}]);
            let operation_grant = json!([{
                "component": "provider", "rationale": "Call the declared operation only.", "through": ["operations.read"]
            }]);
            consumer["requires"] = operation_grant.clone();
            if operation_only {
                direct["requires"] = operation_grant;
                "read"
            } else {
                "LIMIT"
            }
        } else {
            "LIMIT"
        };
        let facade = match name {
            "unresolved-alias" | "ungranted-constant" => "from shop.provider.values import LIMIT as PUBLIC, OTHER\n__all__ = list(('PUBLIC', 'OTHER'))\n",
            "unresolved" | "unrelated" => "from shop.provider.values import LIMIT, OTHER\n__all__ = list(('LIMIT', 'OTHER'))\n",
            _ => "from shop.provider.values import LIMIT, OTHER\n__all__ = ['LIMIT', 'OTHER']\n",
        };
        for (path, content) in [
            (
                "archkeel.toml",
                "[scan]\nlanguage = 'python'\nroots = ['shop']\nnamespace = 'shop'\n".to_owned(),
            ),
            (".archkeel.json", root.to_string()),
            ("shop/__init__.py", String::new()),
            ("shop/provider/.archkeel.json", provider.to_string()),
            ("shop/provider/__init__.py", String::new()),
            (
                "shop/provider/values.py",
                "LIMIT = 1\nOTHER = 2\ndef read():\n    return LIMIT\n".to_owned(),
            ),
            ("shop/provider/api.py", facade.to_owned()),
            ("shop/consumer/.archkeel.json", consumer.to_string()),
            ("shop/consumer/__init__.py", String::new()),
            ("shop/direct/.archkeel.json", direct.to_string()),
            (
                "shop/direct/use_value.py",
                format!("from shop.provider.values import {direct_symbol}\n"),
            ),
            (
                "shop/consumer/use_value.py",
                format!("from shop.provider.api import {imported}\n"),
            ),
        ] {
            let path = repo.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let frame = frame(&request(&repo)).0;
        assert_eq!(frame["rules"]["ASSIGN"][1], "PASS", "{name}");
        assert_eq!(
            frame["rules"]["REQ"][1],
            expected,
            "{name}: {}",
            json!({"details": frame["details"], "holds": frame["rule_holds"], "verification": frame["verification"]["gap_breakdown"]})
        );
    }
}
