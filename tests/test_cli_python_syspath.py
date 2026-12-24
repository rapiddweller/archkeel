# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A `sys.path.append` keeps an import-system gap, even for a clean directory.

Consumer: a CI job that reads `archkeel validate` on a Python project with a Poetry/Alembic style
`sys.path.append(str(Path(__file__).resolve().parents[k]))`. The control and every plant of
`python_syspath_plants.py` keep the gap: the reason is `import_system_change`.
"""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from typing import Any

import pytest
from contract_projects import PYTHON_DEFAULTS
from contract_tree import node
from corpus_support import commit_tree
from python_syspath_plants import CONTROL, OUTSIDE_LINK, Plant, plants
from test_cli_native_python_imports import RULE, project, rows, rules, verdict

PLANTS = plants()
DECIDED = [*rules(), {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
NAMES = [
    *PYTHON_DEFAULTS,
    "FORBID",
    "ASSIGN",
    "CYCLES",
    "EXTERNAL",
    "REQUIRES",
    "FIXED-RUNTIME-LOAD",
    "WINDOWS-ACCEPTED",
]


def tree(root: Path, plant: Plant) -> Path:
    """The tree of a plant: the scan root `app` (as K-python-realworld), or `src/app`."""
    base = "src/app" if plant.roots != '["app"]' else "app"
    files: dict[str, str | None] = {
        f"{base}/__init__.py": "",
        f"{base}/client.py": plant.client,
        f"{base}/service.py": "VALUE = 1\n",
        "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
    }
    files.update(plant.files)
    written = {name: text for name, text in files.items() if text is not None}
    made = project(root, written, roots=plant.roots, contract_rules=DECIDED)
    for name, target in plant.links:
        (made / name).symlink_to(target)
    return made


def components(root: Path) -> Path:
    """Two components, `client` and `service`, one package each: a cycle needs two components."""
    for name in ("client", "service"):
        (root / f"app/{name}/.archkeel.json").write_text(json.dumps(node(name)))
    commit_tree(root)
    return root


def test_the_form_of_k_keeps_the_path_write_window(release_core: Path, tmp_path: Path) -> None:
    control = Plant("control", CONTROL)
    result = verdict(release_core, tree(tmp_path, control))
    # AD-2260: the doors are decided (PASS); the path write is a window and its own FAIL.
    assert rows(result)["FORBID"] == "PASS"
    assert_the_window_fails_the_run(result)


def assert_the_window_fails_the_run(result: dict[str, Any]) -> None:
    """The gap exists, the window rule fails at its site, and the run never passes."""
    frame = result["frame"]
    assert any(
        gap["reason"] == "import_system_change: sys.path" and gap["evidence"]
        for gap in frame["collection_gaps"]
    ), frame["collection_gaps"]
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert any(
        "sys.path" in window["cause"] and window["evidence"]
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    ), frame["windows"]
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


@pytest.mark.parametrize("regular", [False, True], ids=["namespace", "regular"])
def test_path_write_holds_the_cycle_rule_for_an_acyclic_package(
    release_core: Path, tmp_path: Path, regular: bool
) -> None:
    plant = Plant(
        "acyclic",
        CONTROL + "from app import service\n",
        {
            "app/__init__.py": "" if regular else None,
            "app/client.py": None,
            "app/service.py": None,
            "app/client/__init__.py": CONTROL + "from app import service\n",
            "app/service/__init__.py": "VALUE = 1\n",
        },
    )
    root = components(tree(tmp_path, plant))
    result = verdict(release_core, root)
    assert rows(result)["CYCLES"] == "PASS"
    assert_the_window_fails_the_run(result)


@pytest.mark.parametrize("regular", [False, True], ids=["namespace", "regular"])
def test_path_write_does_not_hide_a_package_cycle(
    release_core: Path, tmp_path: Path, regular: bool
) -> None:
    plant = Plant(
        "cycle",
        CONTROL + "from app import service\n",
        {
            "app/__init__.py": "" if regular else None,
            "app/client.py": None,
            "app/service.py": None,
            "app/client/__init__.py": CONTROL + "from app import service\n",
            "app/service/__init__.py": "from app import client\n",
        },
    )
    root = components(tree(tmp_path, plant))
    subprocess.run(
        [
            "uv",
            "run",
            "--no-project",
            "--python",
            "3.12.10",
            "python",
            "-c",
            "import app.client; import app.service",
        ],
        cwd=root,
        check=True,
        capture_output=True,
    )
    result = verdict(release_core, root)
    assert rows(result)["CYCLES"] == "FAIL"
    assert_the_window_fails_the_run(result)


def test_two_namespace_portions_have_a_decided_import(release_core: Path, tmp_path: Path) -> None:
    root = project(
        tmp_path,
        {
            "first/app/client.py": "from app import service\n",
            "second/app/service.py": "VALUE = 1\n",
        },
        roots='["first", "second"]',
        contract_rules=DECIDED,
    )
    subprocess.run(
        [
            "uv",
            "run",
            "--no-project",
            "--python",
            "3.12.10",
            "python",
            "-c",
            "import app.client; import app.service; assert app.service.VALUE == 1",
        ],
        cwd=root,
        env={
            **os.environ,
            "PYTHONPATH": os.pathsep.join((str(root / "first"), str(root / "second"))),
        },
        check=True,
        capture_output=True,
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["FORBID"][1] == "FAIL"
    assert frame["rules"]["CYCLES"][1] == "PASS"


def test_namespace_portion_on_pythonpath_is_outside_the_stated_scope(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = project(
        tmp_path,
        {
            "first/app/client.py": "from app import service\n",
            "first/app/service.py": "VALUE = 1\n",
            "outside/app/extra.py": "VALUE = 2\n",
        },
        roots='["first"]',
        contract_rules=DECIDED,
    )
    subprocess.run(
        [
            "uv",
            "run",
            "--no-project",
            "--python",
            "3.12.10",
            "python",
            "-c",
            "import app.client, app.extra; assert app.extra.VALUE == 2",
        ],
        cwd=root,
        env={
            **os.environ,
            "PYTHONPATH": os.pathsep.join((str(root / "first"), str(root / "outside"))),
        },
        check=True,
        capture_output=True,
    )
    monkeypatch.setenv("PYTHONPATH", os.pathsep.join((str(root / "first"), str(root / "outside"))))
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["CYCLES"][1] == "PASS"
    premise = frame["premise"]
    assert (
        "namespace package receives no portion from outside the configured import roots" in premise
    )


def test_comprehension_local_has_no_import_gap_but_site_module_does(
    release_core: Path, tmp_path: Path
) -> None:
    """The target of a comprehension is not the standard library module of the same name."""
    local = Plant("local", "result = {site.id: site for site in sites}\n" * 13)
    result = verdict(release_core, tree(tmp_path / "local", local))
    assert "import_system_change" not in json.dumps(result)
    assert rows(result) == dict.fromkeys(NAMES, "PASS")
    assert (result["status"], result["exit_code"]) == ("PASS", 0)

    module = Plant("module", "import site\nsite.addsitedir('x')\n")
    result = verdict(release_core, tree(tmp_path / "module", module))
    assert "import_system_change" in json.dumps(result)
    assert result["status"] == "FAIL"


@pytest.mark.parametrize(
    ("body", "comparison"),
    [
        ("assert (lambda site: site.id)(value) == 17", "PASS"),
        ("def f(site): return site.id\nassert f(value) == 17", "PASS"),
        ("def f():\n for site in [value]: return site.id\nassert f() == 17", "PASS"),
        ("def f():\n with manager as site: return site.id\nassert f() == 17", "PASS"),
        (
            "def f():\n"
            " try: raise ValueError('x')\n"
            " except ValueError as site: return site.args[0]\nassert f() == 'x'",
            "FAIL",
        ),
        ("def f():\n if (site := value): return site.id\nassert f() == 17", "PASS"),
        (
            "def f():\n"
            " match {'key': value}:\n"
            "  case {'key': site}: return site.id\nassert f() == 17",
            "FAIL",
        ),
        (
            "def f():\n match [value]:\n  case [*site]: return site[0].id\nassert f() == 17",
            "PASS",
        ),
        (
            "def f():\n"
            " match {'key': value}:\n"
            "  case {**site}: return site['key'].id\nassert f() == 17",
            "PASS",
        ),
        (
            "def f():\n"
            " site = value\n"
            " def g():\n  nonlocal site\n  return site.id\n return g()\nassert f() == 17",
            "PASS",
        ),
        (
            "def f():\n"
            " site = value\n"
            " class C:\n  global site\n  get = lambda: site.id\n return C.get()\nassert f() == 17",
            "PASS",
        ),
    ],
)
def test_local_bindings_match_python312(
    release_core: Path, tmp_path: Path, body: str, comparison: str
) -> None:
    """Python binds each local form without resolving the standard-library module."""
    source = (
        "from types import SimpleNamespace\n"
        "from contextlib import nullcontext\n"
        "value = SimpleNamespace(id=17)\nmanager = nullcontext(value)\n" + body + "\n"
    )
    subprocess.run(
        ["uv", "run", "--no-project", "--python", "3.12.10", "python", "-c", source],
        check=True,
        capture_output=True,
    )
    result = verdict(release_core, tree(tmp_path, Plant("binding", source)))
    assert "import_system_change" not in json.dumps(result)
    expected = dict.fromkeys(NAMES, "PASS")
    expected["PYTHON-DEFAULT/app/string_literal_compare"] = comparison
    assert rows(result) == expected


def test_module_use_beside_lambda_binding_keeps_gap(release_core: Path, tmp_path: Path) -> None:
    """A local parameter does not change the module binding beside the lambda."""
    source = (
        "import site\n"
        "f = lambda site: site.id\n"
        "assert f(type('Value', (), {'id': 17})()) == 17\n"
        "def module_use():\n global site\n return site.addsitedir\n"
        "assert callable(module_use())\n"
        "def outer():\n site = 17\n class C:\n  global site\n  module_use = site.addsitedir\n"
        " return C.module_use\nassert callable(outer())\n"
    )
    subprocess.run(
        ["uv", "run", "--no-project", "--python", "3.12.10", "python", "-c", source],
        check=True,
        capture_output=True,
    )
    result = verdict(release_core, tree(tmp_path, Plant("module", source)))
    assert "import_system_change" in json.dumps(result)
    assert result["status"] == "FAIL"


@pytest.mark.parametrize(
    "body",
    [
        "for site in sites:\n assert site.id == 17\n",
        "class C:\n for site in sites:\n  assert site.id == 17\n",
    ],
)
def test_module_and_class_bindings_keep_gap(release_core: Path, tmp_path: Path, body: str) -> None:
    """Execution-order scopes remain conservative until #1360."""
    source = "from types import SimpleNamespace\nsites = [SimpleNamespace(id=17)]\n" + body
    subprocess.run(
        ["uv", "run", "--no-project", "--python", "3.12.10", "python", "-c", source],
        check=True,
        capture_output=True,
    )
    result = verdict(release_core, tree(tmp_path, Plant("scope", source)))
    assert "import_system_change" in json.dumps(result)
    assert result["status"] == "FAIL"


