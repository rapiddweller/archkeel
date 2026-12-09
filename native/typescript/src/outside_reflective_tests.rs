// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A reflective write (`Object.assign`, `Reflect.set`, ...) is a runtime window unless its target is a value that
//! the module itself creates and that no rebinding changes. A parameter can be the global object: `write(window)`.

fn effects(source: &str) -> usize {
    let mut parsers = crate::syntax::Parsers::new();
    let parsed = crate::parse::parse(&mut parsers, "src/a.ts", source.as_bytes());
    assert!(parsed.first_error.is_none(), "{source}");
    parsed.global_writes.len() + parsed.global_accesses.len() + parsed.dynamic_operations.len()
}

fn reflective_windows(source: &str) -> usize {
    let mut parsers = crate::syntax::Parsers::new();
    let parsed = crate::parse::parse(&mut parsers, "src/a.ts", source.as_bytes());
    assert!(parsed.first_error.is_none(), "{source}");
    parsed.global_writes.len() + parsed.dynamic_operations.len()
}

#[test]
fn a_reflective_write_on_a_local_literal_is_no_window() {
    for source in [
        "export {}; const o = {}; Object.assign(o, { x: 1 });",
        "export {}; const o = {}; Reflect.set(o, 'x', 1);",
        "export {}; const o = []; Object.defineProperty(o, 'x', { value: 1 });",
        "export {}; Object.assign({}, { x: 1 });",
        "export {}; const o = {}; Object.setPrototypeOf(o, null);",
        "export {}; const o = {}; o.__defineGetter__('x', () => 1);",
        "export {}; const o = {}; o.__defineSetter__('x', () => {});",
    ] {
        assert_eq!(effects(source), 0, "{source}");
    }
}

#[test]
fn a_reflective_write_on_an_unproven_receiver_is_a_window() {
    for source in [
        "export function write(f) { Object.assign(f, { x: 1 }); }",
        "export function write(f: Record<string, unknown>) { Object.assign(f, { x: 1 }); }",
        "export function write(f) { Reflect.set(f, 'x', 1); }",
        "export function write(f: object) { Object.defineProperty(f, 'x', { value: 1 }); }",
        "export function write(f) { Reflect.defineProperty(f, 'x', { value: 1 }); }",
        "export function write(f, p) { Object.setPrototypeOf(f, p); }",
        "export function write(f) { Object.defineProperties(f, { x: { value: 1 } }); }",
        "export const write = (f: object) => Object.assign(f, { x: 1 });",
        "export function write(f: object, g: () => number) { f.__defineGetter__('x', g); }",
        "export function write(f: object, g: (v: number) => void) { f.__defineSetter__('x', g); }",
        "export function write(f: object) { window.Object.assign(f, { x: 1 }); }",
        "export function write(f: object) { globalThis.Reflect.set(f, 'x', 1); }",
        "export function write(f: object) { globalThis.Object.defineProperty(f, 'x', { value: 1 }); }",
        "export function write(o: unknown) { const Object = o as typeof globalThis.Object; Object.assign(x, { a: 1 }); }",
        "import { f } from './dep'; Object.assign(f, { x: 1 });",
        "export {}; const o = {}; const alias = o; Object.assign(alias, { x: 1 });",
        "export {}; const { o } = { o: window }; Object.assign(o, { x: 1 });",
        "export {}; const [o] = [window]; Reflect.set(o, 'x', 1);",
        "export {}; const { o } = { o: window }; o.x = 1;",
        "export function write() { Object.assign(make(), { x: 1 }); }",
        "export function write(a) { Object.assign(a.b, { x: 1 }); }",
        "export class C { write() { Object.assign(this, { x: 1 }); } }",
        "export {}; let o = {}; o = window; Object.assign(o, { x: 1 });",
        "export {}; Object.assign(window, { x: 1 });",
    ] {
        assert!(reflective_windows(source) > 0, "{source}");
    }
}

#[test]
fn mutating_a_fresh_local_into_an_unproven_receiver_opens_a_window() {
    let safe = "export {}; const o = {}; Object.assign(o, { x: 1 });";
    let param = "export function write(o: object) { Object.assign(o, { x: 1 }); }";
    let destructured = "export {}; const { o } = { o: {} }; Object.assign(o, { x: 1 });";
    assert_eq!(reflective_windows(safe), 0);
    assert!(reflective_windows(param) > 0);
    assert!(reflective_windows(destructured) > 0);
}
