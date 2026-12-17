# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#1657 (AD-786): the text and JSON outputs of a component cycle give its closed path in import
order, with one import site for each step.

The plant has the shape of the `pydantic-core` cycle: `root` imports the other components and two
of them import back through it. The members sorted are `argument_markers, build_tools, root,
tools`, and no import `argument_markers -> build_tools` exists, so printing the sorted members
with arrows shows a false path.
"""

from __future__ import annotations

from pathlib import Path

from contract_projects import PYTHON_DEFAULTS, rule
from contract_projects import project as contract_project
from contract_tree import node
from test_cli_core_only_scan import command
from test_cli_native_python_imports import rows, verdict

FILES = {
    "src/app/__init__.py": "import app.argument_markers\nimport app.build_tools\n",
    "src/app/argument_markers/__init__.py": "import app.tools\n",
    "src/app/build_tools/__init__.py": "VALUE = 1\nimport app\n",
    "src/app/tools/__init__.py": "VALUE = 2\nimport app\n",
}
PATH = ["argument_markers", "tools", "root", "argument_markers"]
SITES = [
    "src/app/argument_markers/__init__.py:1",
    "src/app/tools/__init__.py:2",
    "src/app/__init__.py:1",
]


def plant(root: Path) -> Path:
    """Each component is a directory: `root` owns `src/app`, and the three modules are packages."""
    nodes = {"src/app": node("root")} | {
        f"src/app/{name}": node(name) for name in ("argument_markers", "build_tools", "tools")
    }
    return contract_project(
        root, "python", FILES, rules=[rule("CYCLES", "no_component_cycles")], nodes=nodes
    )


def test_the_json_detail_of_a_cycle_gives_its_closed_path_and_its_sorted_members(
    release_core: Path, tmp_path: Path
) -> None:
    result = verdict(release_core, plant(tmp_path))
    assert rows(result) == {
        **PYTHON_DEFAULTS,
        "CYCLES": "FAIL",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }
    [detail] = result["frame"]["details"]["CYCLES"]
    assert detail["members"] == ["argument_markers", "build_tools", "root", "tools"]
    path = detail["path"]
    assert [step["from"] for step in path] + [path[-1]["to"]] == PATH
    locations = result["frame"]["locations"]
    sites = [locations[step["evidence"]] for step in path]
    assert [f"{site['path']}:{site['line']}" for site in sites] == SITES
    # The identity stays the sorted set (AD-546).
    assert detail["source"] == "argument_markers -> build_tools -> root -> tools"


def test_the_text_of_a_cycle_shows_the_closed_path_with_one_site_for_each_step(
    release_core: Path, tmp_path: Path
) -> None:
    done = command(release_core, plant(tmp_path), "--text")
    expected = f"path: {' -> '.join(PATH)} ({', '.join(SITES)})"
    assert expected in done.stdout, done.stdout
    # Neither the summary line nor the path line may print the false sorted edge.
    assert "argument_markers -> build_tools" not in done.stdout, done.stdout


def test_asymmetric_three_node_cycle_preserves_directed_order_in_text_and_json(
    release_core: Path, tmp_path: Path
) -> None:
    """Directed cycle a -> c -> b -> a must never print as alphabetical a -> b -> c -> a."""
    files = {
        "src/app/__init__.py": "",
        "src/app/a/__init__.py": "import app.c\n",
        "src/app/b/__init__.py": "import app.a\n",
        "src/app/c/__init__.py": "import app.b\n",
    }
    nodes = {f"src/app/{name}": node(name) for name in ("a", "b", "c")}
    root = contract_project(
        tmp_path, "python", files, rules=[rule("CYCLES", "no_component_cycles")], nodes=nodes
    )
    result = verdict(release_core, root)
    assert rows(result)["CYCLES"] == "FAIL"
    [finding] = result["frame"]["verification"]["findings"]
    assert finding["source"] == "a -> c -> b"
    assert finding["target"] == "a"
    assert finding["members"] == ["a", "b", "c"]
    path = finding["path"]
    assert [step["from"] for step in path] + [path[-1]["to"]] == ["a", "c", "b", "a"]

    done = command(release_core, root, "--text")
    assert "a -> c -> b -> a" in done.stdout, done.stdout
    assert "path: a -> c -> b -> a (" in done.stdout, done.stdout
    assert "a -> b" not in done.stdout, done.stdout