@pytest.mark.parametrize("plant", PLANTS, ids=[plant.name for plant in PLANTS])
def test_each_other_write_keeps_the_gap_of_the_whole_run(
    release_core: Path, tmp_path: Path, plant: Plant
) -> None:
    result = verdict(release_core, tree(tmp_path, plant))
    found = rows(result)
    # A write to `sys.path` can affect every import. It adds no file to the scan.
    assert result["status"] != "PASS" and result["exit_code"] != 0, (plant.name, found)
    # AD-2260: the edge rules decide their doors; the window rule and the run fail for the write.
    assert {found[name] for name in ("CYCLES", "FORBID")} <= {"PASS", "FAIL"}, (plant.name, found)
    assert_the_window_fails_the_run(result)
    assert found["ASSIGN"] == "PASS", (plant.name, found)


@pytest.mark.skipif(os.name == "nt", reason="needs a symbolic link")
def test_a_resolver_link_outside_the_snapshot_holds_written_rules(
    release_core: Path, tmp_path: Path
) -> None:
    result = verdict(release_core, tree(tmp_path, OUTSIDE_LINK))
    assert_the_window_fails_the_run(result)
    found = rows(result)
    assert {found[name] for name in ("ASSIGN", "CYCLES", "FORBID")} == {"UNKNOWN"}, found
    assert "coverage gap" in result["frame"]["explained"]["ASSIGN"]
    assert any(
        gap["reason"]
        == "unreadable_source: the link target is outside the Git inventory or the repository: out"
        for gap in result["frame"]["collection_gaps"]
    )


