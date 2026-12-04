# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TypeScript lifecycle checks at import level."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_native_python_imports import command, verdict

GRAPH = (
    "# Target\n\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n"
    '    n_0["consumer"]\n    n_1["lib"]\n    n_0 --> n_1\n```\n'
)
BASE = {
    "responsibilities": ["Own the modules."],
    "forbidden_responsibilities": [],
    "provenance": ["docs/target.md"],
    "decided_by": "architect",
}


def tree(root: Path, source: str, *, requires_only: bool = False) -> Path:
    components = [
        {
            **BASE,
            "id": "consumer",
            "label": "consumer",
            "packages": ["app.src.a"],
            "requires": [{"component": "lib", "rationale": "Use it."}],
        },
        {
            **BASE,
            "id": "lib",
            "label": "lib",
            "packages": ["app.src.b"],
            "requires": [],
            "public": ["app.src.b.t_x2e_ts:t"],
        },
    ]
    rules = [
        {
            "id": "BOUNDARY",
            "kind": "interface_boundary",
            "rationale": "Callers use the declared interface.",
            "provenance": ["docs/target.md"],
            "decided_by": "architect",
            "include_type_checking": True,
        },
        {
            "id": "REQUIRES",
            "kind": "complete_requires",
            "rationale": "Keep it.",
            "provenance": ["docs/target.md"],
            "decided_by": "architect",
        },
    ]
    if requires_only:
        components[1]["public"] = ["app.src.b.t_x2e_ts"]
        rules = rules[1:]
        source = "import { t } from '../b/t';\nexport const base = t;\n" + source
    files = {
        "archkeel.toml": (
            '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "app"\n'
            'contract = "architecture-contract.json"\ntsconfig = "tsconfig.json"\n'
        ),
        "tsconfig.json": '{"compilerOptions": {"strict": true}, "include": ["src"]}',
        "docs/target.md": GRAPH,
        "src/a/one.ts": source,
        "src/b/t.ts": "export const t = 1;\nexport type TT = number;\n",
        "architecture-contract.json": json.dumps(
            {"schema_version": "2.2.0", "components": components, "rules": rules}
        ),
    }
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    commit_tree(root)
    return root


