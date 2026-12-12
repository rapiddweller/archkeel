# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The open forms of the script-global rule give no PASS (#880, AD-508).

Consumer: `archkeel validate` on a TypeScript project, through the release core. A module file of
`b` holds one form, and `a` calls `window.open()`: the form can replace `open` or run code, so
the rule must give UNKNOWN. Each plant gave PASS before AD-508, except the group `PINNED`, which
was a gap already and stays one. The group `PRECISION` must keep its PASS: the closure is not a
blanket refusal of computed keys, patterns, `this` or `location`.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from test_cli_native_global_writes import MODULE, _project, _verdict

pytestmark = pytest.mark.usefixtures("typescript_compiler")

DECLARE = "declare const k: string, x: any, g: any, el: any, e: any, t: string, o: any;\n"
LISTEN = "\naddEventListener('load', new C().m);"

# Group 1: a write through `this` of a class method. A caller can extract the method (AD-460).
METHOD_THIS = {
    "assign": "class C { m(this: any) { this[k] = 1; } }" + LISTEN,
    "no-this-parameter": "class C { m() { (this as any)[k] = 1; } }" + LISTEN,
    "compound": "class C { m(this: any) { this[k] += 1; } }" + LISTEN,
    "update": "class C { m(this: any) { this[k]++; } }" + LISTEN,
    "delete": "class C { m(this: any) { delete this[k]; } }" + LISTEN,
    "array-pattern": "class C { m(this: any) { [this[k]] = [1]; } }" + LISTEN,
    "object-pattern": "class C { m(this: any) { ({ a: this[k] } = x); } }" + LISTEN,
    "for-of": "class C { m(this: any) { for (this[k] of g) {} } }" + LISTEN,
    "static": "class C { static m(this: any) { this[k] = 1; } }\naddEventListener('load', C.m);",
    "accessor": (
        "class C { get v(): any { (this as any)[k] = 1; return 1; } }\nexport const c = new C();"
    ),
}

# Group 2: a call through a key that is built at run time, on a value that is no data.
KEY_CALL = {
    "parameter": "o[k](t);",
    "global-function": "Object[k](t)();",
    "constructed": "new o[k](t);",
    "import-namespace": "import * as ns from 'node:fs';\nns[k](t);",
    "tagged": "o[k]`code`;",
    "wrapped": "(o[k] as any)(t);",
    "constructed-wrapped": "new (o[k] as any)(t);",
    "optional": "o?.[k](t);",
    "call-member": "o[k].call(null, t);",
    "bind-member": "o[k].bind(null, t)();",
    "method-this": "class C { m(this: any) { this[k](t); } }" + LISTEN,
}

# Group 3: a reflection with a key that is built at run time can reach `constructor`.
REFLECTION = {
    "descriptor": "Object.getOwnPropertyDescriptor(() => {}, k)!.value(t)();",
    "descriptors": "Object.getOwnPropertyDescriptors(() => {})[k].value(t)();",
}

# Group 4: a value that is no literal can be a `javascript:` URL, which runs in this page.
LOCATION = {
    "assign": "location.assign(t);",
    "replace": "location.replace(t);",
    "href": "location.href = t;",
    "href-compound": "location.href += t;",
    "window-location": "window.location = t as any;",
    "document-location": "document.location = t as any;",
    "string-key-call": "location['assign'](t);",
    "runtime-key-call": "location[k](t);",
    "string-key-href": "location['href'] = t;",
    "runtime-key-write": "location[k] = t;",
    "document-string-key": "document['location'].assign(t);",
    "open-self": "open(t, '_self');",
    "window-open-self": "window.open(t, '_self');",
    "open-named": "open(t, k);",
}

# Group 5: a pattern that takes a window member out of a value binds a window (AD-492).
PATTERN = {
    "declaration": "const { source } = e;\nsource[k] = 1;",
    "parameter": "const h = ({ view }: any) => { view[k] = 1; };\nh(e);",
    "parameter-alias": "const h = ({ source: s }: any) => { s[k] = 1; };\nh(e);",
    "for-of": "for (const { view } of g) { view[k] = 1; }",
    "default-value": "const { view = x } = e;\nview[k] = 1;",
    "catch-clause": "try { g(); } catch ({ view }: any) { view[k] = 1; }",
    "string-key": "const { 'view': v } = e;\nv[k] = 1;",
    "assignment-in-for-of": "let v: any;\nfor ({ source: v } of g) { v[k] = 1; }",
    "window-name": "const { top } = e;\ntop[k] = 1;",
}

