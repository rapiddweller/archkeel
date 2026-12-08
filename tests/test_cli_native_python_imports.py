# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-450: Python import rules through the release core and the default shell."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from core_support import EMPTY_GRAPH
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from v6_projects import project as v6_project
from v6_tree import node

RULE = {"rationale": "Keep the boundary.", "provenance": ["p"], "decided_by": "architect"}
COMPONENT = {
    "responsibilities": ["Own the modules."],
    "forbidden_responsibilities": [],
    "provenance": ["p"],
    "decided_by": "architect",
}
BASE = {
    "src/app/__init__.py": "",
    "src/app/client.py": "import os\n",
    "src/app/service.py": "VALUE = 1\n",
}


def use_standard_library_premise(root: Path) -> None:
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["declarations"] = {
        "premises": [
            {
                "id": "P-STD",
                "name": "standard_library_unchanged",
                "rationale": "The standard library is unchanged.",
                "provenance": ["project policy"],
            }
        ]
    }
    path.write_text(json.dumps(contract))
    commit_tree(root)


def component(
    name: str, packages: list[str], requires: list[str] = (), *, exact: bool = False
) -> dict[str, Any]:
    owned = {"exact_modules": packages, "packages": []} if exact else {"packages": packages}
    return {
        **COMPONENT,
        "id": f"COMP-{name.upper()}",
        "label": name,
        **owned,
        "requires": [{"component": other, "rationale": "Use it."} for other in requires],
    }


