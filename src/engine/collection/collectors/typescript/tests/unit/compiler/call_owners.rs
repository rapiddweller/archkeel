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

/// The name of the row that owns the one call of `check` on `line`, or `None` for a lost call.
fn owner_on(source: &str, line: u64) -> Option<String> {
    let (calls, symbols) = calls_of(&[("src/a.ts", source)]);
    let mut found = (calls.as_array().unwrap().iter())
        .filter(|call| call["expression"] == "check" && call["site"]["line"] == line);
    let call = found.next()?;
    assert!(found.next().is_none(), "{calls}");
    let mut owners =
        (symbols.as_array().unwrap().iter()).filter(|row| row["declaration"] == call["caller"]);
    let owner = owners.next().unwrap();
    assert!(owners.next().is_none(), "{symbols}");
    Some(owner["name"].as_str().unwrap().to_owned())
}

#[test]
fn a_method_of_an_object_that_no_variable_holds_owns_its_calls() {
    for (object, owner) in [
        ("use({ get() { return check() } })", "get ["),
        ("export default { get() { return check() } }", "get ["),
        ("const o = { inner: { get() { return check() } } }", "get ["),
        (
            "function f() { return { get() { return check() } } }",
            "get [",
        ),
        ("use({ ...base, get() { return check() } })", "get ["),
        ("use({ async get() { return check() } })", "get ["),
        // The written form names a computed or quoted method. It states no value of the key.
        ("use({ [key]() { return check() } })", "[key] ["),
        ("use({ ['get']() { return check() } })", "['get'] ["),
        ("use({ 'get'() { return check() } })", "'get' ["),
        (
            "use({ [key]() { return { get() { return check() } } } })",
            "get [",
        ),
        // Main names these already. They keep their row.
        ("use({ get size() { return check() } })", "get size ["),
        ("use({ set size(_: number) { check() } })", "set size ["),
        ("use({ get: () => check() })", "<callback> ["),
        (
            "use({ get: function () { return check() } })",
            "<callback> [",
        ),
    ] {
        let source = format!(
            "function check() {{ return 1 }}\ndeclare function use(o: object): void\n\
             declare const base: object, key: string\n{object}\n"
        );
        let found = owner_on(&source, 4);
        assert!(
            found.as_ref().is_some_and(|name| name.starts_with(owner)),
            "{object}: {found:?}"
        );
    }
}

/// An owner row that exists is better than a location: the variable and the class keep their methods.
#[test]
fn a_method_with_an_owner_row_keeps_its_name() {
    for object in [
        "const o = { get() { return check() } }",
        "class C { get() { return check() } }",
        "function f() { const o = { get() { return check() } }; return o }",
    ] {
        let source = format!("function check() {{ return 1 }}\n{object}\n");
        assert_eq!(owner_on(&source, 2).as_deref(), Some("get"), "{object}");
    }
}

/// A call without a certain owner is lost. It never goes to another function.
#[test]
fn a_method_in_a_scope_without_a_row_gives_no_wrong_caller() {
    for object in [
        "export default function () { use({ get() { return check() } }) }",
        "class C { static { use({ get() { return check() } }) } }",
    ] {
        let source = format!(
            "function check() {{ return 1 }}\ndeclare function use(o: object): void\n{object}\n"
        );
        assert_eq!(owner_on(&source, 3), None, "{object}");
    }
}

#[test]
fn two_unheld_methods_and_a_class_method_of_one_name_stay_apart() {
    let source = "function check() { return 1 }\ndeclare function use(o: object): void\n\
                  use({ get() { return check() } })\n\
                  use({ get() { return check() } })\n\
                  class C { get() { return check() } }\n\
                  function get() { return check() }\n";
    let owners: Vec<_> = (3..=6)
        .map(|line| owner_on(source, line).unwrap())
        .collect();
    assert!(owners[0].starts_with("get [3:"), "{owners:?}");
    assert!(owners[1].starts_with("get [4:"), "{owners:?}");
    assert_eq!(owners[2..], ["get", "get"]);
    let (_, symbols) = calls_of(&[("src/a.ts", source)]);
    // Only the function on line 6 is a declaration `get` of the module.
    let module: Vec<_> = (symbols.as_array().unwrap().iter())
        .filter(|row| row["name"] == "get" && row.get("parent").is_none())
        .collect();
    assert_eq!(module.len(), 1, "{module:?}");
    assert_eq!(module[0]["declaration"]["line"], 6);
}

/// The argument of the outer call belongs to the function, the method body to the method.
#[test]
fn a_call_beside_the_method_keeps_the_enclosing_function() {
    let source = "function check() { return 1 }\ndeclare function use(o: object): void\n\
                  function f() {\n  use({\n    size: check(),\n    get() { return check() },\n  })\n}\n";
    assert_eq!(owner_on(source, 5).as_deref(), Some("f"));
    assert!(owner_on(source, 6).unwrap().starts_with("get [6:"));
}

/// The method is a caller only. The compiler can give two objects one type and name one method.
#[test]
fn an_unheld_method_is_no_target() {
    let (calls, _) = calls_of(&[(
        "src/a.ts",
        "declare const flag: boolean\n\
         function make() { return { get() { return 1 } } }\n\
         const either = flag ? { get() { return 1 } } : { get() { return 2 } }\n\
         export function run() { return make().get() + either.get() }\n",
    )]);
    for callee in ["make().get", "either.get"] {
        let call = call_of(&calls, callee);
        assert!(call["target"].is_null(), "{call}");
        assert_eq!(call["unresolved"], "target_not_indexed");
    }
    assert!(call_of(&calls, "make")["target"].is_object());
}

