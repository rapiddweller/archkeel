// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{Mode, Request, compile};
use archkeel_source::test_tree::Tree;
fn observe(request: Request) -> serde_json::Value {
    serde_json::to_value(compile(request).ok().unwrap()).unwrap()
}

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
    let mut request = Request::new(tree.path());
    request.scope.tests.push("tests/f.test.ts".to_owned());
    let out = observe(request);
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
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../../fixtures/L-nest-realworld");
    let out = observe(Request::new(
        path.canonicalize().unwrap().to_str().unwrap().to_owned(),
    ));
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
            r#"{"extends":"@sindresorhus/tsconfig","include":["*.ts"]}"#,
            vec![],
            "TS6053",
        ),
        ("{}", vec!["../outside.test.ts"], "unavailable test"),
        ("{}", vec!["missing.test.ts"], "unavailable test"),
    ] {
        let project = Tree::new(&[
            ("tsconfig.json", config),
            ("entry.ts", "export function entry(){}"),
        ]);
        let mut request = Request::new(project.path());
        request.scope.tests = args.into_iter().map(str::to_owned).collect();
        assert!(
            compile(request)
                .err()
                .unwrap()
                .to_string()
                .contains(expected)
        );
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
    let out = observe(Request::new(root.path()));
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
    let out = observe(Request::new(project.path()));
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
                "declare const pick: Select; export function run(){return pick('k');}\n\
                 const a: 'a' = run();\nconst z: 'z' = run();",
            ),
        ]);
        let out = observe(Request::new(project.path()));
        let errors = out["declarations"]["provider"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["code"] == "TS2322")
            .map(|d| d["at"]["line"].as_u64().unwrap())
            .collect::<Vec<_>>();
        // Only the assignment to the other literal must fail.
        assert_eq!(errors, [if last == "a" { 3 } else { 2 }]);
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
    let out = observe(Request::new(project.path()));
    let count = |code: &str| {
        out["declarations"]["provider"]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|found| found["code"] == code)
            .count()
    };
    assert_eq!(count("TS2688"), 1);
    assert_eq!(count("TS2322"), 1);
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
        let out = observe(Request::new(project.path()));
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

#[test]
fn zod_3_24_2_refuses_both_removed_options_before_publication() {
    let project = Tree::new(&[
        (
            "tsconfig.json",
            include_str!("../../fixtures/compiler/zod/tsconfig.fixture.json"),
        ),
        (
            "configs/tsconfig.base.json",
            include_str!("../../fixtures/compiler/zod/configs/tsconfig.base.json"),
        ),
        ("src/main.ts", "function f() {} f();"),
    ]);
    for mode in [Mode::CodeIndex, Mode::Verification, Mode::Exports] {
        let mut request = Request::new(project.path());
        request.mode = mode;
        let errors = compile(request).err().unwrap().to_string();
        for code in ["TS5102:", "TS5108:"] {
            assert!(
                errors.lines().any(|line| line.starts_with(code)),
                "{errors}"
            );
        }
    }
}

#[test]
fn overload_alias_does_not_claim_all_signatures() {
    let tree = Tree::new(&[
        ("tsconfig.json", "{}"),
        (
            "impl.ts",
            "export function f(a: string): void;\nexport function f(a: number): void;\nexport function f(a: unknown): void {}",
        ),
        ("index.ts", "export { f as g } from './impl.js';"),
    ]);
    let mut request = Request::new(tree.path());
    request.mode = Mode::Exports;
    let out = observe(request);
    let doc = &out["declarations"];
    let rows = doc["symbols"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .filter(|r| r["name"] == "g" && r["alias"] == true)
            .count(),
        1
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r["name"] == "f")
            .map(|r| r["declaration"]["line"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(
        doc["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["cause"] == "alias_overloads_not_carried")
    );
}

#[test]
fn encoded_sources_keep_original_digests_and_compiler_text() {
    let text = "export const answer = 42;";
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("a.ts", "")]);
    let mut digests = std::collections::BTreeSet::new();
    for bytes in [
        format!("\u{feff}{text}").into_bytes(),
        format!("\u{feff}{text}")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
        format!("\u{feff}{text}")
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect(),
    ] {
        std::fs::write(tree.root.join("a.ts"), bytes).unwrap();
        let out = observe(Request::new(tree.path()));
        assert_eq!(out["declarations"]["symbols"][0]["name"], "answer");
        let mut source_tree = archkeel_source::SourceTree::new(&tree.path());
        source_tree.read("a.ts").unwrap();
        let digest = source_tree.input_digest("a.ts").unwrap();
        assert_eq!(out["inputs"][0]["sha256"], digest);
        assert!(digests.insert(digest.to_owned()));
    }
}

#[test]
fn large_declaration_documents_are_complete() {
    let source = (0..900)
        .map(|i| format!("export const value{i} = {i};\n"))
        .collect::<String>();
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("values.ts", &source)]);
    let out = observe(Request::new(tree.path()));
    assert_eq!(
        out["declarations"]["symbols"].as_array().unwrap().len(),
        900
    );
}

