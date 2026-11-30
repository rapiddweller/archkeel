# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-450: Python import rules through the release core and the default shell."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from core_support import EMPTY_GRAPH
from test_cli_core_only_scan import command

RULE = {"rationale": "Keep the boundary.", "provenance": ["p"], "decided_by": "architect"}
COMPONENT = {
    "role": "component",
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


def project(
    root: Path,
    files: dict[str, str | bytes],
    *,
    roots: str = '["src"]',
    namespace: str = "app",
    contract_rules: list[dict[str, Any]] | None = None,
) -> Path:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode() if isinstance(text, str) else text)
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.11"\n')
    (root / "archkeel.toml").write_text(
        f'[scan]\nlanguage = "python"\nroots = {roots}\nnamespace = "{namespace}"\n'
        'contract = "architecture-contract.json"\n'
    )
    contract = {
        "schema_version": "2.2.0",
        "components": [
            component("root", ["app"], exact=True),
            component("client", ["app.client"], ["service"]),
            component("service", ["app.service"]),
        ],
        "rules": rules() if contract_rules is None else contract_rules,
    }
    (root / "architecture-contract.json").write_text(json.dumps(contract))
    # AD-466: the cited page `p` holds the one marked graph; a missing page refuses the contract.
    if not (root / "p").exists():
        (root / "p").write_text(EMPTY_GRAPH)
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "t",
        "GIT_AUTHOR_EMAIL": "t@t",
        "GIT_COMMITTER_NAME": "t",
        "GIT_COMMITTER_EMAIL": "t@t",
    }
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "init"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=env)
    return root


def verdict(binary: Path, root: Path, verb: str = "validate", *flags: str) -> dict[str, Any]:
    done = command(binary, root, "--json", *flags, verb=verb)
    result = json.loads(done.stdout)
    assert "refusal" not in result, (result, done.stderr)
    assert done.returncode == result["exit_code"], result
    return result


def rows(result: dict[str, Any]) -> dict[str, str]:
    return {rule: row[1] for rule, row in result["frame"]["rules"].items()}


def test_declared_generated_source_cannot_change_the_frame(
    release_core: Path, tmp_path: Path
) -> None:
    path = "src/app/_version.py"
    decided = [*rules(), {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    root = project(tmp_path, {**BASE, ".gitignore": f"/{path}\n"}, contract_rules=decided)
    with (root / "archkeel.toml").open("a") as config:
        config.write(f'exclude_generated_sources = ["{path}"]\n')

    absent = verdict(release_core, root)["frame"]
    assert absent["status"] == "PASS"
    assert absent["excluded_sources"] == [path]
    assert absent["self_test"]["collect"]["request"]["resolver"]["exclude_generated_sources"] == [
        path
    ]
    for source in ('__version__ = "1.2.3"\n', "import app.client\napp.client.VALUE = 1\n"):
        (root / path).write_text(source)
        assert verdict(release_core, root)["frame"] == absent

    planted = "import app.service\n"
    compile(planted, "client.py", "exec")
    (root / "src/app/client.py").write_text(planted)
    assert rows(verdict(release_core, root))["FORBID"] == "FAIL"


@pytest.mark.parametrize(
    "source", ["import app._version\n", "from app import _version\n", "from . import _version\n"]
)
def test_an_import_into_an_excluded_source_is_unresolved(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    path = "src/app/_version.py"
    compile(source, "client.py", "exec")
    root = project(tmp_path, {**BASE, "src/app/client.py": source, ".gitignore": f"/{path}\n"})
    with (root / "archkeel.toml").open("a") as config:
        config.write(f'exclude_generated_sources = ["{path}"]\n')

    absent = verdict(release_core, root)["frame"]
    assert absent["status"] == "UNKNOWN"
    assert "project_module_not_found: app._version" in json.dumps(absent)
    (root / path).write_text('VERSION = "generated"\n')
    assert verdict(release_core, root)["frame"] == absent


def test_an_excluded_top_level_module_is_not_external(release_core: Path, tmp_path: Path) -> None:
    path = "src/generated.py"
    source = "import generated\n"
    compile(source, "client.py", "exec")
    root = project(
        tmp_path,
        {**BASE, "src/app/client.py": source, ".gitignore": f"/{path}\n"},
        namespace="",
    )
    with (root / "archkeel.toml").open("a") as config:
        config.write(f'exclude_generated_sources = ["{path}"]\n')

    absent = verdict(release_core, root)
    assert rows(absent)["EXTERNAL"] == "UNKNOWN"
    assert "project_module_not_found: generated" in json.dumps(absent["frame"])
    (root / path).write_text('VALUE = "generated"\n')
    assert verdict(release_core, root)["frame"] == absent["frame"]


def test_an_excluded_source_keeps_its_namespace_package_unresolved(
    release_core: Path, tmp_path: Path
) -> None:
    path = "src/app/generated/version.py"
    decided = [*rules(), {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    root = project(
        tmp_path,
        {**BASE, "src/app/client.py": "from app import generated\n", ".gitignore": f"/{path}\n"},
        contract_rules=decided,
    )
    contract_file = root / "architecture-contract.json"
    contract = json.loads(contract_file.read_text())
    contract["components"] = [component("app", ["app"])]
    contract_file.write_text(json.dumps(contract))
    with (root / "archkeel.toml").open("a") as config:
        config.write(f'exclude_generated_sources = ["{path}"]\n')

    absent = verdict(release_core, root)
    assert absent["frame"]["status"] == "UNKNOWN"
    assert rows(absent)["EXTERNAL"] == "UNKNOWN"
    assert rows(absent)["REQUIRES"] == "UNKNOWN"
    assert "project_module_not_found: app.generated" in json.dumps(absent["frame"])

    generated = root / path
    generated.parent.mkdir()
    generated.write_text("VERSION = '1.2.3'\n")
    subprocess.run(
        [
            sys.executable,
            "-IB",
            "-c",
            "import sys; sys.path.insert(0, 'src'); import app.client; "
            "assert app.client.generated.__path__",
        ],
        cwd=root,
        check=True,
    )
    assert verdict(release_core, root)["frame"] == absent["frame"]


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


@pytest.mark.parametrize(
    "source",
    [
        "import app.service\n",
        "from . import service\n",
        "from app.service import VALUE\n",
        "try:\n    import app.service\nexcept ImportError:\n    pass\n",
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import app.service\n",
        "def later():\n    import app.service\n",
        "import importlib\nload = lambda: importlib.import_module('app.service')\n",
        "__import__('app.service')\n",
    ],
)
def test_a_forbidden_import_fails_and_names_its_file_and_line(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    files = {**BASE, "src/app/client.py": source}
    result = verdict(release_core, project(tmp_path, files))
    assert rows(result)["FORBID"] == "FAIL", result
    assert result["exit_code"] == 1
    frame = result["frame"]
    line = next(n for n, text in enumerate(source.splitlines(), 1) if "service" in text)
    sites = [frame["locations"][e] for d in frame["details"]["FORBID"] for e in d["evidence"]]
    assert {"path": "src/app/client.py", "line": line} in sites, frame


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