# Group 6: a gap before AD-508, kept as a gap (a pin and no code).
# Sound data exemption: follow-up. A computed lookup and call on a local literal is a gap like
# any other (AD-508): the exemption failed its proof twice and was removed.
PINNED = {
    "data-literal": "const table = { a: () => 1 };\ntable[k as 'a']();",
    "data-method": "const table = { a() { return 1; } };\ntable[k as 'a']();",
    "data-call": "const on: any = { a() {} };\nexport const go = (key: string) => on[key]();",
    "html-string-key": "el['innerHTML'] = t;",
    "html-template-key": "el[`innerHTML`] = t;",
    "html-outer-key": "el['outerHTML'] = t;",
    "html-srcdoc-key": "el['srcdoc'] = t;",
    "eval-string-key": "x['eval'](t);",
    "eval-template-key": "x[`eval`](t);",
    "function-string-key": "x['Function'](t)();",
    "scheme-tab": "el.src = 'java\\tscript:open=1';",
    "scheme-newline": "el.href = 'java\\nscript:open=1';",
    "scheme-leading-control": "el.href = '\\u0001javascript:open=1';",
    "scheme-leading-space": "el.href = ' javascript:open=1';",
    "scheme-upper-case": "el.href = 'JAVASCRIPT:open=1';",
    "scheme-raw-tab": "el.src = 'java\tscript:open=1';",
    "scheme-template": "el.href = `java\\tscript:open=1`;",
    "scheme-attribute": "el.setAttribute('href', 'java\\tscript:open=1');",
    "scheme-open-literal": "open('java\\tscript:open=1', '_self');",
    "scheme-location-literal": "location.href = 'java\\tscript:open=1';",
    "method-eval": "class C { m(this: any) { this.eval(t); } }" + LISTEN,
    "method-function": "class C { m(this: any) { this.Function(t)(); } }" + LISTEN,
    "handle-event": (
        "class C { handleEvent() { (this as any).eval(t); } }\n"
        "addEventListener('load', new C() as any);"
    ),
    "bound-method": "class C { m() { (this as any).eval(t); } }" + LISTEN,
    "this-alias": "class C { m() { const s: any = this; s.eval(t); } }" + LISTEN,
    "this-write": "class C { m() { (this as any).open = 1; } }" + LISTEN,
    "destructured-eval": "const { view } = e;\nview.eval(t);",
    "pattern-assignment": "let w: any;\n({ view: w } = e);\nw.eval(t);",
    "nested-pattern": "const { a: { view } } = e;\nview.eval(t);",
    "rest-pattern": "const { ...r } = e;\nr.view[k] = 1;",
    "reflect-get": "Reflect.get(() => {}, k)(t)();",
    "reflect-alias": "const R = Reflect;\nR.get(() => {}, k);",
    "reflect-stored": "const get = Reflect.get;\nget(() => {}, k);",
    "reflect-namespace-key": "Reflect[k](() => {}, k);",
    "reflect-descriptor": "Reflect.getOwnPropertyDescriptor(() => {}, k)!.value(t)();",
    "reflect-literal-method": "Reflect['getOwnPropertyDescriptor'](() => {}, k);",
}

