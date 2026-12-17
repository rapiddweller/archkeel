# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Import environment values keep their gaps when their runtime behavior is not proven."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from contract_tree import node
from corpus_support import commit_tree
from python_syspath_plants import Plant
from test_cli_native_python_imports import RULE, project, rows, verdict
from test_cli_python_syspath import tree


@pytest.mark.parametrize("comparison", ["Mutator() == sys.path", "sys.path == Mutator()"])
def test_comparison_can_mutate_path(release_core: Path, tmp_path: Path, comparison: str) -> None:
    source = (
        "import sys\n"
        "class Mutator:\n"
        " def __eq__(self, path):\n"
        "  path.append('/injected')\n"
        "  return False\n"
        f"{comparison}\n"
        "assert sys.path[-1] == '/injected'\n"
    )
    subprocess.run([sys.executable, "-c", source], check=True, capture_output=True)
    result = verdict(release_core, tree(tmp_path, Plant("comparison", source)))
    assert "import_system_change" in json.dumps(result)
    assert result["status"] == "FAIL"


def test_a_chained_membership_comparison_remains_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    # A chained compare hands `sys.path` to the next operand (AD-2087).
    source = "import sys\nx = 'a' in sys.path in sink\n"
    result = verdict(release_core, tree(tmp_path, Plant("literal", source)))
    assert "import_system_change" in json.dumps(result)
    assert result["status"] == "FAIL"


def test_a_single_membership_comparison_is_no_import_system_site(
    release_core: Path, tmp_path: Path
) -> None:
    source = "import sys\nx = 'a' in sys.path\n"
    result = verdict(release_core, tree(tmp_path, Plant("literal", source)))
    assert "import_system_change" not in json.dumps(result)


def test_issue_1847_runtime_reads_keep_their_windows(release_core: Path, tmp_path: Path) -> None:
    root = project(
        tmp_path,
        {
            "app/beta/models.py": 'class Plan:\n    code = "x"\n    name = "n"\n',
            "app/alpha/a.py": (
                "import sys\n\n"
                "from app.beta.models import Plan\n\n\n"
                "def inspect(x):\n"
                "    return x\n\n\n"
                "def use(plan: Plan) -> list[str]:\n"
                "    inspect(1)\n"
                "    a = Plan.code\n"
                "    b = Plan.name\n"
                "    paths = list(sys.path)\n"
                "    return [a, b, *paths]\n"
            ),
            "p": "# Target\n\n<!-- archkeel-component-graph -->\n"
            "```mermaid\nflowchart LR\n    alpha --> beta\n```\n",
        },
        roots='["app"]',
        contract_rules=[
            {**RULE, "id": "ASSIGNMENT-COMPLETE", "kind": "complete_assignment", "source": "app"},
            {**RULE, "id": "COMPONENT-NO-CYCLES", "kind": "no_component_cycles"},
            {**RULE, "id": "REQUIRES", "kind": "complete_requires"},
        ],
    )
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.14"\n')
    grant = {
        "component": "beta",
        "rationale": "Use it.",
        "through": [],
        "modules": ["app.beta.models"],
    }
    for name, fields in (
        ("alpha", {"requires": [grant]}),
        ("beta", {"modules": ["app.beta.models"]}),
    ):
        (root / "app" / name / ".archkeel.json").write_text(json.dumps(node(name, **fields)))
    commit_tree(root)
    result = verdict(release_core, root)
    gaps = result["frame"]["collection_gaps"]
    assert {gap["reason"] for gap in gaps} >= {
        "dynamic_import: inspect",
        "dynamic_import: code",
        "import_system_change: sys.path",
    }
    assert all(gap["evidence"] for gap in gaps)
    assert rows(result)["ASSIGNMENT-COMPLETE"] == "PASS"
    assert rows(result)["FIXED-RUNTIME-LOAD"] == "PASS"
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


@pytest.mark.parametrize(
    ("client", "called"),
    [
        ("from app.service import Plan\nPlan.code.interact()\n", True),
        ("from app.service import Plan as P\nP.code.interact()\n", True),
        ("from app.service import Described\nDescribed.code.interact()\n", True),
        ("from app.service import Plan\nvalue = Plan.code\n", False),
    ],
)
def test_class_code_dispatch_keeps_gap(
    release_core: Path, tmp_path: Path, client: str, called: bool
) -> None:
    models = (
        "import code as module\n"
        "value = None\n"
        "class Descriptor:\n"
        " def __get__(self, obj, owner): return value\n"
        "class Plan:\n code = None\n"
        "class Described:\n code = Descriptor()\n"
        "Plan.code = module\nvalue = module\n"
    )
    root = project(
        tmp_path,
        {
            "src/app/__init__.py": "",
            "src/app/service.py": models,
            "src/app/client.py": client,
            "p": "# Target\n\n<!-- archkeel-component-graph -->\n"
            "```mermaid\nflowchart LR\n    client --> service\n```\n",
        },
        contract_rules=[{**RULE, "id": "CYCLES", "kind": "no_component_cycles"}],
    )
    witness = (
        "import code\ncalls = []\n"
        "code.interact = lambda: calls.append('called')\n"
        f"import app.client\nassert calls == {['called'] if called else []!r}\n"
    )
    subprocess.run(
        [sys.executable, "-c", witness],
        env={**os.environ, "PYTHONPATH": str(root / "src")},
        check=True,
        capture_output=True,
    )
    result = verdict(release_core, root)
    assert any(
        gap["reason"] == "dynamic_import: code" and gap["subjects"] == ["app.client"]
        for gap in result["frame"]["collection_gaps"]
    )
    assert result["status"] == "FAIL"
    # Per rule (AD-2260 rule 9): the cycle rule reads PASS over its written doors; the unapproved
    # window is its own FAIL, and the gap above names its site.
    assert rows(result)["CYCLES"] == "PASS"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
