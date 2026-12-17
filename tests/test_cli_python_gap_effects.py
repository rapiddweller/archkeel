# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-564: a Python gap holds only the rules that read its effect, through the release core.

Consumer: a CI job that reads the row of each rule. A gap that states its effect leaves the rules
on the files decided. Each plant with a `truth` hides a real violation of `CLIENT-NO-SECRET` behind
its gap: Python runs the truth, and the row of the rule must not be PASS.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path
from typing import Any, NamedTuple

import pytest
from contract_projects import PYTHON_DEFAULTS
from contract_projects import project as contract_project
from contract_tree import node
from test_cli_native_python_imports import RULE, edit_json, project, rows, verdict

# The cited page: the component graph that each plant has (AD-466).
GRAPH = (
    "# Target\n\n<!-- archkeel-component-graph -->\n"
    "```mermaid\ngraph TD\n    client --> service\n```\n"
)
FILES = {
    "p": GRAPH,
    "src/app/__init__.py": "",
    "src/app/client/__init__.py": "",
    "src/app/client/page.py": "import app.service.model as model\n",
    "src/app/service/__init__.py": "",
    "src/app/service/model.py": "VALUE = 1\n",
    "src/app/service/secret.py": "KEY = 2\n",
}
RULES = [
    {
        **RULE,
        "id": "CLIENT-NO-SECRET",
        "kind": "forbidden_dependency",
        "source": "app.client",
        "target": "app.service.secret",
        "include_type_checking": True,
    },
    {
        **RULE,
        "id": "SERVICE-NO-CLIENT",
        "kind": "forbidden_dependency",
        "source": "app.service",
        "target": "app.client",
        "include_type_checking": True,
    },
    {**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"},
    {
        **RULE,
        "id": "LAYOUT",
        "kind": "root_layout",
        "root": "app",
        "allowed_children": ["app.client", "app.service"],
    },
    {**RULE, "id": "CYCLES", "kind": "no_component_cycles"},
    {**RULE, "id": "EXTERNAL", "kind": "complete_external_scope", "source": "app"},
    {**RULE, "id": "REQUIRES", "kind": "complete_requires"},
]
# The rules on the files and their names: no stated effect reaches them.
ON_FILES = ("ASSIGN", "LAYOUT", "FIXED-RUNTIME-LOAD")
# The text that the trojan horse of a plant runs: it gives the name `app.service.model` another
# module.
SWAP = "import sys, app.service.secret as s; sys.modules['app.service.model'] = s"
# True when the module that `app.client.page` binds is the secret module.
BINDS_SECRET = "import app.client.page as p; print(p.model.__name__ == 'app.service.secret')"


class Plant(NamedTuple):
    files: dict[str, str]
    # The rules that are not UNKNOWN, with their status. Each other rule is UNKNOWN.
    decided: dict[str, str]
    # Python code that prints `True` when the hidden violation is real, and the text of the trojan
    # horse.
    truth: str = ""
    trojan_horse: str = ""


def files_pass(**more: str) -> dict[str, str]:
    return {**dict.fromkeys(ON_FILES, "PASS"), **more}


@pytest.mark.parametrize("key", ["'math'", "name"])
def test_sys_modules_lookup_keeps_the_runtime_window(
    release_core: Path, tmp_path: Path, key: str
) -> None:
    path = "src/app/client/__init__.py"
    source = f"import sys\nvalue = sys.modules.get({key}) is None\n"
    files = {
        "src/app/__init__.py": "",
        path: source,
        "src/app/service.py": "VALUE = 1\n",
    }
    result = verdict(release_core, project(tmp_path, files))
    # AD-2260: the doors are decided; the unread lookup is a window and its own FAIL.
    assert rows(result)["FORBID"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)
    frame = result["frame"]
    sites = [frame["locations"][e] for gap in frame["collection_gaps"] for e in gap["evidence"]]
    assert (path, 2) in [(site["path"], site["line"]) for site in sites]


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("def f():\n    x: eval('1') = 1\n", "PASS"),
        ("def f():\n    x: int = eval('1')\n", "UNKNOWN"),
        ("def f(x):\n    x[eval('1')]: int = 1\n", "UNKNOWN"),
        ("x: eval('1') = 1\n", "UNKNOWN"),
        ("def f():\n    class C:\n        x: eval('1') = 1\n", "UNKNOWN"),
    ],
)
def test_only_local_variable_annotation_is_not_evaluated(
    release_core: Path, tmp_path: Path, source: str, expected: str
) -> None:
    compile(source, "probe.py", "exec")
    files = {
        "src/app/__init__.py": "",
        "src/app/client.py": source,
        "src/app/service.py": "VALUE = 1\n",
    }
    root = project(tmp_path, files)
    # The default grant of `client` to `service` contradicts the FORBID rule: the hygiene gap would
    # keep a clean source at UNKNOWN. These sources import nothing, so the grant is dropped.
    edit_json(root, "src/app/client/.archkeel.json", lambda node: node.pop("requires"))
    result = verdict(release_core, root)
    # AD-2260: the doors are decided; an evaluated `eval` is a window and its own FAIL.
    assert rows(result)["FORBID"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == ("PASS" if expected == "PASS" else "FAIL")
    assert result["status"] == ("PASS" if expected == "PASS" else "FAIL")


def test_a_shadowed_loader_write_keeps_the_forbidden_literal_edge(
    release_core: Path, tmp_path: Path
) -> None:
    path = "src/app/client/page.py"
    files = {
        **FILES,
        path: "import importlib\nimportlib.import_module('app.service.secret')\n",
        "src/app/service/patch.py": (
            "import importlib as loader\n"
            "def replace(loader, other):\n"
            "    loader.import_module = other\n"
        ),
    }
    result = verdict(release_core, components(tmp_path, files))
    rule = "CLIENT-NO-SECRET"
    assert rows(result)[rule] == "FAIL", result
    frame = result["frame"]
    sites = [frame["locations"][e] for d in frame["details"][rule] for e in d["evidence"]]
    assert (path, 2) in [(site["path"], site["line"]) for site in sites], frame


PLANTS = {
    "clean": Plant({}, dict.fromkeys([rule["id"] for rule in RULES], "PASS")),
    # A star import imports each submodule that `__all__` names. The code of the client module is
    # unknown; the edges of each service module are known.
    "star": Plant(
        {
            "src/app/service/__init__.py": '__all__ = ["secret"]\n',
            "src/app/client/page.py": "from app.service import *\n",
        },
        files_pass(**{"SERVICE-NO-CLIENT": "PASS"}),
        truth="import sys, app.client.page; print('app.service.secret' in sys.modules)",
    ),
    # Text that the scan cannot see runs in a service module, and a client rule is the victim.
    "exec": Plant(
        {"src/app/service/model.py": "import os\nexec(os.environ.get('DOOR', ''))\n"},
        dict.fromkeys([rule["id"] for rule in RULES], "PASS"),
        truth=BINDS_SECRET,
        trojan_horse=SWAP,
    ),
    # A loader call with an unknown name can return `sys`. No later site names the write, so the
    # edges of the source module alone are not the effect of the call.
    "loader": Plant(
        {
            "src/app/service/model.py": (
                "import importlib\nimport os\n"
                "found = importlib.import_module(os.environ.get('DOOR', 'os'))\n"
                "found.modules[__name__] = importlib.import_module('app.service.secret')\n"
            )
        },
        dict.fromkeys([rule["id"] for rule in RULES], "PASS"),
        truth=BINDS_SECRET,
        trojan_horse="sys",
    ),
    # A name that is an attribute and a submodule: the code of the one service module is unknown.
    "ambiguity": Plant(
        {
            "src/app/service/__init__.py": "secret = 1\n",
            "src/app/service/other.py": "from app.service import secret\n",
        },
        files_pass(**{"CLIENT-NO-SECRET": "PASS"}),
    ),
    # A violation that the scan sees stays FAIL beside a gap.
    "seen": Plant(
        {
            "src/app/client/page.py": "import app.service.secret\n",
            "src/app/service/model.py": "import os\nexec(os.environ.get('DOOR', ''))\n",
        },
        {**dict.fromkeys([rule["id"] for rule in RULES], "PASS"), "CLIENT-NO-SECRET": "FAIL"},
    ),
    # An import of a project module that the scan does not find can load a file that the scan
    # does not see: the code of every module is unknown, the files are known.
    "not found": Plant({"src/app/service/model.py": "import app.service.missing\n"}, files_pass()),
    # The twin: a gap that states no effect (a module that Python imports and the scan cannot
    # read) holds each rule, also the rules on the files.
    "no effect": Plant({"src/app/service/window.pyw": "import app.client\n"}, {}),
}


def components(root: Path, files: dict[str, str]) -> Path:
    """The tree of the files: `client` may use each module of `service` as a module port."""
    ports = sorted(
        "app.service" + ("" if name == "__init__" else f".{name}")
        for path in files
        if path.startswith("src/app/service/") and path.endswith(".py")
        for name in [path.removeprefix("src/app/service/").removesuffix(".py")]
    )
    grant = {"component": "service", "rationale": "Use it.", "through": [], "modules": ports}
    nodes = {
        "src/app/client": node("client", requires=[grant]),
        "src/app/service": node("service", modules=ports),
    }
    return contract_project(root, "python", files, rules=RULES, nodes=nodes)


def scanned(binary: Path, root: Path, plant: Plant) -> dict[str, Any]:
    return verdict(binary, components(root, {**FILES, **plant.files}))


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_gap_holds_the_rules_that_read_its_effect_and_no_other_rule(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    plant = PLANTS[name]
    result = scanned(release_core, tmp_path, plant)
    expected = {rule["id"]: plant.decided.get(rule["id"], "UNKNOWN") for rule in RULES}
    expected["FIXED-RUNTIME-LOAD"] = (
        "FAIL" if name == "loader" else "UNKNOWN" if name == "no effect" else "PASS"
    )
    expected["WINDOWS-ACCEPTED"] = (
        "FAIL"
        if name in {"exec", "loader", "seen"}
        else "UNKNOWN"
        if name == "no effect"
        else "PASS"
    )
    code_held = name in {"star", "ambiguity", "no effect", "not found"}
    expected.update(dict.fromkeys(PYTHON_DEFAULTS, "UNKNOWN" if code_held else "PASS"))
    assert rows(result) == expected, result
    statuses = set(expected.values())
    status = "FAIL" if "FAIL" in statuses else "UNKNOWN" if "UNKNOWN" in statuses else "PASS"
    assert result["status"] == status, result
    if plant.truth:
        done = subprocess.run(
            [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, 'src'); {plant.truth}"],
            cwd=tmp_path,
            env={**os.environ, "DOOR": plant.trojan_horse},
            capture_output=True,
            text=True,
            check=True,
        )
        # The violation is real, so a PASS of the rule would be a false PASS.
        assert done.stdout.strip() == "True", done
        # AD-2260: the rule is held (UNKNOWN), or the window of the plant is its own FAIL.
        assert expected["CLIENT-NO-SECRET"] == "UNKNOWN" or expected["WINDOWS-ACCEPTED"] == "FAIL"
        assert result["status"] != "PASS" and result["exit_code"] != 0


def test_the_report_names_for_each_held_rule_the_gaps_that_hold_it(
    release_core: Path, tmp_path: Path
) -> None:
    frame = scanned(release_core, tmp_path, PLANTS["star"])["frame"]
    holds = frame["explain"]["holds"]
    held = {*PYTHON_DEFAULTS, "CLIENT-NO-SECRET", "CYCLES", "EXTERNAL", "REQUIRES"}
    assert set(holds["rules"]) == held
    for rule in sorted(held):
        entry = holds["rules"][rule]
        assert (entry["kind"], entry["total"]) == ("scoped_gaps", 1), entry
        assert "the code of app.client.page" in frame["explained"][rule]
    (gap,) = holds["gaps"]
    assert sorted(gap["rules"]) == sorted(held)
    assert gap["id"] == holds["rules"]["CLIENT-NO-SECRET"]["gaps"][0]