GONE = (("gone", "nowhere"),)


@pytest.mark.skipif(os.name == "nt", reason="needs a symbolic link")
def test_a_dangling_link_that_no_import_needs_changes_no_rule(
    release_core: Path, tmp_path: Path
) -> None:
    """Case B (#3013): the link is a hidden entry of the root.

    No rule needs it, so it adds no gap.
    """
    plain = verdict(release_core, tree(tmp_path / "plain", Plant("plain", CONTROL)))
    linked = verdict(release_core, tree(tmp_path / "linked", Plant("linked", CONTROL, links=GONE)))
    assert rows(linked) == rows(plain)
    assert linked["frame"]["collection_gaps"] == plain["frame"]["collection_gaps"]


@pytest.mark.skipif(os.name == "nt", reason="needs a symbolic link")
def test_an_import_that_meets_a_dangling_link_is_unresolved(
    release_core: Path, tmp_path: Path
) -> None:
    """Case B (#3013): Python can find the ignored or missing target first, so the lookup stops.

    Without the stop, `gone` resolves to a later entry of `sys.path` (an installed package), and
    the rules decide on an import that can load unseen code. That code can replace any module, so
    only the rules that read no code decide (AD-564, strict).
    """
    files = {"app/service.py": "import gone\nVALUE = 1\n"}
    result = verdict(release_core, tree(tmp_path, Plant("import", CONTROL, files, links=GONE)))
    found = rows(result)
    gap = (
        "unlisted_link_target: gone: gone: "
        "no file in the Git inventory matches (missing, or ignored by Git)"
    )
    assert any(item["reason"] == gap for item in result["frame"]["collection_gaps"]), result[
        "frame"
    ]["collection_gaps"]
    assert {found[name] for name in ("EXTERNAL", "FORBID", "CYCLES")} == {"UNKNOWN"}, found
    assert found["ASSIGN"] == "PASS", found


