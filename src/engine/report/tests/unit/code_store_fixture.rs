// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use std::io::Read;

use archkeel_facts::envelope::Facts;
use flate2::read::GzDecoder;
use serde_json::{json, Value};

use crate::explorer::{explorer_parts, ExplorerPart};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

fn base_template_json() -> Value {
    let file = std::fs::File::open(format!(
        "{ROOT}/tests/golden/typescript/h-typescript.json.gz"
    ))
    .expect("open golden typescript");
    let mut text = String::new();
    GzDecoder::new(file)
        .read_to_string(&mut text)
        .expect("decode golden typescript");
    let mut root: Value = serde_json::from_str(&text).expect("parse golden json");
    root["facts"]["adapter"]["version"] = json!("0");
    root["facts"]["adapter"]["code_digest"] = json!("0".repeat(64));
    root["facts"]["source"]["git_head"] = json!("a");
    root["facts"]["source"]["dirty"] = json!(false);
    root["facts"]["provider_bindings"] = json!([]);
    root["facts"]["validation"] = serde_json::from_str(include_str!(
        "../../../../../tests/golden/typescript/validation.json"
    ))
    .expect("validation.json");
    root["facts"]["runtime"] = json!({
        "name": "rust",
        "version": "1.88.0",
        "required": ">=1.88",
        "requirement_state": "declared"
    });
    root["facts"].take()
}

fn populate_fixture_files_and_evidence(facts_val: &mut Value) {
    let file_obj = |id: &str, module: &str, pkg: &str, rel_path: &str, ev_id: &str| {
        json!({
            "id": id,
            "module": module,
            "package": pkg,
            "rel_path": rel_path,
            "evidence_id": ev_id,
            "all_exports": [],
            "all_literal": false,
            "blank": false,
            "compatibility_logic_free": false,
            "stable_bindings": []
        })
    };
    facts_val["files"] = json!([
        file_obj(
            "FILE-1111111111111111",
            "app.main",
            "app",
            "src/main.ts",
            "EVD-1111111111111111"
        ),
        file_obj(
            "FILE-2222222222222222",
            "app.dep",
            "app",
            "src/dep.ts",
            "EVD-2222222222222222"
        ),
        file_obj(
            "FILE-3333333333333333",
            "tests.main_test",
            "tests",
            "tests/main.test.ts",
            "EVD-3333333333333333"
        ),
        file_obj(
            "FILE-4444444444444444",
            "app.broken",
            "app",
            "src/broken.ts",
            "EVD-cccccccccccccccc"
        )
    ]);
    let ev_obj = |id: &str, file: &str, line: i64, end_line: i64, col: i64| json!({ "id": id, "file": file, "line": line, "end_line": end_line, "column": col, "excerpt": "" });
    facts_val["evidence"] = json!([
        ev_obj("EVD-1111111111111111", "src/main.ts", 1, 1, 1),
        ev_obj("EVD-2222222222222222", "src/dep.ts", 1, 1, 1),
        ev_obj("EVD-3333333333333333", "tests/main.test.ts", 1, 1, 1),
        ev_obj("EVD-4444444444444444", "src/main.ts", 5, 6, 1),
        ev_obj("EVD-5555555555555555", "src/dep.ts", 3, 5, 1),
        ev_obj("EVD-6666666666666666", "tests/main.test.ts", 4, 8, 1),
        ev_obj("EVD-7777777777777777", "src/main.ts", 7, 7, 5),
        ev_obj("EVD-8888888888888888", "src/main.ts", 8, 8, 5),
        ev_obj("EVD-9999999999999999", "tests/main.test.ts", 6, 6, 5),
        ev_obj("EVD-aaaaaaaaaaaaaaaa", "src/main.ts", 1, 1, 1),
        ev_obj("EVD-bbbbbbbbbbbbbbbb", "tests/main.test.ts", 1, 1, 1),
        ev_obj("EVD-cccccccccccccccc", "src/broken.ts", 2, 2, 1)
    ]);
    facts_val["imports"] = json!([
        {
            "import_id": "IMP-1111111111111111",
            "kind": "local",
            "module": "app.dep",
            "file": "src/dep.ts",
            "runtime_file": "src/dep.ts",
            "declaration_file": null
        },
        {
            "import_id": "IMP-2222222222222222",
            "kind": "local",
            "module": "app.main",
            "file": "src/main.ts",
            "runtime_file": "src/main.ts",
            "declaration_file": null
        }
    ]);
}

