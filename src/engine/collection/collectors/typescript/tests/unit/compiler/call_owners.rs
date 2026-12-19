// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

use super::{Request, compile};
use archkeel_source::test_tree::Tree;

fn observe(request: Request) -> serde_json::Value {
    serde_json::to_value(compile(request).ok().unwrap()).unwrap()
}

fn calls_of(files: &[(&str, &str)]) -> (serde_json::Value, serde_json::Value) {
    let mut all = vec![(
        "tsconfig.json",
        r#"{"compilerOptions":{"module":"ES2022","target":"ES2022"},"include":["src"]}"#,
    )];
    all.extend_from_slice(files);
    let tree = Tree::new(&all);
    let out = observe(Request::new(tree.path()));
    (
        out["declarations"]["calls"].clone(),
        out["declarations"]["symbols"].clone(),
    )
}

fn call_of<'a>(calls: &'a serde_json::Value, expression: &str) -> &'a serde_json::Value {
    calls
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["expression"] == expression)
        .unwrap()
}

#[test]
fn a_method_of_an_object_literal_owns_its_calls() {
    let (calls, symbols) = calls_of(&[(
        "src/a.ts",
        "export function help(x: number): number { return x }\n\
         export const traps = {\n  get(x: number): number { return help(x) },\n}\n",
    )]);
    let call = call_of(&calls, "help");
    assert!(call["target"].is_object());
    let get = symbols
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "get")
        .unwrap();
    assert_eq!(call["caller"], get["declaration"]);
}

#[test]
fn a_let_function_is_a_target_until_its_file_writes_it() {
    let (calls, _) = calls_of(&[
        (
            "src/a.ts",
            "export let kept = (x: number): number => x\n\
             export let moved = (x: number): number => x\n\
             moved = (x: number): number => x + 1\n\
             export let shorthand = (x: number): number => x\n\
             export let cast = (x: number): number => x\n\
             ;(cast as unknown) = (x: number): number => x + 1\n\
             export var twice = (x: number): number => x\n\
             export var twice = (x: number): number => x + 1\n\
             export namespace N { export let inner = (x: number): number => x }\n\
             ;({ shorthand } = { shorthand: (x: number): number => x + 1 })\n",
        ),
        (
            "src/b.ts",
            "import { kept, moved, shorthand, cast, twice, N } from './a.js'\n\
             export function use(): number { return kept(1) + moved(2) + shorthand(3) + cast(4) + twice(6) + N.inner(5) }\n",
        ),
    ]);
    assert!(call_of(&calls, "kept")["target"].is_object());
    let moved = call_of(&calls, "moved");
    assert!(moved["target"].is_null());
    assert_eq!(moved["unresolved"], "target_not_indexed");
    assert!(call_of(&calls, "shorthand")["target"].is_null());
    assert!(call_of(&calls, "cast")["target"].is_null());
    assert!(call_of(&calls, "twice")["target"].is_null());
    assert!(call_of(&calls, "N.inner")["target"].is_null());
}

#[test]
fn each_unresolved_call_keeps_its_own_cause() {
    let (calls, _) = calls_of(&[(
        "src/a.ts",
        "export function use(items: number[], f: any): void {\n  items.push(1)\n  f()\n  new Set<number>()\n}\n",
    )]);
    assert_eq!(
        call_of(&calls, "items.push")["unresolved"],
        "target_not_indexed"
    );
    assert_eq!(call_of(&calls, "f")["unresolved"], "untyped_callee");
    assert_eq!(call_of(&calls, "Set")["unresolved"], "constructor_mismatch");
}

#[test]
fn typed_const_calls_keep_the_implementation_anchor() {
    let (calls, symbols) = calls_of(&[
        (
            "src/a.ts",
            "export type Invoke = (x: number) => number;
             export const implementation = (x: number): number => x;
             export const alias: Invoke = implementation;
             export const make = (offset: number): Invoke => {
                 let captured = offset;
                 captured += 1;
                 return (x: number) => x + captured;
             };
             export const produced: Invoke = make(1);
             export const choose = (flag: boolean): Invoke =>
                 flag ? implementation : (x: number) => x - 1;
             export const ambiguous: Invoke = choose(true);
             export let mutable: Invoke = implementation;",
        ),
        (
            "src/b.ts",
            "import { alias, produced, ambiguous, mutable } from './a.js';
             export function use(): number {
                 return alias(1) + produced(2) + ambiguous(3) + mutable(4)
             }",
        ),
    ]);
    let symbol = |prefix: &str| {
        symbols
            .as_array()
            .unwrap()
            .iter()
            .find(|row| {
                row["name"]
                    .as_str()
                    .is_some_and(|name| name.starts_with(prefix))
            })
            .unwrap()
    };
    assert_eq!(
        call_of(&calls, "alias")["target"],
        symbol("implementation")["declaration"]
    );
    assert_eq!(
        call_of(&calls, "produced")["target"],
        symbol("<callback>")["declaration"]
    );
    assert!(call_of(&calls, "ambiguous")["target"].is_null());
    assert!(call_of(&calls, "mutable")["target"].is_null());
}

#[test]
fn typed_namespace_properties_do_not_prove_a_callable_value() {
    let (calls, _) = calls_of(&[
        (
            "src/a.ts",
            "export type Handler = () => number;
             export const run: Handler = () => 1;",
        ),
        (
            "src/b.ts",
            "export function use(mod: typeof import('./a.js')) {
                 const f = mod.run;
                 return mod.run() + f();
             }
             export function invoke() { return use({run: () => 2}) }",
        ),
    ]);
    assert!(call_of(&calls, "mod.run")["target"].is_null());
    assert!(call_of(&calls, "f")["target"].is_null());
}