@pytest.mark.skipif(os.name == "nt", reason="needs a symbolic link")
def test_a_writer_below_a_linked_directory_keeps_the_gap(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "p"
    root.mkdir()
    (root / "shared").mkdir()
    (root / "shared" / "w.py").write_text(CONTROL.replace("parents[1]", "parents[2]"))
    (root / "app").mkdir()
    (root / "app" / "link").symlink_to("../shared")
    result = verdict(release_core, tree(root, Plant("link", CONTROL)))
    # The linked directory and the path write each keep their own gap.
    assert (result["status"], result["exit_code"]) == ("FAIL", 1)


def test_a_module_reachable_only_through_the_appended_path_fails_the_run(
    release_core: Path, tmp_path: Path
) -> None:
    """`app.hidden` is a portion that only the path write adds, and it imports the forbidden target.

    The written code of the scan names no import of `app.service`; Python loads it.
    """
    client = (
        "import pathlib\nimport sys\n\n"
        "sys.path.append(str(pathlib.Path(__file__).resolve().parents[2] / 'second'))\n"
        "from app import hidden\n"
    )
    root = project(
        tmp_path,
        {
            "first/app/client.py": client,
            "first/app/service.py": "VALUE = 1\n",
            "second/app/hidden.py": "from app import service\n",
        },
        roots='["first"]',
        contract_rules=DECIDED,
    )
    truth = subprocess.run(
        [
            "uv", "run", "--no-project", "--python", "3.12.10", "python", "-c",
            "import sys; sys.path.insert(0, 'first'); import app.client; "
            "print('app.service' in sys.modules)",
        ],
        cwd=root, check=True, capture_output=True, text=True,
    )  # fmt: skip
    assert truth.stdout.strip() == "True", "the plant must load the forbidden target"
    result = verdict(release_core, root)
    # The import `from app import hidden` binds to no module of the scan: it is no door, so the edge
    # rules read UNKNOWN (never PASS), and the window fails the run.
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert_the_window_fails_the_run(result)