# Review of #1170: each form below gave PASS or a reading that the PR called safe.
REVIEW_OPEN = {
    "blank-target": "open(t, '_blank');",
    "no-target": "open(t);",
    "window-open": "window.open(t);",
    "spread-arguments": "open(...[t, '_self']);",
    "comma-callee": "(0, open)(t, '_self');",
    "condition-callee": "(x ? open : g)(t, '_self');",
}
REVIEW_DATA = {
    "proto-literal": "const table = { __proto__: () => 1 };\ntable[k](t)();",
    "proto-write": "const table: any = { a: 1 };\ntable.__proto__ = () => 1;\ntable[k](t)();",
    "proto-key-write": "const table: any = { a: 1 };\ntable[k + '_'] = () => 1;\ntable[k](t)();",
    "set-prototype": (
        "const table = { a: 1 };\nObject.setPrototypeOf(table, () => 1);\ntable[k as 'a'](t);"
    ),
    "assigned-from": "const table = { a: 1 };\nObject.assign(table, x);\ntable[k as 'a'](t);",
    "alias": (
        "const table = { a: 1 };\nconst same: any = table;\nsame.__proto__ = () => 1;\n"
        "table[k as 'a'](t);"
    ),
    "exported": "export const table = { a: 1 };\ntable[k as 'a'](t);",
    "method": (
        "const table: any = { m() { (this as any).__proto__ = () => 1; } };\n"
        "table.m();\ntable[k](t)();"
    ),
    "function-value": (
        "const table: any = { f: function () { (this as any).__proto__ = () => 1; } };\n"
        "table.f();\ntable[k](t)();"
    ),
    "spread": "const table = { ...x };\ntable[k](t);",
    "passed": "const table = { a: 1 };\ng(table);\ntable[k as 'a'](t);",
    "inline-proto": "({ __proto__: () => 1 } as any)[k](t);",
}
REVIEW_DATA_AGAIN = {
    "inherited-sort": "const xs: any = [() => 1];\nxs.sort().__proto__ = () => 1;\nxs[k](t)();",
    "value-of-set-prototype": (
        "const table = { a: 1 };\nObject.setPrototypeOf(table.valueOf(), () => 1);\n"
        "table[k as 'a'](t);"
    ),
    "value-of-write": (
        "const table: any = { a: 1 };\ntable.valueOf().__proto__ = () => 1;\ntable[k](t)();"
    ),
    "result-passed": "const table: any = { a: 1 };\ng(table[k]());\ntable[k](t)();",
    "super-write": (
        "const table: any = { m() { super.__proto__ = () => 1; } };\ntable.m();\ntable[k](t)();"
    ),
    "super-getter": (
        "const table: any = { get g() { super.__proto__ = () => 1; return 1; } };\n"
        "table.g;\ntable[k](t)();"
    ),
    "super-arrow": (
        "const table: any = { m() { return () => { super.__proto__ = () => 1; }; } };\n"
        "table.m()();\ntable[k](t)();"
    ),
    "super-return": (
        "const table: any = { m() { return super.valueOf(); } };\ng(table.m());\ntable[k](t)();"
    ),
    "escaped-string-key": "const table: any = { '\\u005f_proto__': () => 1 };\ntable[k](t)();",
    "escaped-identifier-key": "const table: any = { \\u005f_proto__: () => 1 };\ntable[k](t)();",
    "escaped-brace-key": "const table: any = { '\\u{5f}_proto__': () => 1 };\ntable[k](t)();",
    "export-clause": "const table = { a: 1 };\nexport { table };\ntable[k as 'a'](t);",
    "export-default": "const table = { a: 1 };\nexport { table as default };\ntable[k as 'a'](t);",
}
REVIEW_SUPER = {
    "super-key": "class B {}\nclass C extends B { m() { (super[k as 'x'] as any) = 1; } }" + LISTEN,
    "this-alias": "class C { m() { const self: any = this; self[k] = 1; } }" + LISTEN,
    "this-alias-cast": "class C { m() { const self = this as any; self[k] = 1; } }" + LISTEN,
}
REVIEW_CALLEE = {
    "comma": "(0, o[k])(t);",
    "condition": "(x ? o[k] : g)(t);",
    "logical-or": "(o[k] || g)(t);",
    "nullish": "(o[k] ?? g)(t);",
    "await": "(async () => { (await o[k])(t); })();",
    "string-call": "o[k]['call'](null, t);",
    "string-apply": "o[k][`apply`](null, [t]);",
    "string-bind": "o[k]['bind'](null, t)();",
}
REVIEW_REFLECTION = {
    "call-on-method": "Object.getOwnPropertyDescriptor.call(Object, () => {}, k);",
    "object-alias": "const O = Object;\nO.getOwnPropertyDescriptor(() => {}, k);",
    "pattern-method": "const { getOwnPropertyDescriptor: d } = Object;\nd(() => {}, k);",
    "stored-method": "const d = Object.getOwnPropertyDescriptor;\nd(() => {}, k);",
    "passed-method": "g(Object.getOwnPropertyDescriptor);",
    "comma-method": "(0, Object.getOwnPropertyDescriptor)(() => {}, k);",
    "any-object": "x.getOwnPropertyDescriptor(() => {}, k);",
    "eval-key": "Object.getOwnPropertyDescriptor(x, 'eval')!.value(t);",
    "function-key": "Object.getOwnPropertyDescriptor(x, 'Function')!.value(t)();",
    "timer-key": "x['setTimeout'](t);",
}
REVIEW_NAVIGATION = {
    "array-target": "[location.href] = [t];",
    "object-target": "({ a: location.href } = x);",
    "for-of-target": "for (location.href of [t]) {}",
    "assign-call": "Object.assign(location, { href: t });",
    "assign-through-call": "location.assign.call(location, t);",
    "assign-stored": "const a = location.assign;\na(t);",
    "alias": "const l = location;\nl.href = t;",
    "passed": "g(location);",
    "window-location-alias": "const l = window.location;\nl.href = t;",
    "open-alias": "const o = open;\no(t, '_self');",
    "comma-assign": "(0, location.assign)(t);",
}

