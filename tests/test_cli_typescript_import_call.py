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
import shutil
import subprocess
from pathlib import Path

import pytest
from core_support import runtime_status
from test_cli_core_only_scan import command
from test_cli_core_uml_review import (
    ONE,
    PROVENANCE,
    ROW,
    RULE,
    TS_MODULES,
    T,
    imports,
    project,
    readme,
    ts,
)
from test_cli_python_trojan_horse_reach import GIT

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


@pytest.mark.parametrize(
    ("case", "status"),
    [
        ("allowed", "PASS"),
        ("forbidden", "FAIL"),
        ("open", "FAIL"),
        ("missing", "FAIL"),
        ("scope", "FAIL"),
        ("same-line", "FAIL"),
        ("include", "UNKNOWN"),
        ("inside", "FAIL"),
        ("system", "PASS"),
        ("system-open", "PASS"),
        ("exclusive", "FAIL"),
    ],
)
def test_computed_imports_use_declared_possible_targets(
    release_core: Path, tmp_path: Path, case: str, status: str
) -> None:
    source = "export const load = (name: string) => import(name);\n"
    if case in {"open", "same-line"}:
        other = "export const other = (name: string) => import(name);\n"
        source = source + other if case == "open" else source.rstrip() + " " + other
    if case == "exclusive":
        source = "export const load = mode => mode === 'left' && import('../b/' + 'secret.mjs');\n"
    files = {"src/a/one.ts": source, "src/b/secret.ts": "export {};\n"}
    if case == "forbidden":
        files["src/b/secret.ts"] = "import '../a/one';\n"
    if case == "exclusive":
        files["src/b/secret.ts"] = (
            "export const load = mode => mode === 'right' && import('../a/' + 'one.mjs');\n"
        )
    if case == "include":
        files["tsconfig.json"] = json.dumps({"include": ["src/a/one.ts", "src/b/secret.ts"]})
    plant = ts(TS_MODULES, [], files=files)
    secret = "app.src.b.secret_x2e_ts"
    forbidden = {
        **RULE[0],
        "id": "NO-SECRET",
        "kind": "forbidden_dependency",
        "source": ONE,
        "target": secret,
        "include_type_checking": True,
    }
    cycles = {**RULE[0], "id": "NO-CYCLE", "kind": "no_component_cycles", "level": "module"}
    directions = [
        {
            **RULE[0],
            "id": identity,
            "kind": "allowed_dependency",
            "source": start,
            "target": end,
        }
        for identity, start, end in (
            ("AB", "app.src.a", "app.src.b"),
            ("BA", "app.src.b", "app.src.a"),
        )
    ]
    root = project(tmp_path, plant, [forbidden, cycles, *directions])
    if case == "forbidden":
        (root / "README.md").write_text(readme(True).replace("n_0 --> n_1", "n_1 --> n_0"))
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.15.0"
    loads = {
        "forbidden": ["app.src.b"],
        "missing": [T, "app.src.b.gone_x2e_ts"],
        "exclusive": [secret],
    }.get(case, [T])
    contract["declarations"] = {
        "door_reach": [
            {
                "id": "D-IMPORT",
                "module": ONE,
                "door": "loader",
                **({"scope": ""} if case == "scope" else {"line": 1}),
                "loads": loads,
                "rationale": "The caller supplies a name from the registry.",
                "provenance": PROVENANCE,
            }
        ]
    }
    if case == "exclusive":
        first = contract["declarations"]["door_reach"][0]
        contract["declarations"]["door_reach"].append(
            {**first, "id": "D-RETURN", "module": secret, "loads": [ONE]}
        )
    if case == "inside":
        outer = contract["components"][0]
        inside = {
            "schema_version": "3.15.0",
            "components": [{**outer, "id": "INNER", "label": "inner", "requires": []}],
            "rules": [],
            "declarations": contract.pop("declarations"),
        }
        outer["inside"] = "inside.json"
        (root / "inside.json").write_text(json.dumps(inside))
    path.write_text(json.dumps(contract))
    options = ()
    if case in {"system", "system-open"}:
        part = {
            "id": "web",
            "title": "Web",
            "config": "archkeel.toml",
            "responsibilities": ["Check the web code."],
            "forbidden_responsibilities": ["Check code outside this part."],
            "provides": ["The web verdict."],
        }
        parts = [part]
        if case == "system-open":
            config = (root / "archkeel.toml").read_text()
            (root / "open.toml").write_text(
                config.replace('namespace = "app"', 'namespace = "open"').replace(
                    '"architecture-contract.json"', '"open.json"'
                )
            )
            other = json.loads(json.dumps(contract).replace("app.src.", "open.src."))
            other.pop("declarations")
            for row in [*other["rules"], *other["components"]]:
                row["id"] = f"OPEN-{row['id']}"
            (root / "open.json").write_text(json.dumps(other))
            parts.append({**part, "id": "open", "title": "Open", "config": "open.toml"})
        document = {
            "schema_version": "archkeel-system-contract-1",
            "kind": "system",
            "title": "Fixture",
            "parts": parts,
            "interfaces": [],
            "rules": [],
        }
        (root / "system.json").write_text(json.dumps(document))
        options = ("--config", "system.json")
    subprocess.run(["git", "-C", str(root), "add", "-A"], check=True, env=GIT)
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "reach"], check=True, env=GIT)
    done = command(release_core, root, "--json", "--topology", *options, verb="report")
    result = json.loads(done.stdout)
    assert "frame" in result, result
    frame = result["frame"]
    for rule, kind in (("NO-SECRET", "forbidden_dependency"), ("NO-CYCLE", "no_component_cycles")):
        assert frame["rules"][rule][0] == kind
        # A declared reach gives a PASS row. An unapproved computed import is an open window of
        # the rule (AD-2260 rules 3 and 9), so the combined status of a reach case is FAIL.
        actual = frame["rules"][rule][1] if status == "PASS" else runtime_status(frame, rule)
        assert actual == status, result
    assert not [edge for edge in frame["topology"]["edges"] if edge["source"] == ONE]
    problems = {
        "missing": "trojan_horse_reach.invalid",
        "scope": "trojan_horse_reach.invalid",
        "same-line": "trojan_horse_reach.ambiguous",
        "include": "trojan_horse_reach.invalid",
        "inside": "trojan_horse_reach.inside",
    }
    if case in problems:
        assert "trojan_horse_reach" not in frame
        assert any(gap["kind"] == problems[case] for gap in result["gaps"]), result["gaps"]
    else:
        reach = frame["trojan_horse_reach"][0]
        assert reach["loads"] == loads
        expected = {"forbidden": [secret, T], "exclusive": [secret]}.get(case, [T])
        assert reach["possible_loads"] == expected
    if case in {"allowed", "system"}:
        assert frame["assumed"]["NO-SECRET"] == [f"D-IMPORT ({ONE}:1 loader)"]
        assert frame["topology"]["requires"][0]["imports"] == 0
        fixed = "FIXED-RUNTIME-LOAD/web" if case == "system" else "FIXED-RUNTIME-LOAD"
        assert frame["rules"][fixed] == ["fixed_runtime_load", "PASS"]
        assert runtime_status(frame, fixed) == "FAIL"
        # The computed import is a window that no owner approved: the run is FAIL (rule 9).
        assert result["status"] == "FAIL", result
    if case == "system":
        assert frame["system"]["parts"][0]["id"] == "web"
        assert frame["premises"]["NO-SECRET"][0]["kind"] == "trojan_horse_reach"
        text = command(release_core, root, "--text", *options).stdout
        assert "PASS under 1 declared reach" in text
        assert "Possible targets: app.src.b.t.ts" in text
        target = tmp_path / "system.html"
        command(release_core, root, "--output", str(target), *options, verb="report")
        assert "PASS UNDER 1 DECLARED REACH" in target.read_text()
    if case == "system-open":
        assert result["status"] == "FAIL", result
        assert runtime_status(frame, "OPEN-NO-SECRET") == "FAIL"
        assert set(frame["windows"]) == {"WINDOWS-ACCEPTED/web", "WINDOWS-ACCEPTED/open"}
        assert all(frame["rules"][rule][1] == "FAIL" for rule in frame["windows"])
        assert "OPEN-NO-SECRET" not in frame["premises"]
        assert frame["assumed"]["NO-SECRET"] == [f"D-IMPORT ({ONE}:1 loader)"]
        assert len(frame["trojan_horse_reach"]) == 1
    if case == "forbidden":
        assert {(edge["source"], edge["target"]) for edge in frame["topology"]["edges"]} == {
            (secret, ONE)
        }
        (detail,) = frame["details"]["NO-SECRET"]
        assert (detail["source"], detail["target"]) == (ONE, secret)
        assert detail["possible"] is True
        (evidence,) = detail["evidence"]
        assert frame["locations"][evidence] == {"path": "src/a/one.ts", "line": 1}
        (cycle,) = frame["details"]["NO-CYCLE"]
        assert [(edge["from"], edge["to"]) for edge in cycle["path"] if edge.get("possible")] == [
            (ONE, secret)
        ]
        text = command(release_core, root, "--text").stdout
        assert "Possible targets: app.src.b.secret.ts, app.src.b.t.ts" in text
        assert "NO-CYCLE: contract graph cycle" in text
        assert "the contract declares this possibility" in text
        assert "PASS under" not in text
        page_path = tmp_path / "report.html"
        command(release_core, root, "--output", str(page_path), "--format", "html", verb="report")
        page = page_path.read_text()
        assert "MAY IMPORT" in page
        assert "Declared possible import:" in page
        assert "Contract graph cycle" in page
        assert "not evidence that the imports execute together" in page
    if case == "exclusive":
        assert frame["topology"]["edges"] == []
        (cycle,) = frame["details"]["NO-CYCLE"]
        assert {(edge["from"], edge["to"]) for edge in cycle["path"] if edge.get("possible")} == {
            (ONE, secret),
            (secret, ONE),
        }
        if node := shutil.which("node"):
            # Run the same fixture bodies as ES modules without a TypeScript compiler.
            for path in ("a/one", "b/secret"):
                runtime = root / "src" / f"{path}.mjs"
                runtime.write_text(files[f"src/{path}.ts"])
            script = """
const a = await import('./src/a/one.mjs');
const b = await import('./src/b/secret.mjs');
const mode = process.argv[1];
console.log(JSON.stringify([Boolean(await a.load(mode)), Boolean(await b.load(mode))]));
"""
            for mode, expected in (("left", [True, False]), ("right", [False, True])):
                ran = subprocess.run(
                    [node, "--input-type=module", "-e", script, "--", mode],
                    cwd=root,
                    check=True,
                    capture_output=True,
                    text=True,
                )
                assert json.loads(ran.stdout) == expected
    if case == "open":
        assert frame["assumed"]["NO-SECRET"] == [f"D-IMPORT ({ONE}:1 loader)"]
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    elif case in problems:
        assert "NO-SECRET" not in frame.get("assumed", {})


