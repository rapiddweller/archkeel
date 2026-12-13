// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use archkeel_snapshot::test_tree::Tree;
use std::process::Command;

#[test]
fn configured_files_and_excluded_tests_use_the_same_compiler_bindings() {
    let tree = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"NodeNext","target":"ES2022"},"include":["src"]}"#,
        ),
        (
            "src/f.ts",
            "export function f(x: string): string { return x }",
        ),
        (
            "tests/f.test.ts",
            "import { test } from 'node:test'; import { f } from '../src/f.js'; test('uses f', () => f('a'));",
        ),
        ("other.ts", "function unrelated() {}"),
    ]);
    let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
        .args([
            tree.path().as_str(),
            "--code-index",
            "--test",
            "tests/f.test.ts",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let files = out["scan"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    let doc = &out["declarations"];
    let rows = doc["symbols"].as_array().unwrap();
    let test = rows.iter().find(|r| r["is_test"] == true).unwrap();
    assert_eq!(test["name"], "uses f");
    let f = rows.iter().find(|r| r["name"] == "f").unwrap();
    assert_eq!(f["module"], "src/f.ts");
    let call = doc["calls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["expression"] == "f")
        .unwrap();
    assert_eq!(call["caller"], test["declaration"]);
    assert_eq!(call["target"], f["declaration"]);
    assert_eq!(call["site"]["file"], "tests/f.test.ts");
}

#[test]
fn nestjs_calls_link_to_the_service_implementation() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/L-nest-realworld");
    let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
        .arg(path.canonicalize().unwrap())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let doc = &out["declarations"];
    let rows = doc["symbols"].as_array().unwrap();
    let lookup = |file: &str, name: &str| {
        let mut matched = rows
            .iter()
            .filter(|row| row["module"] == file && row["name"] == name);
        let location = &matched.next().unwrap()["declaration"];
        assert!(matched.next().is_none());
        location
    };
    let caller = lookup("src/user/user.controller.ts", "findMe");
    let target = lookup("src/user/user.service.ts", "findByEmail");
    let calls = doc["calls"].as_array().unwrap();
    assert!(
        calls
            .iter()
            .any(|c| c["expression"] == "this.userService.findByEmail"
                && c["site"]["line"] == 18
                && &c["caller"] == caller
                && &c["target"] == target)
    );
    assert!(calls.iter().any(|c| c["target"].is_null()));
}

#[test]
fn config_errors_and_missing_test_inputs_never_publish_facts() {
    for (config, args, expected) in [
        (r#"{"extends":"./missing.json"}"#, vec![], "TS"),
        (
            "{}",
            vec!["--test", "../outside.test.ts"],
            "unavailable test",
        ),
        ("{}", vec!["--test", "missing.test.ts"], "unavailable test"),
    ] {
        let project = Tree::new(&[
            ("tsconfig.json", config),
            ("entry.ts", "export function entry(){}"),
        ]);
        let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
            .arg(project.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        assert!(String::from_utf8_lossy(&result.stderr).contains(expected));
    }
}

#[test]
fn irrelevant_large_files_do_not_consume_the_compiler_budget() {
    let root = Tree::new(&[
        ("tsconfig.json", r#"{"files":["entry.ts"]}"#),
        ("entry.ts", "function f() {}"),
        ("node_modules/bin/tool", ""),
    ]);
    std::fs::File::create(root.root.join("node_modules/bin/tool"))
        .unwrap()
        .set_len(400 * 1024 * 1024)
        .unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
        .arg(root.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let paths: Vec<_> = out["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["entry.ts", "tsconfig.json"]);
}

#[test]
fn transitive_type_only_and_dynamic_calls_do_not_gain_an_implementation() {
    let project = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"ESNext","moduleResolution":"bundler","strict":true}}"#,
        ),
        ("lib.ts", "export function f() {}"),
        ("index.ts", "export type {f} from './lib';"),
        (
            "entry.ts",
            "import {f} from './index'; import {f as safe} from './lib'; export function run(anyFn: any) { /*🧭*/ safe(); f(); anyFn(); }",
        ),
    ]);
    let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let calls = out["declarations"]["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 3);
    let lookup = |expr: &str| {
        calls
            .iter()
            .find(|call| call["expression"] == expr)
            .unwrap()
    };
    assert_eq!(lookup("safe")["target"]["file"], "lib.ts");
    assert_eq!(lookup("safe")["site"]["column"],"import {f} from './index'; import {f as safe} from './lib'; export function run(anyFn: any) { /*🧭*/ safe".len());
    for name in ["f", "anyFn"] {
        assert!(lookup(name)["target"].is_null());
    }
}

#[test]
fn configured_order_controls_overload_precedence() {
    for (first, last) in [("z", "a"), ("a", "z")] {
        let config = format!(r#"{{"files":["{first}.d.ts","{last}.d.ts","entry.ts"]}}"#);
        let project = Tree::new(&[
            ("tsconfig.json", &config),
            ("a.d.ts", r#"interface Select { (key: string): "a"; }"#),
            ("z.d.ts", r#"interface Select { (key: string): "z"; }"#),
            (
                "entry.ts",
                r#"declare const pick: Select; export function run(){return pick("k");}"#,
            ),
        ]);
        let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
            .arg(project.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        let run = out["declarations"]["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == "run")
            .unwrap();
        assert_eq!(run["returns"]["inferred"], format!(r#""{last}""#));
    }
}

#[test]
fn missing_types_do_not_hide_independent_semantic_errors() {
    let project = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"types":["missing"]}}"#,
        ),
        ("entry.ts", "export const x: number = 'oops';"),
    ]);
    let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let counts = &out["declarations"]["provider"]["diagnostics"];
    assert_eq!(counts["TS2688"], 1);
    assert_eq!(counts["TS2322"], 1);
    assert!(
        out["scan"]["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["reason"].as_str().unwrap().starts_with("TS2688:"))
    );
}

#[test]
fn directory_imports_rebind_after_an_edit() {
    let project = Tree::new(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"ESNext","moduleResolution":"bundler"}}"#,
        ),
        (
            "src/consumer.ts",
            r#"import {pick} from "./"; export function test(){ return pick() }"#,
        ),
        ("src/index.ts", "export function pick(){return 1}"),
    ]);
    for line in 1..=2 {
        let result = Command::new(env!("CARGO_BIN_EXE_archkeel-tsrs-facts"))
            .arg(project.path())
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let out: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(out["scan"]["gaps"].as_array().unwrap().is_empty());
        let target = &out["declarations"]["calls"][0]["target"];
        assert_eq!(target["file"], "src/index.ts");
        assert_eq!(target["line"], line);
        if line == 1 {
            std::fs::write(
                project.root.join("src/index.ts"),
                "// 🧭\nexport function pick(){return 2}",
            )
            .unwrap();
        }
    }
}
