# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-536: a TypeScript `import()` stays a counted import and an unbound type import stays a gap.

Consumer: a CI job that reads a TypeScript project whose `one.ts` declares the edge `one -> t`.
Release 4.0.1 counts a lazy `import("../b/t")` as an import, so the UML target row is PASS; the
core must not give FAIL. A type-position `import("../b/t").u` binds no name, so it proves no use
of a public entry of `t`: the core keeps `interface.usage_unknown`, as before AD-536.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from test_cli_core_uml_review import (
    ONE,
    PROVENANCE,
    RULE,
    TS_MODULES,
    T,
    imports,
    project,
    readme,
    ts,
    uml_row,
)
from v6_tree import grants, node, operations, provides

pytestmark = pytest.mark.usefixtures("typescript_compiler")

LAZY = {
    "t-dyn-mod": "export const one = import('../b/t');\n",
    "t-dyn-nobind-mod": "import('../b/t');\nexport const one = 1;\n",
    "t-dyn-fn": "export async function go() { return import('../b/t'); }\n",
    "t-dyn-destructure": (
        "export async function go() { const { t } = await import('../b/t'); return t; }\n"
    ),
    "t-dyn-template": "export const one = import(`../b/t`);\n",
}
BOUNDARY = {
    "id": "BOUNDARY",
    "kind": "interface_boundary",
    "rationale": "Callers use the declared interface.",
    "provenance": PROVENANCE,
    "decided_by": "architect",
    "include_type_checking": True,
}
# name: source of one.ts, the public entries of component b, the entries that stay unknown.
TYPES = {
    "t2-typeof-member-fn": (
        "export function go(): number { const x: typeof import('../b/t').u = 2; return x; }\n",
        [f"{T}:t", f"{T}:TT"],
        [f"{T}:t"],
    ),
    "t2-typeof-member-mod": (
        "export const one: typeof import('../b/t').u = 2;\n",
        [f"{T}:t", f"{T}:TT"],
        [f"{T}:t"],
    ),
    "t2-typeof-module-fn": (
        "export function go(): number { type M = typeof import('../b/t');"
        " const x: M['u'] = 2; return x; }\n",
        [f"{T}:t", f"{T}:TT"],
        [f"{T}:t"],
    ),
    "t-importtype-fn": (
        "export function go(): number { const x: import('../b/t').TT = 1; return x; }\n",
        [f"{T}:t", f"{T}:TT"],
        [f"{T}:t"],
    ),
    "t-importtype-expr": (
        "export const one: import('../b/t').TT = 1;\n",
        [T],
        [T],
    ),
    "t-typeof-import": ("export type M = typeof import('../b/t');\n", [T], [T]),
}