fn fn_symbol(id: &str, ev: &str, module: &str, pkg: &str, name: &str, qname: &str) -> Value {
    json!({
        "area": "source",
        "data": {
            "annotation": null,
            "class_header_static": true,
            "decorator_evidence_ids": [],
            "decorators": [],
            "module": module,
            "package": pkg,
            "name": name,
            "overload_signature": false,
            "parameters": [],
            "qualified_name": qname,
            "parent": null,
            "lexical_parent_id": null,
            "returns": null,
            "signature_complete": true,
            "signature_decorators_proven": true,
            "source_binding_unique": true,
            "source_member_binding_static": true,
            "symbol_category": "function",
            "visibility_detail": { "basis": "language", "kind": "public", "spelling": name }
        },
        "evidence_class": "FACT",
        "evidence_ids": [ev],
        "fact_ids": [],
        "id": id,
        "kind": "function",
        "provenance": [],
        "rule_ids": [],
        "subjects": [qname],
        "title": qname
    })
}

fn call_rec(
    id: &str,
    ev: &str,
    module: &str,
    src_def: &str,
    status: &str,
    targets: Value,
    expr: &str,
) -> Value {
    json!({
        "area": "source",
        "data": {
            "candidate_count": 1,
            "candidates_truncated": false,
            "expression": expr,
            "source_definition_id": src_def,
            "source_module": module,
            "source_scope": format!("{module}.scope"),
            "status": status,
            "targets": targets
        },
        "evidence_class": "FACT",
        "evidence_ids": [ev],
        "fact_ids": [],
        "id": id,
        "kind": "calls",
        "provenance": [],
        "rule_ids": [],
        "subjects": [module],
        "title": expr
    })
}

fn imp_rec(id: &str, ev: &str, src_mod: &str, src_pkg: &str, tgt_mod: &str) -> Value {
    json!({
        "area": "source",
        "data": {
            "binding": null,
            "module_level_import": true,
            "reexport": false,
            "relative_level": 0,
            "source_module": src_mod,
            "source_package": src_pkg,
            "specifier": tgt_mod,
            "symbol": null,
            "symbols_known": false,
            "target_module": tgt_mod,
            "target_package": "app",
            "type_only": false,
            "under_type_checking": false
        },
        "evidence_class": "FACT",
        "evidence_ids": [ev],
        "fact_ids": [],
        "id": id,
        "kind": "import",
        "provenance": [],
        "rule_ids": [],
        "subjects": [src_mod, tgt_mod],
        "title": id
    })
}

fn populate_fixture_sections(facts_val: &mut Value) {
    facts_val["sections"] = json!([
        {
            "name": "symbols",
            "records": [
                fn_symbol("TSDEF-1111111111111111", "EVD-4444444444444444", "app.main", "app", "run", "app.main.run"),
                fn_symbol("TSDEF-2222222222222222", "EVD-5555555555555555", "app.dep", "app", "helper", "app.dep.helper"),
                fn_symbol("TSDEF-3333333333333333", "EVD-6666666666666666", "tests.main_test", "tests", "testRun", "tests.main_test.testRun")
            ]
        },
        {
            "name": "calls",
            "records": [
                call_rec("TSCALL-1111111111111111", "EVD-7777777777777777", "app.main", "TSDEF-1111111111111111", "partially_resolved", json!([]), "dep.helper()"),
                call_rec("TSCALL-2222222222222222", "EVD-8888888888888888", "app.main", "TSDEF-1111111111111111", "resolved", json!(["app.dep.helper"]), "helper()"),
                call_rec("TSCALL-3333333333333333", "EVD-9999999999999999", "tests.main_test", "TSDEF-3333333333333333", "resolved", json!(["app.main.run"]), "run()")
            ]
        },
        {
            "name": "imports",
            "records": [
                imp_rec("IMP-1111111111111111", "EVD-aaaaaaaaaaaaaaaa", "app.main", "app", "app.dep"),
                imp_rec("IMP-2222222222222222", "EVD-bbbbbbbbbbbbbbbb", "tests.main_test", "tests", "app.main")
            ]
        }
    ]);
}

fn set_symbol_body_metadata(facts: &mut Facts) {
    for section in &mut facts.sections {
        let archkeel_facts::Section::Symbols(rows) = section else {
            continue;
        };
        for row in rows {
            let id = row.fact_id().as_str().to_owned();
            let archkeel_facts::SymbolFact::Function(data) = &mut row.data else {
                continue;
            };
            match id.as_str() {
                "TSDEF-1111111111111111" => data.body_end_line = Some(12),
                "TSDEF-2222222222222222" => data.body_end_line = Some(5),
                "TSDEF-3333333333333333" => {
                    data.is_test = Some(true);
                    data.body_end_line = Some(8);
                }
                _ => {}
            }
        }
    }
}