#[test]
#[ignore = "requires installed Studio dependencies"]
fn studio_typecheck() {
    check_project("../../../../studio", "src/application/main.tsx");
}

#[test]
fn uml_typecheck() {
    check_project("../../../../../fixtures/H-uml-typescript", "src/app.ts");
}

fn check_project(directory: &str, entry: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(directory)
        .canonicalize()
        .unwrap();
    let mut request = Request::new(root.to_str().unwrap().to_owned());
    request.scope.roots = vec!["src".to_owned()];
    let out = observe(request);
    assert_eq!(
        out["declarations"]["provider"]["diagnostics"],
        serde_json::json!([])
    );
    assert!(
        out["scan"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == entry)
    );
}

fn ping_rows(source: &str, mode: Mode) -> Vec<serde_json::Value> {
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("a.ts", source)]);
    let mut request = Request::new(tree.path());
    request.mode = mode;
    let out = observe(request);
    out["declarations"]["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["name"] == "ping")
        .cloned()
        .collect()
}

#[test]
fn a_nested_function_keeps_its_enclosing_function_as_parent() {
    let source = "function outer(): void {\n  function ping(x: string): string { return x }\n}\n";
    for mode in [Mode::CodeIndex, Mode::Verification] {
        let rows = ping_rows(source, mode);
        assert_eq!(rows.len(), 1, "{mode:?}");
        // Counter-example: a parentless row would read as the module-level `ping`.
        assert_eq!(rows[0]["parent"]["line"], 1, "{rows:?}");
    }
}

#[test]
fn a_module_function_and_a_nested_function_of_one_name_stay_apart() {
    let source = "function ping(x: string): string { return x }\n\
                  function outer(): void {\n  function ping(x: number): number { return x }\n}\n";
    for mode in [Mode::CodeIndex, Mode::Verification] {
        let rows = ping_rows(source, mode);
        let parentless: Vec<_> = rows
            .iter()
            .filter(|row| row.get("parent").is_none())
            .collect();
        assert_eq!(parentless.len(), 1, "{rows:?}");
        assert_eq!(parentless[0]["declaration"]["line"], 1);
        let nested: Vec<_> = rows
            .iter()
            .filter(|row| row.get("parent").is_some())
            .collect();
        assert_eq!(nested.len(), 1, "{rows:?}");
        assert_eq!(nested[0]["parent"]["line"], 2);
    }
}

#[test]
fn nested_owners_cover_methods_and_arrow_functions() {
    let source = "class C {\n  m(): void {\n    function ping(): void {}\n  }\n  ping(): void {}\n}\n\
                  const run = () => {\n  function ping(): void {}\n};\n";
    let rows = ping_rows(source, Mode::Verification);
    let mut parents: Vec<_> = rows
        .iter()
        .map(|row| row["parent"]["line"].as_u64())
        .collect();
    parents.sort();
    // The method `C.ping` has the class (line 1), the nested ones have the method (2) and the arrow (7).
    assert_eq!(parents, [Some(1), Some(2), Some(7)], "{rows:?}");
}