@pytest.mark.parametrize("name", sorted(LAZY))
def test_a_lazy_import_meets_a_declared_edge_as_release_4_0_1_does(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files = {"src/a/one.ts": LAZY[name]}
    plant = ts(TS_MODULES, [imports("one", "t")], files=files)
    result = json.loads(command(release_core, project(tmp_path, plant), "--json").stdout)
    assert "refusal" not in result, result
    assert result["frame"]["rules"][uml_row(result["frame"])] == ["uml_target", "PASS"], result[
        "frame"
    ].get("explained")
    assert result["frame"]["rules"]["FIXED-RUNTIME-LOAD"] == ["fixed_runtime_load", "PASS"]


def test_an_unresolved_literal_lazy_import_keeps_its_gap(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        "src/a/one.ts": "export const one = () => import('../b/missing.mjs');\n",
        "README.md": readme(True),
    }
    root = project(tmp_path, ts(TS_MODULES, [], files=files))
    result = json.loads(command(release_core, root, "--json").stdout)
    assert "refusal" not in result, result
    assert result["frame"]["rules"]["FIXED-RUNTIME-LOAD"][1] == "PASS"
    assert result["frame"]["rules"]["REQUIRES"][1] == "UNKNOWN"
    assert "Unresolved module: ../b/missing.mjs" in json.dumps(result["frame"]["collection_gaps"])


@pytest.mark.parametrize("shadowed", [False, True])
def test_commonjs_require_needs_the_loader_binding(
    release_core: Path, tmp_path: Path, shadowed: bool
) -> None:
    call = "require('../b/t')"
    source = f"export function load(require: (name: string) => unknown) {{ return {call}; }}\n"
    if not shadowed:
        source = f"export const one = {call};\n"
    files = {
        "src/a/one.ts": source,
        "tsconfig.json": json.dumps(
            {"compilerOptions": {"module": "CommonJS", "moduleResolution": "Node10"}}
        ),
    }
    plant = ts(TS_MODULES, [imports("one", "t")], files=files)
    result = json.loads(
        command(
            release_core, project(tmp_path, plant), "--json", "--topology", verb="report"
        ).stdout
    )
    frame = result["frame"]
    if shadowed:
        assert frame["rules"]["FIXED-RUNTIME-LOAD"][1] != "FAIL"
        assert "Unproven or shadowed require call" in json.dumps(frame["collection_gaps"])
    else:
        assert frame["rules"]["FIXED-RUNTIME-LOAD"] == ["fixed_runtime_load", "FAIL"]
        assert any(
            edge["source"] == ONE and edge["target"] == T for edge in frame["topology"]["edges"]
        )


@pytest.mark.parametrize("loader", ["import", "require"])
def test_a_computed_runtime_loader_is_a_window_of_the_fixed_rule(
    release_core: Path, tmp_path: Path, loader: str
) -> None:
    plant = ts(
        TS_MODULES,
        [],
        files={
            "src/a/one.ts": f"export function one(name: string) {{ return {loader}(name); }}\n",
            "tsconfig.json": json.dumps(
                {"compilerOptions": {"module": "CommonJS", "moduleResolution": "Node10"}}
            ),
        },
    )
    done = command(release_core, project(tmp_path, plant), "--json")
    result = json.loads(done.stdout)
    assert (done.returncode, result["status"]) == (1, "FAIL"), result
    frame = result["frame"]
    fixed = "FIXED-RUNTIME-LOAD"
    assert frame["rules"][fixed] == ["fixed_runtime_load", "PASS"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert "Computed" in window["cause"], window
    sites = [frame["locations"][evidence] for evidence in window["evidence"]]
    assert any(site["path"] == "src/a/one.ts" and site["line"] == 1 for site in sites), window
    assert frame["rule_windows"].get(fixed) == {"count": 1, "ids": [window["id"]]}, frame


@pytest.mark.parametrize("name", sorted(TYPES))
def test_a_type_import_without_a_name_proves_no_use_of_a_public_entry(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source, public, unknown = TYPES[name]
    configuration, files, components, target = ts(
        TS_MODULES,
        [imports("one", "t")],
        files={
            "src/a/one.ts": source,
            "src/b/t.ts": (
                "export const t = 1;\nexport const u: number = 2;\nexport type TT = number;\n"
            ),
        },
    )
    plant = (configuration, files, components, target)
    deny = {**RULE[0], "kind": "forbidden_dependency", "source": ONE, "target": T}
    rules = [
        *RULE,
        BOUNDARY,
        {**deny, "id": "NO-RUNTIME", "include_type_checking": False},
        {**deny, "id": "NO-TYPE", "include_type_checking": True},
    ]
    root = project(tmp_path, plant, rules)
    symbols = any(":" in entry for entry in public)
    if symbols:
        # TypeScript accepts symbol-level through ports; unbound type imports still stay UNKNOWN
        # on BOUNDARY and REQUIRES while NO-TYPE fails on the type-checking edge.
        provided = operations(public, reads_public=True)
        (root / "src/b/.archkeel.json").write_text(
            json.dumps(node("b", provides=provides(provided)))
        )
        grant = {"component": "b", "rationale": "Use it."}
        (root / "src/a/.archkeel.json").write_text(
            json.dumps(node("a", requires=grants([grant], {"b": provided})))
        )
        commit_tree(root)
    done = command(release_core, root, "--json")
    result = json.loads(done.stdout)
    assert "refusal" not in result, result
    assert result["frame"]["rules"]["FIXED-RUNTIME-LOAD"][1] == "PASS"
    assert result["frame"]["rules"]["NO-RUNTIME"][1] == "PASS"
    assert result["frame"]["rules"]["NO-TYPE"][1] == "FAIL"
    assert result["frame"]["rules"]["BOUNDARY"][1] == "UNKNOWN"
    if symbols:
        assert result["frame"]["rules"]["REQUIRES"][1] == "UNKNOWN"
    seen = json.dumps(result["frame"]["unsupported"])
    ordered_public = sorted(public)
    for entry in unknown:
        assert (
            f"interface.usage_unknown:.archkeel.json/components/2/public/{ordered_public.index(entry)}:{entry}"
            in seen
        ), seen