pub(super) fn build_code_delta_fixture() -> (Facts, ExplorerPart) {
    build_code_delta_fixture_with_imports(&[])
}

pub(super) fn build_code_delta_fixture_with_inferred_receiver() -> (Facts, ExplorerPart) {
    let rec = imp_rec(
        "IMP-3333333333333333",
        "EVD-bbbbbbbbbbbbbbbb",
        "tests.main_test",
        "tests",
        "app.dep",
    );
    let (facts, mut explorer) = build_code_delta_fixture_with_imports(&[rec]);
    if let Some(imports) = explorer.imports.as_mut() {
        for imp in imports {
            if imp.id.as_str() == "IMP-3333333333333333" {
                imp.inferred_receiver = true;
            }
        }
    }
    (facts, explorer)
}

fn build_code_delta_fixture_with_imports(extra_imports: &[Value]) -> (Facts, ExplorerPart) {
    let mut facts_val = base_template_json();
    populate_fixture_files_and_evidence(&mut facts_val);
    populate_fixture_sections(&mut facts_val);
    if !extra_imports.is_empty() {
        if let Some(arr) = facts_val["sections"][2]["records"].as_array_mut() {
            arr.extend(extra_imports.iter().cloned());
        }
        if let Some(arr) = facts_val["imports"].as_array_mut() {
            arr.push(json!({
                "import_id": "IMP-3333333333333333",
                "kind": "local",
                "module": "app.dep",
                "file": "src/dep.ts",
                "runtime_file": "src/dep.ts",
                "declaration_file": null
            }));
        }
    }
    facts_val["direct_calls"] = json!([
        [
            "TSCALL-2222222222222222",
            "TSDEF-2222222222222222",
            "IMP-1111111111111111"
        ],
        [
            "TSCALL-3333333333333333",
            "TSDEF-1111111111111111",
            "IMP-2222222222222222"
        ]
    ]);
    facts_val["source_call_candidates"] = json!([
        {
            "source_module": "app.main",
            "target_module": "app.dep",
            "target": "app.dep.helper",
            "expression": "dep.helper()",
            "call_evidence": "EVD-7777777777777777",
            "declaration_evidence": "EVD-5555555555555555",
            "call_id": "TSCALL-1111111111111111",
            "declaration_id": "TSDEF-2222222222222222",
            "binding": { "kind": "import", "import_id": "IMP-1111111111111111" },
            "trust": "linked"
        },
        {
            "source_module": "app.main",
            "target_module": "app.dep",
            "target": "app.dep.helper",
            "expression": "helper()",
            "call_evidence": "EVD-8888888888888888",
            "declaration_evidence": "EVD-5555555555555555",
            "call_id": "TSCALL-2222222222222222",
            "declaration_id": "TSDEF-2222222222222222",
            "binding": { "kind": "import", "import_id": "IMP-1111111111111111" },
            "trust": "linked"
        }
    ]);
    facts_val["coverage"] = json!({
        "scope_states": {
            "source": "partial",
            "windows": "complete",
            "source_calls": "complete"
        },
        "files_parsed": 3,
        "files_read": 4,
        "full_scope": false,
        "gaps": [{
            "area": "source",
            "data": {
                "file": "src/broken.ts",
                "reason": "syntax error",
                "message": "unexpected token"
            },
            "evidence_class": "UNKNOWN",
            "evidence_ids": ["EVD-cccccccccccccccc"],
            "fact_ids": [],
            "id": "GAP-1111111111111111",
            "kind": "collection_gap",
            "provenance": [],
            "rule_ids": [],
            "subjects": ["src/broken.ts"],
            "title": "parse_error"
        }],
        "selected_files": [
            "src/main.ts",
            "src/dep.ts",
            "tests/main.test.ts",
            "src/broken.ts"
        ],
        "source_call_limitations": []
    });

    let mut facts: Facts = serde_json::from_value(facts_val).expect("deserialize test Facts");
    set_symbol_body_metadata(&mut facts);
    let explorer = explorer_parts(Some((&facts, true)), true, None, None)
        .into_iter()
        .next()
        .expect("explorer part");
    (facts, explorer)
}