/// A named function in the method has an owner row now, so it has a row and is a target.
#[test]
fn a_named_function_in_an_unheld_method_keeps_the_method_as_parent() {
    let source = "function check() { return 1 }\ndeclare function use(o: object): void\n\
                  use({ get() {\n  function inner() { return check() }\n  return inner()\n} })\n";
    assert_eq!(owner_on(source, 4).as_deref(), Some("inner"));
    let (calls, symbols) = calls_of(&[("src/a.ts", source)]);
    let inner = (symbols.as_array().unwrap().iter())
        .find(|row| row["name"] == "inner")
        .unwrap();
    let call = call_of(&calls, "inner");
    assert_eq!(call["target"], inner["declaration"]);
    // The method is the caller of `inner` and its parent.
    assert_eq!(call["caller"], inner["parent"]);
    assert_eq!(inner["parent"]["line"], 3);
}

/// A verification run has no location rows, so no rule reads this change.
#[test]
fn a_verification_run_publishes_no_row_for_an_unheld_method() {
    let source = "export function kept() { return 1 }\ndeclare function use(o: object): void\n\
                  use({ get() { function inner() { return 1 } return inner() } })\n";
    let tree = Tree::new(&[("tsconfig.json", "{}"), ("a.ts", source)]);
    let mut request = Request::new(tree.path());
    request.mode = super::Mode::Verification;
    let out = observe(request);
    let symbols = out["declarations"]["symbols"].as_array().unwrap();
    let names: Vec<_> = symbols.iter().map(|row| &row["name"]).collect();
    assert_eq!(names, ["kept"]);
}

/// Each call as `expression line -> caller`, where the caller is a symbol name or `file`.
fn callers(files: &[(&str, &str)]) -> Vec<String> {
    let (calls, symbols) = calls_of(files);
    let symbols = symbols.as_array().unwrap();
    let mut found: Vec<_> = calls
        .as_array()
        .unwrap()
        .iter()
        .map(|call| {
            let caller = &call["caller"];
            let name = if caller.is_null() {
                "file".to_owned()
            } else {
                let row = symbols
                    .iter()
                    .find(|row| &row["declaration"] == caller)
                    .unwrap();
                row["name"].as_str().unwrap().to_owned()
            };
            format!(
                "{} {} -> {name}",
                call["expression"].as_str().unwrap(),
                call["site"]["line"]
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_file_runs_its_top_level_calls_and_a_class_runs_its_field_initializers() {
    let found = callers(&[(
        "src/a.ts",
        "export function f(x: number): number { return x }\n\
         export const top = f(1)\n\
         export const items = [1].map((z) => f(z))\n\
         export class K {\n  static s = f(2)\n  i = f(3)\n  static { f(4) }\n}\n\
         ;(() => f(5))()\n\
         export enum E { A = f(6) }\n\
         export namespace N { export const n = f(7) }\n\
         if (top > 0) { f(8) }\n\
         export function outer(): number { class L { j = f(9); static t = f(10) }; return 0 }\n",
    )]);
    assert_eq!(
        found,
        [
            "(() => f(5)) 9 -> file",
            "[1].map 3 -> file",
            "f 10 -> file",
            "f 11 -> file",
            "f 12 -> file",
            "f 13 -> L",
            "f 13 -> outer",
            "f 2 -> file",
            "f 3 -> <callback> [3:29]",
            "f 5 -> file",
            "f 6 -> K",
            "f 7 -> file",
            "f 9 -> <callback> [9:2]",
        ]
    );
}

#[test]
fn a_call_in_a_body_without_a_definition_never_moves_to_an_outer_definition() {
    // A class expression has no row, so neither its field initializer nor the arrow of its field
    // is a recorded caller. `wrap` does not run `f`; only the object that it returns does.
    let found = callers(&[(
        "src/a.ts",
        "export function f(x: number): number { return x }\n\
         export function wrap(): unknown { return class { l = f(1); q = () => f(2) } }\n\
         export const C = class { i = f(3) }\n",
    )]);
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn only_a_function_or_a_method_caller_keeps_a_compiler_target() {
    // Admission links a compiler target only between functions and methods. A call in a class body
    // or at file level stays open with its reason, and the reply stays admissible.
    let (calls, _) = calls_of(&[(
        "src/a.ts",
        "export function f(): string { return 'a'; }\n\
         export const top = f();\n\
         export function g(): string { return f(); }\n\
         export function dec(_: string) { return (c: unknown) => c; }\n\
         @dec(f())\n\
         export class K {\n\
           i = f();\n\
           static s = f();\n\
           [f()]() { return f(); }\n\
         }\n",
    )]);
    let mut found: Vec<_> = calls
        .as_array()
        .unwrap()
        .iter()
        .map(|call| {
            (
                call["site"]["line"].as_u64().unwrap(),
                call["expression"].as_str().unwrap().to_owned(),
                call["caller"].is_null(),
                call["target"].is_null(),
                call["unresolved"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    found.sort();
    let open = |line, expression: &str, file| {
        (
            line,
            expression.to_owned(),
            file,
            true,
            "outside_function".to_owned(),
        )
    };
    let linked = |line| (line, "f".to_owned(), false, false, String::new());
    assert_eq!(
        found,
        [
            open(2, "f", true),
            linked(3),
            open(5, "dec", true),
            open(5, "f", true),
            open(7, "f", false),
            open(8, "f", true),
            linked(9),
            open(9, "f", true),
        ]
    );
}
