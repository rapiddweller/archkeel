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
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
from core_support import EMPTY_GRAPH
from corpus_support import commit_tree
from test_cli_core_only_scan import command
from v6_projects import PYTHON_DEFAULTS, rule
from v6_projects import project as v6_project
from v6_tree import node, provides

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


def edit_json(root: Path, relative: str, change: Callable[[dict[str, Any]], object]) -> None:
    """Change one contract node file and commit the tree."""
    path = root / relative
    data = json.loads(path.read_text())
    change(data)
    path.write_text(json.dumps(data))
    commit_tree(root)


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
    # The service publishes nothing: no `modules` port.
    edit_json(root, "src/app/service/.archkeel.json", lambda node: node.pop("modules"))
    alone = verdict(release_core, root, "report")["frame"]
    edit_json(root, ".archkeel.json", lambda node: node["rules"].append(rules()[0]))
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
    # Not claimed: the hold row `closed_world.observed_forbidden` (it does not fire on a v6 tree;
    # the contradiction shows as `FORBID` FAIL beside `BOUNDARY`), and the symbol grants
    # `through: ["app.service:VALUE"]` of the flat contract (a v6 port is a module or an operation).


def test_a_grant_that_the_contract_also_forbids_holds_the_run(
    release_core: Path, tmp_path: Path
) -> None:
    """A component is granted a pair that a whole-scope rule forbids: the contract contradicts.

    The pair resolves by directory ownership (`closed_world.observed_forbidden`); the run is UNKNOWN
    and names the pair, though no import crosses it.
    """
    decided = [*rules(), {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    result = verdict(release_core, project(tmp_path, BASE, contract_rules=decided), "validate")
    assert result["status"] == "UNKNOWN" and result["exit_code"] == 3
    [gap] = result["frame"]["gaps"]
    assert gap["kind"] == "closed_world.observed_forbidden"
    assert "client -> service" in gap["subject"]


@pytest.mark.parametrize("verb", ["validate", "report"])
def test_a_clean_project_passes_each_import_rule(
    release_core: Path, tmp_path: Path, verb: str
) -> None:
    # AD-466: `complete_requires` decides each pair; 4.0.1 names open decisions without it.
    # `client` is granted `service`, so the clean contract forbids the other direction.
    reverse = {**rules()[0], "source": "app.service", "target": "app.client"}
    decided = [reverse, *rules()[1:], {**RULE, "id": "REQUIRES", "kind": "complete_requires"}]
    result = verdict(release_core, project(tmp_path, BASE, contract_rules=decided), verb)
    names = [
        *(r["id"] for r in decided),
        *PYTHON_DEFAULTS,
        "FIXED-RUNTIME-LOAD",
        "WINDOWS-ACCEPTED",
    ]
    assert rows(result) == dict.fromkeys(names, "PASS")
    assert result["status"] == "PASS" and result["exit_code"] == 0


@pytest.mark.parametrize("inside", [False, True])
def test_import_system_site_keeps_its_scope_evidence(
    release_core: Path, tmp_path: Path, inside: bool
) -> None:
    written = "src/app/tool.py" if inside else "tools/tool.py"
    site = "src/app/tool/__init__.py" if inside else written
    files = {**BASE, written: "import sys\nsys.path.append('other')\n"}
    root = project(tmp_path, files)
    assert (root / site).is_file()
    result = verdict(release_core, root)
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
        ("from .. import service\n", 0),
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
    root = project(tmp_path, files)
    # A component file is a package of one file: `..` is `app`, and the path is the package file.
    assert (root / "src/app/client/__init__.py").is_file()
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == "FAIL", result
    assert result["exit_code"] == 1
    frame = result["frame"]
    line = next(n for n, text in enumerate(source.splitlines(), 1) if "service" in text)
    sites = [frame["locations"][e] for d in frame["details"]["FORBID"] for e in d["evidence"]]
    assert {
        "path": "src/app/client/__init__.py",
        "line": line,
        "end_line": line,
        "column": column,
    } in sites, frame


def test_a_relative_import_above_the_package_is_not_a_proven_forbidden_edge(
    release_core: Path, tmp_path: Path
) -> None:
    # The file is a package of one file: `...` leaves the top package, `..` is `app`.
    source = "from ... import service\n"
    result = verdict(release_core, project(tmp_path, {**BASE, "src/app/client.py": source}))
    assert rows(result)["FORBID"] == "UNKNOWN", result["frame"]
    assert result["exit_code"] == 3
    assert not result["frame"]["details"].get("FORBID")
    assert any(
        gap["kind"] == "source_resolution_gap" and "relative_import_beyond_top" in gap["reason"]
        for gap in result["frame"]["collection_gaps"]
    )


def test_python_unpublished_provider_fails(release_core: Path, tmp_path: Path) -> None:
    files = {**BASE, "src/app/client.py": "from app.service import VALUE\n"}
    boundary = {**RULE, "id": "BOUNDARY", "kind": "interface_boundary"}
    root = project(tmp_path, files, contract_rules=[boundary])
    control = verdict(release_core, root)
    assert rows(control)["BOUNDARY"] == "PASS", control["frame"]  # the helper publishes the module
    edit_json(root, "src/app/service/.archkeel.json", lambda node: node.pop("modules"))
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


def session_project(tmp_path: Path, source: str, api: str = "app.io.api") -> Path:
    files = {
        "src/app/__init__.py": "",
        "src/app/io/__init__.py": "",
        "src/app/io/session.py": (
            "class Other: pass\n"
            "class Session:\n    def create_tables(self):\n        return 1\n"
            "    def internal_reset(self):\n        return 0\n"
        ),
        "src/app/io/registry.py": "def buffered_exporter_names():\n    return ('csv',)\n",
        "src/app/io/api.py": (
            "from app.io.session import Session, Other\n"
            "from app.io.registry import buffered_exporter_names\n"
            "__all__ = ['Session', 'buffered_exporter_names']\n"
        ),
        "src/app/runtime/__init__.py": source,
    }
    io = node(
        "io",
        provides=provides({"buffered_exporter_names": "app.io.api:buffered_exporter_names"}),
        types=[
            {
                "kind": "opaque",
                "name": "Session",
                "binding": f"{api}:Session",
                "methods": [{"name": "create_tables", "binding": f"{api}.Session:create_tables"}],
            }
        ],
    )
    runtime = node(
        "runtime",
        requires=[
            {
                "component": "io",
                "rationale": "Use the published export operations.",
                "through": ["api.buffered_exporter_names"],
                "uses": [{"type": "Session", "members": ["create_tables"]}],
            }
        ],
    )
    return v6_project(
        tmp_path,
        "python",
        files,
        rules=[rule("REQUIRES", "complete_requires")],
        nodes={"src/app/io": io, "src/app/runtime": runtime},
    )


@pytest.mark.parametrize(
    ("member", "expected"), [("create_tables", "UNKNOWN"), ("internal_reset", "FAIL")]
)
def test_a_resolved_facade_access_keeps_its_proof_beside_an_unresolved_call(
    release_core: Path, tmp_path: Path, member: str, expected: str
) -> None:
    root = session_project(
        tmp_path,
        "from app.io.api import Session, buffered_exporter_names\n\n"
        "def create(session: Session):\n"
        "    buffered_exporter_names()\n"
        f"    return session.{member}()\n\n"
        "def unresolved(session: Session, name: str):\n"
        "    return getattr(session, name)()\n",
    )
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    decisions = [
        row
        for row in result["frame"]["verification"]["access_conformance"]["items"]
        if row["rule"] == "REQUIRES" and row["source_component"] == "runtime"
    ]
    covered = {row["observed_binding"] for row in decisions if row["verdict"] == "covered"}
    assert {
        "app.io.api:buffered_exporter_names",
        "app.io.registry:buffered_exporter_names",
    } <= covered
    assert (f"app.io.session:Session.{member}" in covered) is (member == "create_tables")
    assert any(
        row["verdict"] == "undecided" and row["fact_id"] and not row["target_component"]
        for row in decisions
    )


def covered_bindings(result: dict[str, Any]) -> set[str]:
    return {
        item["observed_binding"]
        for item in result["frame"]["verification"]["access_conformance"]["items"]
        if item["verdict"] == "covered"
    }


@pytest.mark.parametrize("api", ["app.io.api", "app.io.session"])
@pytest.mark.parametrize(
    ("symbol", "expected"),
    [("Session", "PASS"), ("Other", "FAIL"), ("Missing", "UNKNOWN")],
)
def test_type_import_needs_one_written_binding_and_an_exact_grant(
    release_core: Path, tmp_path: Path, api: str, symbol: str, expected: str
) -> None:
    source = (
        f"from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from {api} import {symbol}\n"
    )
    root = session_project(tmp_path, source, api)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    if expected == "PASS":
        assert f"{api}:Session" in covered_bindings(result)


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("return session.create_tables()", "PASS"),
        ("return session.internal_reset()", "FAIL"),
        ("session = other\n    return session.create_tables()", "UNKNOWN"),
        ("local = Local()\n    return session.create_tables()", "PASS"),
        ("local = Local()\n    return local.create_tables()", "PASS"),
        ("Session.create_tables = other\n    return session.create_tables()", "UNKNOWN"),
        ("session.__class__ = other\n    return session.create_tables()", "UNKNOWN"),
        (
            "alias = session\n    alias.create_tables = other\n    return session.create_tables()",
            "UNKNOWN",
        ),
        (
            "alias: Session = session\n"
            "    alias.create_tables = other\n"
            "    return session.create_tables()",
            "UNKNOWN",
        ),
        (
            "first = second = session\n"
            "    second.create_tables = other\n"
            "    return session.create_tables()",
            "UNKNOWN",
        ),
        (
            "import builtins\n"
            "    builtins.setattr(session, 'create_tables', other)\n"
            "    return session.create_tables()",
            "UNKNOWN",
        ),
        (
            "from builtins import setattr as alter\n"
            "    alter(session, 'create_tables', other)\n"
            "    return session.create_tables()",
            "UNKNOWN",
        ),
        ("session.other = other\n    return session.create_tables()", "PASS"),
        ("setattr(session, 'create_tables', other)\n    return session.create_tables()", "UNKNOWN"),
        ("session.create_tables = other\n    return session.create_tables()", "UNKNOWN"),
        ("delattr(session, 'create_tables')\n    return session.create_tables()", "UNKNOWN"),
        ("local = Local()\n    return other.create_tables()", "UNKNOWN"),
    ],
)
def test_member_access_uses_only_proven_receivers(
    release_core: Path, tmp_path: Path, body: str, expected: str
) -> None:
    root = session_project(
        tmp_path,
        "from app.io.api import Session\nclass Local:\n    def create_tables(self): pass\n"
        f"def use(session: Session, other):\n    {body}\n",
    )
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    if expected == "UNKNOWN":
        assert any(
            row["verdict"] == "undecided"
            and row["fact_id"]
            and any(
                result["frame"]["locations"][ev]["line"] == 5 + body.count("\n")
                for ev in row["evidence"]
            )
            for row in result["frame"]["verification"]["access_conformance"]["items"]
        )


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("Local.__new__ = lambda cls: Session()\nlocal = Local()", "UNKNOWN"),
        ("setattr(Local, '__new__', lambda cls: Session())\nlocal = Local()", "UNKNOWN"),
        (
            "import builtins\n"
            "builtins.setattr(Local, '__new__', lambda cls: Session())\n"
            "local = Local()",
            "UNKNOWN",
        ),
        (
            "from builtins import setattr as alter\n"
            "alter(Local, '__new__', lambda cls: Session())\n"
            "local = Local()",
            "UNKNOWN",
        ),
        (
            "from builtins import setattr as alter\n"
            "local = Local()\n"
            "alter(local, '__class__', Session)",
            "UNKNOWN",
        ),
        ("local = Local()\nlocal.__class__ = Session", "UNKNOWN"),
        ("local = Local()\nalias = local\nalias.__class__ = Session", "UNKNOWN"),
        ("local = Local()\nLocal.internal_reset = Session.internal_reset", "FAIL"),
    ],
)
def test_mutation_prevents_claiming_that_the_call_is_local(
    release_core: Path, tmp_path: Path, body: str, expected: str
) -> None:
    prefix = "from app.io.api import Session\nclass Local:\n    def internal_reset(self): pass\n"
    root = session_project(tmp_path, prefix + body + "\nlocal.internal_reset()\n")
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == expected
    if expected == "FAIL":
        assert "Session.internal_reset" in str(result["frame"]["details"]["REQUIRES"])
    assert any(
        item["verdict"] == "undecided"
        and item["fact_id"]
        and any(
            result["frame"]["locations"][ev]["line"] == 5 + body.count("\n")
            for ev in item["evidence"]
        )
        for item in result["frame"]["verification"]["access_conformance"]["items"]
    )


def test_qualified_receiver(release_core: Path, tmp_path: Path) -> None:
    code = "import app.io.api as api\ndef f(s: api.Session): return s.create_tables()\n"
    root = session_project(tmp_path, code)
    result = verdict(release_core, root)
    assert rows(result)["REQUIRES"] == "FAIL"  # No grant for the entire module.
    assert "app.io.session:Session.create_tables" in covered_bindings(result)