CLOSED = {
    **{f"this-{name}": text for name, text in METHOD_THIS.items()},
    **{f"key-call-{name}": text for name, text in KEY_CALL.items()},
    **{f"reflection-{name}": text for name, text in REFLECTION.items()},
    **{f"location-{name}": text for name, text in LOCATION.items()},
    **{f"pattern-{name}": text for name, text in PATTERN.items()},
    **{f"open-{name}": text for name, text in REVIEW_OPEN.items()},
    **{f"data-{name}": text for name, text in REVIEW_DATA.items()},
    **{f"data-again-{name}": text for name, text in REVIEW_DATA_AGAIN.items()},
    **{f"super-{name}": text for name, text in REVIEW_SUPER.items()},
    **{f"callee-{name}": text for name, text in REVIEW_CALLEE.items()},
    **{f"reflection-{name}": text for name, text in REVIEW_REFLECTION.items()},
    **{f"navigation-{name}": text for name, text in REVIEW_NAVIGATION.items()},
    "arrow-field-this": (
        "class C { h = () => { (this as any)[k] = 1; }; }\nexport const c = new C();"
    ),
    "record-write": "const m: Record<string, number> = {};\nm[k] = 1;",
}

# The closure is a rule about run-time keys, `this` of a method, `location` and window members.
PRECISION = {
    "namespace-key": "Math[k as 'abs'](1);",
    "array-index": "const xs = [1, 2];\nexport const y = xs[0];",
    "array-call": "const fns = [() => 1];\nfns[0]();\nfns.map((q) => q());",
    "plain-pattern": "const { name, value } = e;\nexport const z = name + value;",
    "array-pattern": "const [a, b] = g;\nexport const s = a + b;",
    "literal-location": "location.href = '/home';\nlocation.assign('/a');",
    "literal-open": "open('/x');\nopen('/x', '_blank');",
    "this-literal-key": (
        "class C { m() { (this as any)['x'] = 1; (this as any)[0] = 2; } }\n"
        "export const c = new C();"
    ),
    "this-named-key": "class C { m() { this.x = 1; } x = 0; }\nexport const c = new C();",
}

# The plant form is an unapproved `typescript_runtime` window at the plant line of `src/b/b.ts`.
# AD-2260 rule 9: the rule `WINDOWS-ACCEPTED` fails there, `REQUIRES` stays UNKNOWN (the code of
# every module is unread), and the run fails. Each form was UNKNOWN as an aggregate before AD-2260.
WINDOW_FORMS = {
    ("CLOSED", "data-again-value-of-set-prototype"): 4,
    ("CLOSED", "data-alias"): 5,
    ("CLOSED", "navigation-alias"): 4,
    ("CLOSED", "navigation-array-target"): 3,
    ("CLOSED", "navigation-for-of-target"): 3,
    ("CLOSED", "navigation-object-target"): 3,
    ("CLOSED", "navigation-window-location-alias"): 4,
    ("CLOSED", "pattern-assignment-in-for-of"): 4,
    ("CLOSED", "pattern-catch-clause"): 3,
    ("CLOSED", "pattern-declaration"): 4,
    ("CLOSED", "pattern-default-value"): 4,
    ("CLOSED", "pattern-for-of"): 3,
    ("CLOSED", "pattern-parameter"): 3,
    ("CLOSED", "pattern-parameter-alias"): 3,
    ("CLOSED", "pattern-string-key"): 4,
    ("CLOSED", "pattern-window-name"): 4,
    ("CLOSED", "super-this-alias"): 3,
    ("CLOSED", "super-this-alias-cast"): 3,
    ("CLOSED", "this-array-pattern"): 3,
    ("CLOSED", "this-for-of"): 3,
    ("CLOSED", "this-object-pattern"): 3,
    ("PINNED", "html-outer-key"): 3,
    ("PINNED", "html-srcdoc-key"): 3,
    ("PINNED", "html-string-key"): 3,
    ("PINNED", "html-template-key"): 3,
    ("PINNED", "pattern-assignment"): 4,
    ("PINNED", "rest-pattern"): 4,
    ("PINNED", "scheme-leading-control"): 3,
    ("PINNED", "scheme-leading-space"): 3,
    ("PINNED", "scheme-newline"): 3,
    ("PINNED", "scheme-raw-tab"): 3,
    ("PINNED", "scheme-tab"): 3,
    ("PINNED", "scheme-template"): 3,
    ("PINNED", "scheme-upper-case"): 3,
}
BOUNDED = [
    "namespace-key",
    "array-index",
    "array-call",
    "plain-pattern",
    "array-pattern",
    "this-literal-key",
    "this-named-key",
]


