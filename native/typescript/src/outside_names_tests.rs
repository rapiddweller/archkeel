// Archkeel
// Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
// SPDX-License-Identifier: MIT

//! A property write on a function object that a binding names stays inside the module; every other receiver of
//! unknown origin stays a runtime window (the generated validators write `validate.errors = [...]`).

fn runtime_effects(source: &str) -> (usize, usize, usize) {
    let mut parsers = crate::syntax::Parsers::new();
    let parsed = crate::parse::parse(&mut parsers, "src/a.ts", source.as_bytes());
    assert!(parsed.first_error.is_none(), "{source}");
    (
        parsed.global_writes.len(),
        parsed.global_accesses.len(),
        parsed.dynamic_operations.len(),
    )
}

#[test]
fn a_property_write_on_a_declared_function_is_no_window() {
    for source in [
        "export {}; function validate(d) { return d; } validate.errors = [];",
        "export {}; function validate(d) { validate.errors = [{ at: d }]; return false; }",
        "export {}; const validate = (d) => d; validate.errors = null;",
        "export {}; const validate = function (d) { return d; }; validate.evaluated = { props: true };",
        "export {}; function* walk() {} walk.count = 1;",
    ] {
        assert_eq!(runtime_effects(source), (0, 0, 0), "{source}");
    }
}

#[test]
fn a_receiver_that_may_be_another_object_stays_a_window() {
    for source in [
        // The name is rebound, so the receiver can be any object.
        "export {}; function f() {} f = window.target; f.errors = [];",
        "export {}; let f = () => 1; f = window.target; f.errors = [];",
        // Two declarations of one name: no single function.
        "export {}; function f() {} function f() {} f.errors = [];",
        // A parameter, an alias read from a member and a call result have an unknown origin.
        "export {}; function g(f) { f.errors = []; }",
        "export {}; function f() {} function g() { const e = f.evaluated; e.props = 1; }",
        "export {}; const e = make(); e.props = 1;",
        // The computed form of the write on an unknown receiver.
        "export {}; function g(f, key) { f[key] = 1; }",
    ] {
        let (_, accesses, dynamic) = runtime_effects(source);
        assert!(accesses + dynamic > 0, "{source}");
    }
}

#[test]
fn a_function_name_in_an_eval_scope_stays_a_window() {
    let source = "export {}; function f() {} function g(code) { eval(code); f.errors = []; }";
    let (_, accesses, dynamic) = runtime_effects(source);
    assert!(accesses + dynamic > 0, "{source}");
}

#[test]
fn react_use_ref_current_write_is_local_while_counter_examples_stay_windows() {
    for safe in [
        "import { useRef } from 'react'; export function f() { const r = useRef(0); r.current = 1; ++r.current; }",
        "import { useRef as mk } from 'react'; export function f() { const r = mk<number>(0); r.current += 1; }",
        "import React from 'react'; export function f() { const r = React.useRef<unknown>(null); r.current = {}; }",
        "import * as React from 'react'; export function f() { const r = React.useRef(0); r.current = 2; }",
    ] {
        assert_eq!(runtime_effects(safe), (0, 0, 0), "{safe}");
    }
    for unsafe_write in [
        // Writing deeper into `.current.x` can mutate a stored global/DOM object.
        "import { useRef } from 'react'; export function f() { const r = useRef(window); r.current.evil = 1; }",
        // Computed property or non-`.current` member on the ref object stays a window.
        "import { useRef } from 'react'; export function f(k: string) { const r = useRef({}); r[k] = 1; }",
        "import { useRef } from 'react'; export function f() { const r = useRef({}); (r as any).other = 1; }",
        // Reflective mutation on `.current` stays a window.
        "import { useRef } from 'react'; export function f() { const r = useRef({}); Object.assign(r.current, { a: 1 }); }",
        // Reassigned ref, shadowed `useRef`, or non-react import stays a window.
        "import { useRef } from 'react'; export function f() { let r = useRef(0); r = window as any; r.current = 1; }",
        "import { useRef } from 'react'; export function f(useRef: any) { const r = useRef(0); r.current = 1; }",
        "import { useRef } from './fake'; export function f() { const r = useRef(0); r.current = 1; }",
        // Destructured `.current` or eval scope stays a window.
        "import { useRef } from 'react'; export function f() { const { current } = useRef({} as any); current.x = 1; }",
        "import { useRef } from 'react'; export function f() { eval('0'); const r = useRef(0); r.current = 1; }",
    ] {
        let (_, accesses, dynamic) = runtime_effects(unsafe_write);
        assert!(accesses + dynamic > 0, "{unsafe_write}");
    }
}