#[test]
fn a_nested_function_in_an_unpublished_scope_never_becomes_a_module_declaration() {
    let scopes = [
        "const o = { m() { function ping(): void {} } };",
        "class C { static { function ping(): void {} } }",
        "class C { get g(): number { function ping(): void {} return 1 } }",
        "export default function () { function ping(): void {} }",
    ];
    for scope in scopes {
        // The real module-level `ping` on line 1 must stay the only parentless `ping`.
        let source = format!("function ping(): void {{}}\n{scope}\n");
        for mode in [Mode::CodeIndex, Mode::Verification] {
            let rows = ping_rows(&source, mode);
            let module_level: Vec<_> = rows.iter().filter(|r| r.get("parent").is_none()).collect();
            assert_eq!(module_level.len(), 1, "{mode:?} {scope}: {rows:?}");
            assert_eq!(module_level[0]["declaration"]["line"], 1, "{scope}");
        }
        let alone = ping_rows(&format!("{scope}\n"), Mode::Verification);
        assert!(
            alone.iter().all(|r| r.get("parent").is_some()),
            "{scope}: {alone:?}"
        );
    }
}

#[test]
fn omission_uses_call_positions_and_the_rest_type() {
    let source = "export function read(this: void, first: number = 1, next: number, last: number = 2, opt?: number, ...more: number[]) {}
        export function required(...pair: [number, number]) {}";
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("a.ts", source)]);
    let out = observe(Request::new(tree.path()));
    let rows = out["declarations"]["symbols"].as_array().unwrap();
    let params = |name| &rows.iter().find(|r| r["name"] == name).unwrap()["parameters"];
    let read = params("read").as_array().unwrap();
    let omissions: Vec<_> = read.iter().map(|p| p["omittable"].as_bool()).collect();
    assert_eq!(
        omissions,
        [
            None,
            Some(false),
            Some(false),
            Some(true),
            Some(true),
            Some(true)
        ]
    );
    assert_eq!(params("required")[0]["omittable"], false);
}

/// The collector publishes the written forms that Eval compares as trees, and a form that it
/// does not represent as a name without a proven binding.
#[test]
fn written_types_are_published_as_checked_shapes() {
    let source = "export type Pair = readonly [string, number?];\n\
        export interface Box { items: ReadonlyArray<string>; by: Record<string, number> }\n\
        export const limit: number = 1;\n\
        export function f(a: string[], b: readonly string[], c: [string, number], \
        d: Map<string, number>, e: void, g: never, h: Set<number>): Promise<string | null> { return null as never }";
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("a.ts", source)]);
    let mut request = Request::new(tree.path());
    request.mode = Mode::Exports;
    let out = observe(request);
    let rows = out["declarations"]["symbols"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    let shape = |value: &serde_json::Value| value["shape"].as_str().unwrap().to_owned();
    let f = row("f");
    let params = f["parameters"].as_array().unwrap();
    let collection = |index: usize, name: &str, count: usize| {
        let found = &params[index]["shape"];
        assert_eq!(shape(found), "collection", "{index}");
        assert_eq!(found["name"], name, "{index}");
        assert_eq!(found["args"].as_array().unwrap().len(), count, "{index}");
    };
    collection(0, "list", 1);
    collection(1, "list", 1);
    collection(2, "tuple", 2);
    collection(3, "map", 2);
    collection(6, "set", 1);
    assert_eq!(params[4]["shape"]["shape"], "primitive");
    assert_eq!(params[4]["shape"]["name"], "unit");
    assert_eq!(params[4]["written"], "void");
    assert_eq!(params[5]["shape"]["binding"]["cause"], "unsupported_form");
    let returns = &f["returns"]["shape"];
    assert_eq!(shape(returns), "applied");
    assert_eq!(returns["head"]["binding"]["binding"], "builtin");
    assert_eq!(returns["head"]["binding"]["target"], "future");
    assert_eq!(returns["head"]["text"], "Promise");
    assert_eq!(row("limit")["shape"]["name"], "numeric");
}