def rules(*, type_checking: bool = True) -> list[dict[str, Any]]:
    forbid = {"source": "app.client", "target": "app.service"}
    return [
        {
            **RULE,
            "id": "FORBID",
            "kind": "forbidden_dependency",
            **forbid,
            "include_type_checking": type_checking,
        },
        {**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"},
        {**RULE, "id": "CYCLES", "kind": "no_component_cycles"},
        {**RULE, "id": "EXTERNAL", "kind": "complete_external_scope", "source": "app"},
    ]


SINGLE_FILE = re.compile(r"^src/app/(?!__init__\.py$)([A-Za-z_][A-Za-z0-9_]*)\.py$")


def project(
    root: Path,
    files: dict[str, str | bytes],
    *,
    roots: str = '["src"]',
    contract_rules: list[dict[str, Any]] | None = None,
) -> Path:
    """A marker-6 project of the files. A file `src/app/x.py` is written as `src/app/x/__init__.py`.

    A v6 node owns a directory, so a component of one file becomes a package of one file. The
    module name `app.x` is the same, so a verdict does not change; only a path does.
    """
    written = {
        SINGLE_FILE.sub(r"src/app/\1/__init__.py", name): text for name, text in files.items()
    }
    # AD-466: the cited page `p` holds the one marked graph; a missing page refuses the contract.
    written.setdefault("p", EMPTY_GRAPH)
    grant = {
        "component": "service",
        "rationale": "Use it.",
        "through": [],
        "modules": ["app.service"],
    }
    nodes = {
        "src/app/client": node("client", requires=[grant]),
        "src/app/service": node("service", modules=["app.service"]),
    }
    owned = {
        name: node_
        for name, node_ in nodes.items()
        if any(w.startswith(name + "/") for w in written)
    }
    tree = v6_project(
        root,
        "python",
        written,
        rules=rules() if contract_rules is None else contract_rules,
        nodes=owned,
    )
    if roots != '["src"]':
        config = (tree / "archkeel.toml").read_text()
        (tree / "archkeel.toml").write_text(config.replace('roots = ["src"]', f"roots = {roots}"))
        commit_tree(tree)
    return tree


def verdict(binary: Path, root: Path, verb: str = "validate", *flags: str) -> dict[str, Any]:
    done = command(binary, root, "--json", *flags, verb=verb)
    result = json.loads(done.stdout)
    assert "refusal" not in result, (result, done.stderr)
    assert done.returncode == result["exit_code"], result
    return result


def rows(result: dict[str, Any]) -> dict[str, str]:
    return {rule: row[1] for rule, row in result["frame"]["rules"].items()}


def test_forbidden_dependency_does_not_hide_the_interface_finding(
    release_core: Path, tmp_path: Path
) -> None:
    boundary = {**RULE, "id": "BOUNDARY", "kind": "interface_boundary"}
    root = project(
        tmp_path,
        {**BASE, "src/app/client.py": "from app.service import VALUE\n"},
        contract_rules=[boundary],
    )
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["components"][2]["public"] = []
    path.write_text(json.dumps(contract))
    (root / "p").write_text(
        EMPTY_GRAPH.replace("flowchart LR\n", "flowchart LR\n    client --> service\n")
    )
    commit_tree(root)
    alone = verdict(release_core, root, "report")["frame"]
    contract["rules"].append(rules()[0])
    path.write_text(json.dumps(contract))
    commit_tree(root)
    together = verdict(release_core, root, "report")["frame"]

    assert alone["rules"]["BOUNDARY"][1] == together["rules"]["BOUNDARY"][1] == "FAIL"
    assert together["rules"]["FORBID"][1] == "FAIL"
    [original] = alone["details"]["BOUNDARY"]
    [retained] = together["details"]["BOUNDARY"]
    [forbidden] = together["details"]["FORBID"]
    assert retained == original
    assert forbidden["fact_ids"] == retained["fact_ids"]
    assert forbidden["evidence"] == retained["evidence"]
    assert forbidden["id"] != retained["id"]
    assert set(together["explain"]["holds"]["rules"]) == {
        "hygiene:closed_world.observed_forbidden:architecture-contract.json/rules:client -> service"
    }
    assert not together["explained"]

    contract["components"][2]["public"] = ["app.service:VALUE"]
    contract["rules"] = [{**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    grant = contract["components"][1]["requires"][0]
    for through, expected in [
        ([], "PASS"),
        (["app.service:VALUE"], "PASS"),
        (["app.service:OTHER"], "FAIL"),
    ]:
        grant["through"] = through
        path.write_text(json.dumps(contract))
        commit_tree(root)
        published = verdict(release_core, root, "report")
        assert published["status"] == rows(published)["REQUIRES"] == expected


@pytest.mark.parametrize("verb", ["validate", "report"])
def test_a_clean_project_passes_each_import_rule(
    release_core: Path, tmp_path: Path, verb: str
) -> None:
    # AD-466: `complete_requires` decides each pair; 4.0.1 names open decisions without it.
    decided = [*rules(), {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    result = verdict(release_core, project(tmp_path, BASE, contract_rules=decided), verb)
    names = [
        "FORBID",
        "ASSIGN",
        "CYCLES",
        "EXTERNAL",
        "REQUIRES",
        "FIXED-RUNTIME-LOAD",
        "WINDOWS-ACCEPTED",
    ]
    assert rows(result) == dict.fromkeys(names, "PASS")
    assert result["status"] == "PASS" and result["exit_code"] == 0


@pytest.mark.parametrize("inside", [False, True])
def test_import_system_site_keeps_its_scope_evidence(
    release_core: Path, tmp_path: Path, inside: bool
) -> None:
    site = "src/app/tool.py" if inside else "tools/tool.py"
    files = {**BASE, site: "import sys\nsys.path.append('other')\n"}
    result = verdict(release_core, project(tmp_path, files))
    windows = result["frame"]["windows"].get("WINDOWS-ACCEPTED", [])
    if inside:
        assert any(
            result["frame"]["locations"][evidence]["path"] == site
            for window in windows
            for evidence in window["evidence"]
        )
        assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    else:
        assert not any(window.get("file") == site for window in windows)
        assert any(
            site in gap["reason"] and "unknown" in gap["reason"]
            for gap in result["frame"]["collection_gaps"]
        )
        assert rows(result)["FORBID"] == "UNKNOWN"
        assert rows(result)["ASSIGN"] == "PASS"
        assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"


def test_an_import_that_can_load_an_outside_writer_stays_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    files = {
        **BASE,
        "src/app/client.py": "import tools.hook\n",
        "tools/__init__.py": "",
        "tools/hook.py": "import sys\nsys.path.append('other')\n",
    }
    root = project(tmp_path, files)
    executed = subprocess.run(
        [sys.executable, "-c", "import app.client; import tools.hook; print(tools.hook.__file__)"],
        cwd=root,
        env={**os.environ, "PYTHONPATH": f"{root / 'src'}{os.pathsep}{root}"},
        check=True,
        capture_output=True,
        text=True,
    )
    assert Path(executed.stdout.strip()) == root / "tools/hook.py"
    result = verdict(release_core, root)
    windows = result["frame"]["windows"].get("WINDOWS-ACCEPTED", [])
    assert not any(window.get("file") == "tools/hook.py" for window in windows)
    assert any("tools/hook.py" in gap["reason"] for gap in result["frame"]["collection_gaps"])
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert rows(result)["WINDOWS-ACCEPTED"] == "UNKNOWN"


@pytest.mark.parametrize(
    ("source", "column"),
    [
        ("import app.service\n", 0),
        ("from . import service\n", 0),
        ("from app.service import VALUE\n", 0),
        ("try:\n    import app.service\nexcept ImportError:\n    pass\n", 4),
        ("from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import app.service\n", 4),
        ("def later():\n    import app.service\n", 4),
        ("import importlib\nload = lambda: importlib.import_module('app.service')\n", 15),
        ("__import__('app.service')\n", 0),
    ],
)
def test_a_forbidden_import_fails_and_names_its_file_and_line(
    release_core: Path, tmp_path: Path, source: str, column: int
) -> None:
    files = {**BASE, "src/app/client.py": source}
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result)["FORBID"] == "FAIL", result
    assert result["exit_code"] == 1
    frame = result["frame"]
    line = next(n for n, text in enumerate(source.splitlines(), 1) if "service" in text)
    sites = [frame["locations"][e] for d in frame["details"]["FORBID"] for e in d["evidence"]]
    assert {
        "path": "src/app/client.py",
        "line": line,
        "end_line": line,
        "column": column,
    } in sites, frame


def test_a_relative_import_above_the_package_is_not_a_proven_forbidden_edge(
    release_core: Path, tmp_path: Path
) -> None:
    source = "from .. import service\n"
    result = verdict(release_core, project(tmp_path, {**BASE, "src/app/client.py": source}))
    assert rows(result)["FORBID"] == "UNKNOWN", result["frame"]
    assert result["exit_code"] == 2
    assert not result["frame"]["details"].get("FORBID")
    assert any(
        gap["kind"] == "source_resolution_gap" and "relative_import_beyond_top" in gap["reason"]
        for gap in result["frame"]["collection_gaps"]
    )


@pytest.mark.parametrize("publication", [None, []], ids=["absent", "empty"])
def test_python_unpublished_provider_fails(
    release_core: Path, tmp_path: Path, publication: list[str] | None
) -> None:
    files = {**BASE, "src/app/client.py": "from app.service import VALUE\n"}
    boundary = {**RULE, "id": "BOUNDARY", "kind": "interface_boundary"}
    root = project(tmp_path, files, contract_rules=[boundary])
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    if publication is not None:
        contract["components"][2]["public"] = publication
    path.write_text(json.dumps(contract))
    result = verdict(release_core, root)
    assert rows(result)["BOUNDARY"] == "FAIL", result["frame"]


def test_a_type_checking_import_is_outside_a_rule_that_leaves_it_out(
    release_core: Path, tmp_path: Path
) -> None:
    source = "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import app.service\n"
    files = {**BASE, "src/app/client.py": source}
    result = verdict(
        release_core, project(tmp_path, files, contract_rules=rules(type_checking=False))
    )
    assert rows(result)["FORBID"] == "PASS", result


def test_a_component_cycle_fails(release_core: Path, tmp_path: Path) -> None:
    files = {
        **BASE,
        "src/app/client.py": "import app.service\n",
        "src/app/service.py": "import app.client\n",
    }
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result)["CYCLES"] == "FAIL", result


@pytest.mark.parametrize(
    ("source", "target", "expected"),
    [
        ("import json\n", "3.11", "PASS"),
        ("import requests\n", "3.11", "FAIL"),
        ("import distutils\n", "3.11", "PASS"),
        ("import distutils\n", "3.12", "FAIL"),
        ("import _interpreters\n", "3.12", "FAIL"),
        ("import _interpreters\n", "3.13", "PASS"),
    ],
)
def test_a_standard_name_must_be_standard_in_the_target_minor(
    release_core: Path, tmp_path: Path, source: str, target: str, expected: str
) -> None:
    files = {**BASE, "src/app/client.py": source}
    root = project(tmp_path, files)
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + f'python = "{target}"\n')
    result = verdict(release_core, root)
    assert rows(result)["EXTERNAL"] == expected, result


@pytest.mark.parametrize(
    ("dependency", "source"),
    [
        ("requests", "import requests.adapters\n"),
        ("google.cloud", "from google.cloud import storage\n"),
    ],
)
def test_an_external_dependency_matches_by_module_scope(
    release_core: Path, tmp_path: Path, dependency: str, source: str
) -> None:
    rule = {
        **RULE,
        "id": "SCOPE",
        "kind": "external_dependency_scope",
        "dependency": dependency,
        "allowed_sources": ["app.service"],
    }
    files = {**BASE, "src/app/client.py": source}
    result = verdict(release_core, project(tmp_path, files, contract_rules=[rule]))
    assert rows(result) == {
        "SCOPE": "FAIL",
        "FIXED-RUNTIME-LOAD": "PASS",
        "WINDOWS-ACCEPTED": "PASS",
    }, result


@pytest.mark.parametrize(
    "source",
    [
        "TYPE_CHECKING = False\nif TYPE_CHECKING:\n    import app.service\n",
        "from config import TYPE_CHECKING\nif TYPE_CHECKING:\n    import app.service\n",
        "from typing import TYPE_CHECKING\nif not TYPE_CHECKING:\n    import app.service\n",
        (
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    pass\n"
            "else:\n    import app.service\n"
        ),
    ],
)
def test_a_look_alike_type_checking_guard_is_a_runtime_edge(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    files = {**BASE, "src/app/client.py": source}
    contract = rules(type_checking=False)
    result = verdict(release_core, project(tmp_path, files, contract_rules=contract))
    assert rows(result)["FORBID"] == "FAIL", result


@pytest.mark.skipif(os.name != "posix", reason="needs POSIX links")
def test_a_linked_package_directory_gives_unknown(release_core: Path, tmp_path: Path) -> None:
    files = {
        **BASE,
        "src/app/client/__init__.py": "",
        "elsewhere/sub/__init__.py": "import app.service\n",
    }
    files.pop("src/app/client.py")
    root = tmp_path / "repo"
    root.mkdir()
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    (root / "src/app/client/sub").symlink_to("../../../elsewhere/sub")
    result = verdict(release_core, project(root, {}))
    assert set(rows(result).values()) == {"UNKNOWN"}, result
    assert "linked_source" in json.dumps(result["frame"]), result


def test_a_component_outside_the_namespace_gives_no_pass(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, BASE)
    contract = json.loads((root / "architecture-contract.json").read_text())
    contract["components"].append(component("outside", ["zzz.other"]))
    (root / "architecture-contract.json").write_text(json.dumps(contract))
    subprocess.run(
        ["git", "-C", str(root), "commit", "-qam", "outside"],
        check=True,
        env={
            **os.environ,
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@t",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@t",
        },
    )
    result = verdict(release_core, root)
    assert "PASS" not in rows(result).values(), result
    assert "outside the namespace" in result["frame"]["scope"], result


def test_a_stub_beside_its_source_passes(release_core: Path, tmp_path: Path) -> None:
    files = {"src/app/client.pyi": "__import__('app.service')\n", "src/app/__init__.pyi": ""}
    result = verdict(release_core, project(tmp_path, {**BASE, **files}))
    assert set(rows(result).values()) == {"PASS"}, result


def test_a_poetry_caret_requirement_is_read(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, BASE)
    (root / "pyproject.toml").write_text('[tool.poetry.dependencies]\npython = "^3.9"\n')
    subprocess.run(
        ["git", "-C", str(root), "commit", "-qam", "poetry"],
        check=True,
        env={
            **os.environ,
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@t",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@t",
        },
    )
    refused = command(release_core, root, "--text")
    assert refused.returncode == 2 and "3.9" in refused.stdout, refused.stdout
    config = root / "archkeel.toml"
    config.write_text(config.read_text() + 'python = "3.11"\n')
    result = verdict(release_core, root)
    assert set(rows(result).values()) == {"PASS"}, result


@pytest.mark.parametrize(
    "source",
    [
        "__import__('app.service')\n",
        "import importlib\nimportlib.import_module('app.service')\n",
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    __import__('app.service')\n",
    ],
)
def test_a_literal_call_is_a_runtime_edge_for_a_rule_without_type_checking(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    # AD-472: the guard proof covers import statements only, so a call is never type-only.
    files = {**BASE, "src/app/client.py": source}
    contract = rules(type_checking=False)
    result = verdict(release_core, project(tmp_path, files, contract_rules=contract))
    assert rows(result)["FORBID"] == "FAIL", result