def assert_symbol_refusal(core: Path, root: Path, *entries: str) -> None:
    result = command(core, root, "--json", verb="validate")
    assert result.returncode == 2, result.stdout
    assert "BOUNDARY" in result.stdout, result.stdout
    assert all(entry in result.stdout for entry in entries), result.stdout


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("import { t } from '../b/missing';\nexport const used = t;\n", "UNKNOWN"),
        ("export const alone = 1;\n", "PASS"),
    ],
)
def test_requires_with_typescript_import_limits(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    result = verdict(release_core, tree(tmp_path, source, requires_only=True))
    frame = result["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected
    if expected != "PASS":
        assert frame["explained"].get("REQUIRES") or frame["rule_windows"]["REQUIRES"]["ids"]
    else:
        assert result["status"] == "PASS"


def test_requires_links_the_computed_import_window(release_core: Path, tmp_path: Path) -> None:
    source = "export const load = (name: string) => import(name);\n"
    result = verdict(release_core, tree(tmp_path, source, requires_only=True))
    assert (result["exit_code"], result["status"]) == (1, "FAIL"), result
    frame = result["frame"]
    assert frame["rules"]["REQUIRES"] == ["complete_requires", "PASS"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert "Computed" in window["cause"], window
    sites = [frame["locations"][evidence] for evidence in window["evidence"]]
    assert any(site["path"] == "src/a/one.ts" and site["line"] == 3 for site in sites), window
    assert frame["rule_windows"].get("REQUIRES") == {"count": 1, "ids": [window["id"]]}, frame


def test_requires_alone_enforces_the_provider_door(release_core: Path, tmp_path: Path) -> None:
    target = "app.src.b.t_x2e_cts"
    root = tree(tmp_path, "", requires_only=True)
    (root / "src/a/one.ts").rename(root / "src/a/one.cts")
    (root / "src/b/t.ts").rename(root / "src/b/t.cts")
    (root / "src/a/one.cts").write_text("import '../b/t.cjs';\nexport const one = 1;\n")
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    grant = contract["components"][0]["requires"][0]
    provider = contract["components"][1]
    boundary = {**contract["rules"][0], "id": "BOUNDARY", "kind": "interface_boundary"}
    original = None
    for public, through, add_boundary, requires in [
        ([], [], False, "FAIL"),
        ([], [], True, "FAIL"),
        ([], [target], False, "FAIL"),
        ([target], [], False, "PASS"),
        ([target], [target], False, "PASS"),
        ([target], ["app.src.b.other"], False, "FAIL"),
    ]:
        provider["public"] = public
        grant["through"] = through
        contract["rules"] = contract["rules"][:1] + ([boundary] if add_boundary else [])
        path.write_text(json.dumps(contract))
        commit_tree(root)
        result = verdict(release_core, root, "report")
        frame = result["frame"]
        assert frame["rules"]["REQUIRES"][1] == result["status"] == requires
        if requires == "FAIL":
            [finding] = frame["details"]["REQUIRES"]
            assert finding["target"] == target
            [evidence] = finding["evidence"]
            location = frame["locations"][evidence]
            assert (location["path"], location["line"]) == ("src/a/one.cts", 1)
            if original is None:
                original = finding
        if add_boundary:
            assert frame["rules"]["BOUNDARY"][1] == "FAIL"
            [boundary_finding] = frame["details"]["BOUNDARY"]
            assert finding == original
            assert boundary_finding["fact_ids"] == finding["fact_ids"]
            assert boundary_finding["evidence"] == finding["evidence"]

    grant["through"] = [target]
    path.write_text(json.dumps(contract))
    (root / "src/a/one.cts").write_text("import '../b/missing.cjs';\nexport const one = 1;\n")
    commit_tree(root)
    held = verdict(release_core, root, "report")["frame"]
    assert held["rules"]["REQUIRES"][1] == "UNKNOWN"
    assert held["explained"]["REQUIRES"]
    assert not held["details"].get("REQUIRES")


def test_audit_keeps_the_unresolved_import_site_behind_a_syntax_error(
    release_core: Path, tmp_path: Path
) -> None:
    root = tree(tmp_path, 'export { x } from "./missing";\n', requires_only=True)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["rules"].append(
        {**contract["rules"][0], "id": "LAYOUT", "kind": "complete_assignment", "source": "app"}
    )
    path.write_text(json.dumps(contract))

    def unresolved(frame):
        audit = frame["explain"]["audit"]
        rows = [row for page in audit["pages"] for row in page]
        assert len(rows) == audit["total"]
        [row] = [row for row in rows if row["blocker"] == "Unresolved import"]
        assert row["rule"] == "REQUIRES"
        assert row["route"] == {"source": "app.src.a.one_x2e_ts", "target": "./missing"}
        [site] = row["evidence"]
        assert frame["locations"][site] == {"path": "src/a/one.ts", "line": 3}
        return row

    control = verdict(release_core, root)["frame"]
    expected = unresolved(control)
    (root / "src/b/broken.ts").write_text("export const broken = ;\n")
    blocked = verdict(release_core, root)["frame"]
    assert blocked["rules"]["REQUIRES"][1] == "UNKNOWN"
    assert blocked["explain"]["holds"]["rules"]["REQUIRES"]["kind"] == "coverage_gaps"
    assert unresolved(blocked) == expected


def test_a_symbol_entry_that_an_import_uses_is_refused(release_core: Path, tmp_path: Path) -> None:
    root = tmp_path / "p"
    root.mkdir()
    tree(root, "import { t } from '../b/t';\nexport const used = t;\n")
    assert_symbol_refusal(release_core, root, "app.src.b.t_x2e_ts:t")


def test_a_symbol_entry_that_no_import_uses_is_refused(release_core: Path, tmp_path: Path) -> None:
    root = tmp_path / "p"
    root.mkdir()
    tree(root, "export const alone = 1;\n")
    assert_symbol_refusal(release_core, root, "app.src.b.t_x2e_ts:t")


def test_refusal_names_each_symbol_entry(release_core: Path, tmp_path: Path) -> None:
    root = tmp_path / "p"
    root.mkdir()
    tree(root, "import type { TT } from '../b/t';\nexport type X = TT;\n")
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["components"][1]["public"] = [
        "app.src.b.t_x2e_ts:t",
        "app.src.b.t_x2e_ts:TT",
        "app.src.b.other_x2e_ts:o",
        "app.src.b.other_x2e_ts",
    ]
    path.write_text(json.dumps(contract))
    (root / "src/b/other.ts").write_text("export const o = 1;\n")
    commit_tree(root)
    assert_symbol_refusal(
        release_core,
        root,
        "app.src.b.t_x2e_ts:t",
        "app.src.b.t_x2e_ts:TT",
        "app.src.b.other_x2e_ts:o",
    )
