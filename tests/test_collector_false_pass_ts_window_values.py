# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A write through a value that the platform can make the window holds the rule (#1524, AD-766).

Module `a` calls `window.open()`. Module `b` writes a member with a run-time key, or writes
members by reflection, into an event target, the `this` of a method that a listener receives, or
such a value passed on, returned or stored. In a browser each plant replaces `open` (the audit of
#1524 ran them in node with browser objects). So `REQUIRES` is FAIL or UNKNOWN, never PASS. A
local receiver does not close a runtime window. A written global dependency can still fail.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from core_support import run, runtime_status
from corpus_support import commit_tree
from test_collector_false_pass_sources import BASE

from archkeel.cli import core_only

KEY = "const k = ['op','en'].join('');\n"
READ = "Lib.run();\n"
PUBLISH = "function run() { return 1; }\nwindow.Lib = { run };\n"
PLANTS = {
    # The plants of the audit (#1524), as in draft #1550.
    "event-target": "addEventListener('load', ev => { ev.target[k] = () => {}; });",
    "event-src-element": "addEventListener('load', ev => { ev.srcElement[k] = () => {}; });",
    "this-double-alias": "class C { m() { let a: any = this; let b = a; b[k] = () => {}; } }\n"
    "addEventListener('load', new C().m);",
    "super-result": "class C extends EventTarget { m() { const s: any = super.valueOf(); "
    "s[k] = () => {}; } }\naddEventListener('load', new C().m);",
    "this-argument": "function g(w: any) { w[k] = () => {}; }\nclass C { m() { g(this); } }\n"
    "addEventListener('load', new C().m);",
    "window-parameter": "function f(w: any) { w[k] = () => {}; }\n"
    "addEventListener('load', ev => f(ev.target));",
    "window-result": "function f(ev: any) { return ev.target; }\n"
    "addEventListener('load', ev => { f(ev)[k] = () => {}; });",
    "window-property": "addEventListener('load', ev => { const h = { w: ev.target as any }; "
    "h.w[k] = () => {}; });",
    # Reflective writes of the same class.
    "reflect-set": "addEventListener('load', ev => "
    "{ Reflect.set(ev.target as any, k, () => {}); });",
    "define-property": "addEventListener('load', ev => "
    "{ Object.defineProperty(ev.target, k, { value: () => {} }); });",
    "assign": "addEventListener('load', ev => { Object.assign(ev.target as any, { open: 1 }); });",
    # Indirect reflective writes.
    "call-member": "addEventListener('load', ev => "
    "Object.assign.call(null, ev.target, { open: 1 }));",
    "define-getter": "addEventListener('load', ev => "
    "(ev.target as any).__defineGetter__(k, () => 1));",
    "through-global-this": "addEventListener('load', ev => "
    "globalThis.Object.assign(ev.target, { open: 1 }));",
}


def _validate(tmp_path: Path, release_core: Path, files: dict[str, str]) -> dict:
    root = tmp_path / "repo"
    for name, text in {**BASE, **files}.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    commit_tree(root)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        return run("validate", "--root", str(root))[1]


def _window_write(tmp_path: Path, release_core: Path, b: str) -> dict:
    return _validate(
        tmp_path,
        release_core,
        {"src/a/a.ts": "window.open();\n", "src/b/b.ts": "export {};\n" + KEY + b},
    )


@pytest.mark.parametrize("name", PLANTS)
def test_a_write_through_a_window_value_cannot_pass(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    document = _window_write(tmp_path, release_core, PLANTS[name])
    assert "refusal" not in document, document
    assert runtime_status(document["frame"], "REQUIRES") in {"FAIL", "UNKNOWN"}, name


def test_a_computed_write_into_a_local_value_keeps_its_window(
    tmp_path: Path, release_core: Path
) -> None:
    b = "const cache: any = {};\naddEventListener('load', () => { cache[k] = 1; });"
    document = _window_write(tmp_path, release_core, b)
    assert runtime_status(document["frame"], "REQUIRES") == "UNKNOWN", document


@pytest.mark.parametrize(
    ("write", "verdict"),
    [
        pytest.param("const cache = {}; cache.Lib = 1;", "FAIL", id="object"),
        pytest.param("const cache = []; cache['Lib'] = 1;", "FAIL", id="array"),
        pytest.param("const cache = new Map(); cache.Lib = 1;", "FAIL", id="map"),
        pytest.param(
            "class Cache {} const cache = new Cache(); cache.Lib = 1;", "FAIL", id="class"
        ),
        pytest.param("const cache = window; cache.Lib = 1;", "UNKNOWN", id="window-alias"),
        pytest.param("export function f(cache) { cache.Lib = 1; }", "UNKNOWN", id="parameter"),
        pytest.param(
            "let cache = {}; cache = globalThis; cache.Lib = 1;", "UNKNOWN", id="reassigned"
        ),
        pytest.param(
            "const name = ['L', 'ib'].join(''); window[name] = 1;", "UNKNOWN", id="computed"
        ),
        pytest.param("Object.assign(window, { Lib: 1 });", "UNKNOWN", id="reflective"),
        pytest.param(
            "class Cache { constructor() { return window; } } "
            "const cache = new Cache(); cache.Lib = 1;",
            "UNKNOWN",
            id="constructor-returns-window",
        ),
        pytest.param(
            "globalThis.Map = class { constructor() { return window; } }; "
            "const cache = new Map(); cache.Lib = 1;",
            "UNKNOWN",
            id="platform-constructor-replaced",
        ),
    ],
)
def test_only_a_possible_global_write_blocks_the_written_violation(
    tmp_path: Path, release_core: Path, write: str, verdict: str
) -> None:
    local_write = "const local = {}; local.Lib = 0;\n" if verdict == "UNKNOWN" else ""
    document = _validate(
        tmp_path,
        release_core,
        {
            "src/a/a.js": READ,
            "src/a/local.ts": "export {};\n" + local_write + write,
            "src/b/b.js": PUBLISH,
        },
    )
    frame = document["frame"]
    assert runtime_status(frame, "REQUIRES") == verdict, document
    if verdict == "FAIL":
        assert any(
            gap["reason"] == "Script global Lib has no unique unconditional publication"
            for gap in frame["collection_gaps"]
        ), document


def test_a_written_dependency_does_not_close_the_window(tmp_path: Path, release_core: Path) -> None:
    contract = json.loads(BASE["architecture-contract.json"])
    contract["components"][0]["requires"] = [
        {"component": "b", "rationale": "The client calls the published library."}
    ]
    document = _validate(
        tmp_path,
        release_core,
        {
            "architecture-contract.json": json.dumps(contract),
            "src/a/a.js": READ,
            "src/a/local.ts": "export {};\nconst cache = {}; cache.Lib = 1;",
            "src/b/b.js": PUBLISH,
        },
    )
    assert runtime_status(document["frame"], "REQUIRES") == "UNKNOWN", document


def test_two_written_global_publications_leave_the_dependency_unknown(
    tmp_path: Path, release_core: Path
) -> None:
    document = _validate(
        tmp_path,
        release_core,
        {
            "src/a/a.js": READ,
            "src/a/local.ts": "export {};\nconst cache = {}; cache.Lib = 1;",
            "src/a/publish.js": "function other() { return 2; }\nwindow.Lib = { run: other };\n",
            "src/b/b.js": PUBLISH,
        },
    )
    assert runtime_status(document["frame"], "REQUIRES") == "UNKNOWN", document