@pytest.mark.parametrize("name", sorted(LAZY))
def test_a_lazy_import_meets_a_declared_edge_as_release_4_0_1_does(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    files = {"src/a/one.ts": LAZY[name]}
    plant = ts(TS_MODULES, [imports("one", "t")], files=files)
    result = json.loads(command(release_core, project(tmp_path, plant), "--json").stdout)
    assert "refusal" not in result, result
    assert result["frame"]["rules"][ROW] == ["uml_target", "PASS"], result["frame"].get("explained")
    assert result["frame"]["rules"]["FIXED-RUNTIME-LOAD"] == ["fixed_runtime_load", "PASS"]


@pytest.mark.parametrize(
    ("case", "requires", "boundary", "cycles", "status"),
    [
        ("allowed", "PASS", "PASS", "PASS", "PASS"),
        ("private", "FAIL", "FAIL", "PASS", "FAIL"),
        ("undeclared", "FAIL", "PASS", "PASS", "FAIL"),
        ("cycle", "PASS", "PASS", "FAIL", "FAIL"),
        ("symbol-only", "PASS", "UNKNOWN", "PASS", "UNKNOWN"),
    ],
)
def test_literal_lazy_imports_obey_the_import_rules(
    release_core: Path,
    tmp_path: Path,
    case: str,
    requires: str,
    boundary: str,
    cycles: str,
    status: str,
) -> None:
    target_file = "private" if case == "private" else "t"
    files = {
        "src/a/one.ts": f"export const one = () => import('../b/{target_file}');\n",
        "src/b/private.ts": "export const secret = 1;\n",
        "README.md": readme(case != "undeclared"),
    }
    config, files, components, target = ts(TS_MODULES, [], files=files)
    source, destination = components
    source["requires"][0]["through"] = [T]
    destination["public"] = [f"{T}:t"] if case == "symbol-only" else [T]
    if case == "undeclared":
        source["requires"] = []
    if case == "cycle":
        destination["requires"] = [{"component": "a", "rationale": "Use the caller."}]
        files["README.md"] = files["README.md"].replace(
            "n_0 --> n_1\n", "n_0 --> n_1\n    n_1 --> n_0\n"
        )
        files["src/b/t.ts"] = "import '../a/one';\nexport const t = 1;\n"
    cycle_rule = {**RULE[0], "id": "CYCLES", "kind": "no_component_cycles"}
    plant = (config, files, components, target)
    root = project(tmp_path, plant, [*RULE, BOUNDARY, cycle_rule])
    result = json.loads(command(release_core, root, "--json").stdout)
    assert "refusal" not in result, result
    frame = result["frame"]
    for rule, expected in (
        ("REQUIRES", requires),
        ("BOUNDARY", boundary),
        ("CYCLES", cycles),
        ("FIXED-RUNTIME-LOAD", "PASS"),
    ):
        assert frame["rules"][rule][1] == expected, frame["explained"]
    assert result["status"] == status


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
    result = json.loads(command(release_core, project(tmp_path, plant), "--json").stdout)
    frame = result["frame"]
    fixed = "FIXED-RUNTIME-LOAD"
    assert frame["rules"][fixed] == ["fixed_runtime_load", "PASS"]
    assert runtime_status(frame, fixed) == "FAIL"
    assert any("Computed" in window["cause"] for window in frame["windows"]["WINDOWS-ACCEPTED"])


def test_a_runtime_export_is_an_open_window(release_core: Path, tmp_path: Path) -> None:
    plant = ts(
        TS_MODULES,
        [],
        files={"src/a/one.ts": "const choose = () => ({ value: 1 });\nexport = choose();\n"},
    )
    result = json.loads(command(release_core, project(tmp_path, plant), "--json").stdout)
    frame = result["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    window = next(window for window in windows if "Runtime export value" in window["cause"])
    sites = [frame["locations"][evidence] for evidence in window["evidence"]]
    assert any(site["path"] == "src/a/one.ts" and site["line"] == 2 for site in sites)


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
    components = [*components]
    components[1] = {**components[1], "public": public}
    plant = (configuration, files, components, target)
    deny = {**RULE[0], "kind": "forbidden_dependency", "source": ONE, "target": T}
    rules = [
        *RULE,
        BOUNDARY,
        {**deny, "id": "NO-RUNTIME", "include_type_checking": False},
        {**deny, "id": "NO-TYPE", "include_type_checking": True},
    ]
    done = command(release_core, project(tmp_path, plant, rules), "--json")
    result = json.loads(done.stdout)
    assert "refusal" not in result, result
    assert result["frame"]["rules"]["FIXED-RUNTIME-LOAD"][1] == "PASS"
    assert result["frame"]["rules"]["NO-RUNTIME"][1] == "PASS"
    assert result["frame"]["rules"]["NO-TYPE"][1] == "FAIL"
    seen = json.dumps(result["frame"]["unsupported"])
    for entry in unknown:
        assert (
            f"interface.usage_unknown:architecture-contract.json/components/1/public/{public.index(entry)}:{entry}"
            in seen
        )