def _gives_pass(tmp_path: Path, release_core: Path, text: str) -> tuple[int, str, dict]:
    root = _project(tmp_path, MODULE + DECLARE + text, "window.open();\n")
    code, document = _verdict(root, release_core)
    assert "refusal" not in document, document.get("refusal")
    return code, document["status"], document


@pytest.mark.parametrize(
    "name", sorted(name for name in CLOSED if ("CLOSED", name) not in WINDOW_FORMS)
)
def test_a_closed_form_gives_no_pass(tmp_path: Path, release_core: Path, name: str) -> None:
    code, status, _ = _gives_pass(tmp_path, release_core, CLOSED[name])
    writes = {
        "location-string-key-href",
        "location-window-location",
        "location-document-location",
        "navigation-assign-call",
        "location-href",
        "location-href-compound",
        "location-runtime-key-write",
    }
    assert (code, status) == ((1, "FAIL") if name in writes else (3, "UNKNOWN")), name


@pytest.mark.parametrize(
    "name", sorted(name for name in PINNED if ("PINNED", name) not in WINDOW_FORMS)
)
def test_a_form_that_was_a_gap_stays_a_gap(tmp_path: Path, release_core: Path, name: str) -> None:
    code, status, _ = _gives_pass(tmp_path, release_core, PINNED[name])
    expected = (1, "FAIL") if name == "scheme-location-literal" else (3, "UNKNOWN")
    assert (code, status) == expected, name


@pytest.mark.parametrize("name", sorted(PRECISION))
def test_a_form_without_the_risk_keeps_its_pass(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    declared = "declare var open, Math, location: any;\n"
    root = _project(tmp_path, MODULE + DECLARE + PRECISION[name], "window.open();\n", host=declared)
    code, document = _verdict(root, release_core)
    # The client reads window.open, so its global access remains undecided.
    expected = (1, "FAIL") if name == "literal-location" else (3, "UNKNOWN")
    assert (code, document["status"]) == expected, (name, document.get("frame"))


@pytest.mark.parametrize(("group", "name"), sorted(WINDOW_FORMS))
def test_an_open_form_is_an_unapproved_window_at_its_line(
    tmp_path: Path, release_core: Path, group: str, name: str
) -> None:
    text = {"CLOSED": CLOSED, "PINNED": PINNED}[group][name]
    code, status, document = _gives_pass(tmp_path, release_core, text)
    frame = document["frame"]
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    sites = {
        (frame["locations"][w["evidence"][0]]["path"], frame["locations"][w["evidence"][0]]["line"])
        for w in windows
        if w["window_kind"] == "typescript_runtime" and not w.get("approval")
    }
    assert ("src/b/b.ts", WINDOW_FORMS[(group, name)]) in sites, (name, sites)
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", name
    assert frame["rules"]["REQUIRES"][1] == "UNKNOWN", name
    assert (code, status) == (1, "FAIL"), name


@pytest.mark.parametrize("name", BOUNDED)
def test_the_same_code_in_a_bounded_form_reads_no_window(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    declared = "declare var open, Math, location: any;\n"
    root = _project(tmp_path, MODULE + DECLARE + PRECISION[name], "window.open();\n", host=declared)
    _, document = _verdict(root, release_core)
    sites = [
        w
        for w in document["frame"]["windows"]["WINDOWS-ACCEPTED"]
        if w["window_kind"] == "typescript_runtime"
        and document["frame"]["locations"][w["evidence"][0]]["path"] == "src/b/b.ts"
    ]
    assert sites == [], name
