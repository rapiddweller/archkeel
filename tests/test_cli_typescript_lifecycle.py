# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TypeScript lifecycle checks at import level."""

from __future__ import annotations

from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_cli_native_python_imports import command, edit_json, verdict
from v6_projects import project as v6_project
from v6_tree import node

pytestmark = pytest.mark.usefixtures("typescript_compiler")

GRAPH = (
    "# Target\n\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n"
    '    n_0["consumer"]\n    n_1["lib"]\n    n_0 --> n_1\n```\n'
)
PORT = "app.src.b.t_x2e_ts"
RULE = {"rationale": "Keep it.", "provenance": ["docs/target.md"], "decided_by": "architect"}


def tree(
    root: Path, source: str, *, requires_only: bool = False, public: list[str] | None = None
) -> Path:
    """The consumer `a` requires the provider `b`. `public` lists the module ports of `b` and of
    the grant; a symbol entry (`module:name`) is refused where it is written."""
    ports = public if public is not None else ([PORT] if requires_only else [f"{PORT}:t"])
    rules = [
        {**RULE, "id": "BOUNDARY", "kind": "interface_boundary", "include_type_checking": True},
        {**RULE, "id": "REQUIRES", "kind": "complete_requires"},
    ]
    if requires_only:
        rules = rules[1:]
        source = "import { t } from '../b/t';\nexport const base = t;\n" + source
    grant = {"component": "lib", "rationale": "Use it.", "through": [], "modules": ports}
    nodes = {
        "src/a": node("consumer", requires=[grant]),
        "src/b": node("lib", **({"modules": ports} if ports else {})),
    }
    files = {
        "docs/target.md": GRAPH,
        "src/a/one.ts": source,
        "src/b/t.ts": "export const t = 1;\nexport type TT = number;\n",
    }
    return v6_project(root, "typescript", files, rules=rules, nodes=nodes)


def ports_of(owner: dict, ports: list[str]) -> None:
    """Set the ports of a node or a grant; no port is an absent key (an empty list is refused)."""
    owner.pop("modules", None)
    if ports:
        owner["modules"] = ports


def set_ports(root: Path, relative: str, change) -> None:  # noqa: ANN001
    edit_json(root, relative, change)


def assert_symbol_refusal(core: Path, root: Path, *entries: str) -> None:
    result = command(core, root, "--json", verb="validate")
    assert result.returncode == 2, result.stdout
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
    boundary = {**RULE, "id": "BOUNDARY", "kind": "interface_boundary"}
    original = None
    for public, through, add_boundary, requires in [
        ([], [], False, "FAIL"),
        ([], [], True, "FAIL"),
        # Not claimed: a grant with no listed port passes. A port is open only when the grant lists
        # it (SM16: no default), so a grant without `modules` FAILs on the import.
        ([target], [], False, "FAIL"),
        ([target], [target], False, "PASS"),
        ([], [target], False, "FAIL"),
        ([target], ["app.src.b.other"], False, "FAIL"),
    ]:
        set_ports(root, "src/b/.archkeel.json", lambda data, ports=public: ports_of(data, ports))
        set_ports(
            root,
            "src/a/.archkeel.json",
            lambda data, ports=through: ports_of(data["requires"][0], ports),
        )
        rules = [{**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
        rules += [boundary] if add_boundary else []
        edit_json(root, ".archkeel.json", lambda data, rules=rules: data.update(rules=rules))
        if requires == "refused":
            done = command(release_core, root, "--json", verb="report")
            assert done.returncode == 2 and "command_refused" in done.stdout, done.stdout
            continue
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

    edit_json(root, "src/a/.archkeel.json", lambda d: ports_of(d["requires"][0], [target]))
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
    layout = {**RULE, "id": "LAYOUT", "kind": "complete_assignment", "source": "app"}
    edit_json(root, ".archkeel.json", lambda data: data["rules"].append(layout))

    def unresolved(frame):
        audit = frame["explain"]["audit"]
        rows = [row for page in audit["pages"] for row in page]
        assert len(rows) == audit["total"]
        [row] = [row for row in rows if row["blocker"] == "Unresolved import"]
        assert row["rule"] == "REQUIRES"
        assert row["route"] == {"source": "app.src.a.one_x2e_ts", "target": "./missing"}
        [site] = row["evidence"]
        assert {"path": "src/a/one.ts", "line": 3}.items() <= frame["locations"][site].items()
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


@pytest.mark.parametrize(
    "entry",
    ["app.src.b.t_x2e_ts:t", "app.src.b.t_x2e_ts:TT", "app.src.b.other_x2e_ts:o"],
)
def test_refusal_names_each_symbol_entry(release_core: Path, tmp_path: Path, entry: str) -> None:
    """The refusal reads one entry at a time, so each symbol entry is tried alone."""
    root = tmp_path / "p"
    root.mkdir()
    tree(root, "import type { TT } from '../b/t';\nexport type X = TT;\n")
    (root / "src/b/other.ts").write_text("export const o = 1;\n")
    edit_json(root, "src/a/.archkeel.json", lambda d: ports_of(d["requires"][0], []))
    edit_json(root, "src/b/.archkeel.json", lambda data: data.update(modules=[entry]))
    assert_symbol_refusal(release_core, root, entry)
